# 运行资源

`bundletool.jar` 由 macOS 和 Windows 共用。标准安装包使用本机的 Android Platform Tools 和 JDK。

如需打包 adb 和 Java，将对应的架构文件放入以下目录。保留完整 JDK，以及 adb 需要的配套文件。

```text
resources/runtime/
  bundletool.jar
  macos/
    arm64/
      adb/adb
      java/bin/java
      java/bin/keytool
      java/bin/jarsigner
    x64/
      adb/adb
      java/bin/java
      java/bin/keytool
      java/bin/jarsigner
  windows/
    x64/
      adb/adb.exe
      java/bin/java.exe
      java/bin/keytool.exe
      java/bin/jarsigner.exe
```

打包时通过额外配置把对应平台目录加入资源，例如 macOS：

```sh
npm run tauri build -- --config '{"bundle":{"resources":{"../resources/runtime/bundletool.jar":"runtime/bundletool.jar","../resources/runtime/macos/":"runtime/macos/"}}}'
```

Windows 把 `macos/` 换成 `windows/`。可用 `AAB_RUNTIME_ROOT` 指定运行时的资源目录。
