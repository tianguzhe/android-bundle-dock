# Bundled Android runtime

Place the shared runtime files in this directory before packaging the desktop app. Binary files are intentionally omitted from the repository and must be supplied by the release process. The standard macOS DMG keeps the package small and uses Java, `jarsigner`, and adb from PATH. To create a self-contained macOS DMG, set `AAB_INCLUDE_PLATFORM_RUNTIME=1` when running `packaging/macos/create-dmg.sh`.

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

`bundletool.jar` is shared by all platforms. The mapping-removal installation action uses the JDK `jarsigner` executable to sign the cleaned AAB. `adb` and the Java runtime are architecture-specific. Keep Java runtime support files beside `bin/java`, `bin/keytool`, and `bin/jarsigner`, and keep Windows adb support DLLs beside `adb.exe` when the selected adb build requires them. The application falls back to `adb`, `java`, and `jarsigner` available on PATH, including in the standard macOS DMG. A self-contained macOS package can include the matching platform binaries with `AAB_INCLUDE_PLATFORM_RUNTIME=1`.
