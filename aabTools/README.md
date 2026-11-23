# AAB Installer

A Material 3 Flutter desktop application for installing Android App Bundles to a selected USB-connected Android device.

## Development

```bash
flutter pub get
flutter run -d macos
flutter run -d windows
```

Release packaging commands are documented in `docs/packaging.md`. The macOS DMG helper is `packaging/macos/create-dmg.sh`, and the Windows installer uses `packaging/windows/aab-installer.iss`.

The app checks for `adb`, `java`, `resources/runtime/bundletool.jar`, and the JDK `jarsigner` executable when the mapping-removal action is used. During development, `adb`, `java`, and `jarsigner` may be supplied through `PATH`. Release packages include the shared JAR files described in `resources/runtime/README.md`. The standard macOS DMG uses Java and adb from `PATH`; set `AAB_INCLUDE_PLATFORM_RUNTIME=1` when a self-contained macOS package is required.

## Install flow

1. Choose or drag an `.aab` file into the app.
2. Connect an Android device with USB debugging enabled.
3. Refresh devices and select an authorized device.
4. Drop or select a custom keystore below the AAB selector, then enter its alias and password. Select “保存签名配置” to keep these settings for later. To use automatic debug signing, switch modes and confirm when starting installation.
5. Start the installation or choose `删除混淆映射后安装` to remove mapping metadata, re-sign the bundle with `jarsigner`, build the APK Set, and install it.
6. Inspect the live command log.
