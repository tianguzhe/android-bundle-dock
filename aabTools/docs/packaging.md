# Desktop packaging

## Runtime resources

Before producing a release build, place the matching runtime files under `resources/runtime/`. The app looks for the architecture-specific `adb`, `java`, `keytool`, and `jarsigner`, plus the shared `bundletool.jar`, before falling back to tools on `PATH` during development.

```text
resources/runtime/
  bundletool.jar
  macos/arm64/adb/adb
  macos/arm64/java/bin/java
  macos/arm64/java/bin/keytool
  macos/arm64/java/bin/jarsigner
  macos/x64/adb/adb
  macos/x64/java/bin/java
  macos/x64/java/bin/keytool
  macos/x64/java/bin/jarsigner
  windows/x64/adb/adb.exe
  windows/x64/java/bin/java.exe
  windows/x64/java/bin/keytool.exe
  windows/x64/java/bin/jarsigner.exe
```

Use a universal macOS build as input to produce both macOS installers. Windows uses its own x64 build. Keep the complete Java runtime and any adb support files in their respective directories. The app stores settings in the operating system application-data directory and creates install intermediates under the system temporary directory.

## macOS

```bash
flutter build macos --release
./packaging/macos/create-dmg.sh
```

The packaging script writes one DMG per architecture present in the release build.

- `dist/AAB-Installer-macos-arm64.dmg` for Apple Silicon
- `dist/AAB-Installer-macos-x64.dmg` for Intel Macs

Each DMG contains an app with matching architecture slices for the executable and frameworks, bundletool, and an Applications shortcut. The standard DMG uses Java, jarsigner, and adb from PATH. When `AAB_INCLUDE_PLATFORM_RUNTIME=1` is set, it also includes the matching Java runtime, keytool, jarsigner, and adb. Each app uses an ad hoc signature. Use a Developer ID signature and notarization for public distribution.

To stage runtimes outside the source tree, set `AAB_RUNTIME_ROOT` to a directory with the same layout. The local build uses `build/macos-runtime/`.

```bash
AAB_RUNTIME_ROOT="$PWD/build/macos-runtime" ./packaging/macos/create-dmg.sh
```

The local DMG includes bundletool from `resources/runtime/`. The local DMG uses bundletool 1.18.3, Android platform-tools 35.0.2, and Temurin 21.0.13.1+2. A complete JDK or a Java image produced with `jlink` can be staged for each architecture. For the Java image, use the matching JDK’s `jmods` directory with `--add-modules java.se,jdk.crypto.ec,jdk.unsupported,jdk.zipfs` and keep the resulting image intact.

## Windows

```powershell
flutter build windows --release
```

Install [Inno Setup](https://jrsoftware.org/isinfo.php), then compile `packaging/windows/aab-installer.iss` with `iscc` from the repository root. The script packages `build/windows/x64/runner/Release` and writes the installer to `dist/`.

```powershell
New-Item -ItemType Directory -Force dist | Out-Null
iscc packaging\windows\aab-installer.iss
```

The Windows script targets x64 and creates Start Menu and Desktop shortcuts. Confirm that the release directory contains the runtime resources before compiling the installer.
