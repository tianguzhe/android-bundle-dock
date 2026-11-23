#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
APP_PATH="$PROJECT_ROOT/build/macos/Build/Products/Release/aab_installer.app"
RUNTIME_ROOT="${AAB_RUNTIME_ROOT:-$PROJECT_ROOT/resources/runtime}"
INCLUDE_PLATFORM_RUNTIME="${AAB_INCLUDE_PLATFORM_RUNTIME:-0}"
DIST_DIR="$PROJECT_ROOT/dist"

if [[ ! -d "$APP_PATH" ]]; then
  echo "找不到 macOS release 应用，请先执行 flutter build macos --release" >&2
  exit 1
fi
if [[ ! -s "$PROJECT_ROOT/resources/runtime/bundletool.jar" ]]; then
  echo "缺少 $PROJECT_ROOT/resources/runtime/bundletool.jar，请先准备应用资源" >&2
  exit 1
fi

app_archs="$(lipo -archs "$APP_PATH/Contents/MacOS/aab_installer")"
read -r -a mach_archs <<< "$app_archs"

mkdir -p "$DIST_DIR"
WORK_DIR="$(mktemp -d "$DIST_DIR/.macos-dmg.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

thin_binary() {
  local binary="$1" mach_arch="$2" binary_archs
  # The app also contains ordinary assets such as fonts and property lists.
  if ! binary_archs="$(lipo -archs "$binary" 2>/dev/null)"; then
    return 0
  fi
  if [[ "$binary_archs" != "$mach_arch" ]]; then
    lipo "$binary" -thin "$mach_arch" -output "$WORK_DIR/thin-binary"
    chmod "$(stat -f '%Lp' "$binary")" "$WORK_DIR/thin-binary"
    mv -f "$WORK_DIR/thin-binary" "$binary"
  fi
}

validate_platform_runtime() {
  local arch_root="$1" mach_arch="$2"
  for executable in adb/adb java/bin/java java/bin/keytool java/bin/jarsigner; do
    if [[ ! -x "$arch_root/$executable" ]] ||
        ! lipo "$arch_root/$executable" -verify_arch "$mach_arch"; then
      echo "缺少 $mach_arch 可执行文件 $arch_root/$executable" >&2
      exit 1
    fi
  done
}

artifacts=()
for mach_arch in "${mach_archs[@]}"; do
  case "$mach_arch" in
    arm64) runtime_arch=arm64; volume_name="AAB Installer (Apple Silicon)" ;;
    x86_64) runtime_arch=x64; volume_name="AAB Installer (Intel)" ;;
    *) echo "不支持的应用架构 $mach_arch" >&2; exit 1 ;;
  esac

  staging_dir="$WORK_DIR/$runtime_arch"
  staged_app="$staging_dir/aab_installer.app"
  staged_runtime="$staged_app/Contents/Resources/runtime"
  mkdir "$staging_dir"
  ditto "$APP_PATH" "$staged_app"
  find "$staged_app/Contents" -type f -print0 > "$WORK_DIR/app-files"
  while IFS= read -r -d '' binary; do
    thin_binary "$binary" "$mach_arch"
  done < "$WORK_DIR/app-files"

  if [[ "$INCLUDE_PLATFORM_RUNTIME" == "1" ]]; then
    arch_root="$RUNTIME_ROOT/macos/$runtime_arch"
    validate_platform_runtime "$arch_root" "$mach_arch"
    mkdir -p "$staged_runtime/macos"
    ditto "$arch_root" "$staged_runtime/macos/$runtime_arch"
    thin_binary "$staged_runtime/macos/$runtime_arch/adb/adb" "$mach_arch"
  fi

  # Xcode signs the build before packaging. Seal and verify the final bundle.
  codesign --force --sign - --entitlements "$PROJECT_ROOT/macos/Runner/Release.entitlements" "$staged_app"
  codesign --verify --deep --strict "$staged_app"
  ln -s /Applications "$staging_dir/Applications"
  dmg_name="AAB-Installer-macos-$runtime_arch.dmg"
  hdiutil create -volname "$volume_name" -srcfolder "$staging_dir" \
    -format UDZO "$WORK_DIR/$dmg_name"
  hdiutil verify "$WORK_DIR/$dmg_name"
  artifacts+=("$dmg_name")
done

# Publish after every requested image has passed verification.
for dmg_name in "${artifacts[@]}"; do
  mv -f "$WORK_DIR/$dmg_name" "$DIST_DIR/$dmg_name"
  echo "已生成 $DIST_DIR/$dmg_name"
done
