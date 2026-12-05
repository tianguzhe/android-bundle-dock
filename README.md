# BundleDock

用于在 Android 设备上安装 APK 和 Android App Bundle（AAB）的桌面应用，基于 Tauri 2（Rust 后端 + React 前端），支持 macOS 和 Windows。

## 功能

| 模块 | 应用行为 |
| --- | --- |
| AAB | 点击选择或拖入 `.aab`，读取大小、包名和版本。 |
| APK | 点击选择或拖入 `.apk`，通过 ADB 使用原有签名安装。 |
| 设备 | 实时监听 ADB 设备列表，插拔或授权时自动更新。当前没有可用的目标时，自动选择已授权设备。 |
| 签名 | 支持自定义 Keystore 和本机调试密钥。保存自定义配置后，打开同包名的 AAB 会自动回填。自定义签名会与 AAB 的证书做 SHA-256 比对，签名不一致时显示红色提示。 |
| 直接安装 | 用 bundletool 为选定设备生成临时 APK Set，再指定该设备安装。 |
| 移除映射后安装 | 复制 AAB，移除旧签名和混淆映射，使用 `jarsigner` 重签并构建 APK Set。输出文件保存在原 AAB 同目录。 |
| 日志与设置 | 显示进度并支持取消，实时查看、复制、清空和导出日志。可以切换主题、重新检查工具链和清理遗留临时文件。 |

## 开发

需要 Rust stable、Node.js 20+，以及 Tauri 的[平台依赖](https://tauri.app/start/prerequisites/)（macOS：Xcode Command Line Tools；Windows：Visual Studio C++ Build Tools 和 WebView2）。运行应用还需要 Android Platform Tools 和 JDK。bundletool 1.17.1 位于 `resources/runtime/bundletool.jar`。

```sh
npm install
npm run tauri dev     # 启动开发版（前端热更新）
npm test              # 前端单元测试
cargo test --manifest-path src-tauri/Cargo.toml
```

目录结构：

| 路径 | 内容 |
| --- | --- |
| `src/` | React + TypeScript 前端（Tailwind CSS、shadcn/ui） |
| `src-tauri/src/` | Rust 后端：AAB 解析、签名、安装流程；`commands.rs` 是前后端接口 |
| `resources/` | 图标和打包进应用的运行资源 |

应用从打包资源、Android SDK、JDK 安装目录或 `PATH` 查找工具。也可设置 `AAB_RUNTIME_ROOT` 来指定运行资源目录。设置和签名配置位于 macOS 的 `~/Library/Application Support/AAB Installer/settings.json` 或 Windows 的 `%APPDATA%\AAB Installer\settings.json`。

## 打包

在目标平台执行 `npm run tauri build`。macOS 生成 `.app` 和 `.dmg`，Windows 生成 NSIS 安装包，产物在 `src-tauri/target/release/bundle/`。

标准安装包包含 bundletool。自带 adb 和 JDK 的打包方式见 [运行资源说明](resources/runtime/README.md)。

## 发布

安装 `uv`，并确认 `origin` 已配置 GitHub SSH 地址。在干净的工作区运行发布脚本：

```sh
uv run scripts/release.py 0.2.0
uv run scripts/release.py patch
```

脚本同步项目版本和锁文件，将版本提交与 `vX.Y.Z` tag 一起推送到 `origin`。如果推送失败，解决 Git 错误后，用相同的完整版本号重试。

GitHub Actions 在 macOS 和 Windows 上运行测试，构建 macOS Universal `.dmg` 和 Windows x64 NSIS `.exe`，并将两个安装包与 `SHA256SUMS.txt` 一起上传到 GitHub Release。`0.2.0-beta.1` 等预发布版本会标记为 Pre-release。

发布前可以使用预览模式检查目标版本和 tag：

```sh
uv run scripts/release.py 0.2.0 --dry-run
```

已推送的 tag 如需用新版工作流重新打包，可在 GitHub 的 Release 工作流里选择 **Run workflow**，填写原 tag。也可以通过 SSH 推送一条重试分支。下面以 `v0.2.0` 为例。

```sh
git push origin main:refs/heads/codex/release-retry/v0.2.0
```
