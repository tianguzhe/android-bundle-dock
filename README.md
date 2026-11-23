# aabTools

用于本地处理 Android `.aab` 文件，并提供 macOS 和 Windows 桌面应用。

## 功能

- 使用签名文件生成并安装 `.apks`
- 删除 AAB 中的混淆映射元数据
- 使用 JDK `jarsigner` 重新签名处理后的 AAB
- 生成并安装处理后的 `.apks`
- 选择 Android 设备并查看实时处理日志

## 环境要求

脚本需要以下工具：

- `java`
- 完整 JDK 提供的 `jarsigner`
- `zip`
- `zipinfo`
- `adb`
- `bundletool-all-1.17.1.jar`

另外需要一台已连接并可被 `adb devices` 识别的 Android 设备，以及可用的 `.jks` 签名文件。

## 配置脚本

复制配置示例并填写签名信息：

```sh
cp config.ini.example config.ini
```

配置文件格式如下：

```ini
[signinfo]
keystore-path=novelworld.jks
alias=key0
password=your_keystore_password
alias-pwd=your_key_password
```

`keystore-path` 支持相对路径和绝对路径。相对路径默认相对于脚本所在目录解析。`config.ini` 支持 LF 和 CRLF 换行格式。

请将签名文件和真实的 `config.ini` 保存在本机，不要提交到仓库。

## 使用脚本

直接安装 AAB：

```sh
./install_aab.sh /path/to/app.aab
```

删除混淆映射后重新签名并安装：

```sh
./remove_aab_mapping.sh /path/to/app.aab
```

第二个脚本会先复制输入 AAB，再从临时副本中删除以下 ZIP 条目：

- `META-INF/*`
- `BUNDLE-METADATA/com.android.tools.build.obfuscation/*`

原始 AAB 不会被修改。脚本随后使用 `jarsigner` 生成 `${name}_jarsigner_signed.aab`，再使用 bundletool 生成并安装对应的 `.apks`。

## Flutter 桌面应用

应用源码位于 `aabTools/`。

```sh
cd aabTools
flutter pub get
flutter run -d macos
flutter run -d windows
```

macOS DMG 和 Windows 安装包的构建说明位于 [aabTools/docs/packaging.md](aabTools/docs/packaging.md)。应用运行时会优先使用打包资源中的 `bundletool.jar`、`adb`、Java 和 `jarsigner`，开发环境中也可以使用 `PATH` 中的工具。
