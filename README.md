<p align="center">
  <img src="assets/icon.svg" width="84" alt="Lava" />
</p>

<h1 align="center">Lava</h1>

<p align="center">
  基于 Rust + Native Shell 构建的轻量、原生、纯本地 Markdown 笔记应用，面向 Linux、Windows、macOS 与 Android，无 Electron / WebView 依赖。
</p>

## 界面预览

<p align="center">
  <img src="docs/screenshots/reading-light.png" alt="Lava 阅读模式（浅色 · 熔岩赤陶）" width="100%" />
</p>

| 分屏编辑与实时预览（深色 · 松林苔青） | 外观与莫奈主题设置 |
| :---: | :---: |
| <img src="docs/screenshots/split-dark.png" alt="Lava 分屏模式（深色 · 松林苔青）" width="100%" /> | <img src="docs/screenshots/settings-monet.png" alt="Lava 莫奈主题与代码高亮设置" width="100%" /> |

## 核心特性

- **目录即知识库**：直接读写本地普通 Markdown 文件夹，零私有数据库锁定，移动或重命名时自动重写全库链接。
- **富格式原生渲染**：原生支持基础 Markdown、17 套独立主题代码块、可折叠 Callout、多样任务复选框、`==高亮==`、`||黑幕||`、LaTeX 公式与 Mermaid 图表。
- **流畅源码写作**：提供阅读、编辑与双向同步分屏模式，支持 `Maple Mono` 等宽字体、4 类智能补全、表格快捷跳转、URL 粘贴成链及命令面板。
- **规范化自动排版**：支持保存时自动规范化 Markdown 结构与中英文间距、单步撤销，并在实际保存时自动维护 YAML Frontmatter 修改时间。
- **自动化媒体压缩**：附件统一按 BLAKE3 哈希命名去重，支持桌面端静图转 AVIF/WebP、动图转动态 WebP、音视频 `ffmpeg` 转码，以及移动端 `assets-tmp/` 延迟压缩与孤立附件清理。
- **本地检索与冲突合并**：内置增量全文/正则搜索、实时反向链接与外部同步冲突双栏对比合并，天然适配 Syncthing 等外部同步工具。
- **Material You 跨端自适应**：基于 Material Design 3 与莫奈动态取色（Android 12+ 默认跟随壁纸），原生适配桌面、平板与手机布局。

## 下载与安装

### GitHub Releases

前往 [Releases](https://github.com/TTsdzb/lava/releases) 下载对应平台产物（校验和见 `SHA256SUMS.txt`）：

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| Linux (x86_64) | `lava-v<ver>-linux-x86_64.tar.gz` | GTK 4 原生运行，解压后运行 `Lava/Lava` |
| Windows (x86_64) | `lava-v<ver>-windows-x86_64.zip` | 解压后运行 `Lava/Lava.exe` |
| macOS (arm64) | `lava-v<ver>-macos-arm64.zip` | **ad-hoc 自签名**；若被 Gatekeeper 拦截可执行 `xattr -cr /Applications/Lava.app` |
| Android (arm64-v8a) | `lava-v<ver>-android-arm64.apk` | 已通过发布密钥签名，支持 API 26+ |

### Arch Linux (AUR)

Arch Linux 用户可通过 AUR 安装预编译包 `lava-bin`（打包文件位于 [`packaging/aur/lava-bin/`](packaging/aur/lava-bin/)）：

```sh
paru -S lava-bin
# 或在仓库目录手动构建安装
cd packaging/aur/lava-bin && makepkg -si
```

## 配置与目录

- **库级配置 `<vault>/.lava.json`**：随知识库同步外观、莫奈种子色、代码主题、排版、格式化、媒体压缩、Frontmatter 与忽略规则，打开已有库不会擅自创建。
- **设备级配置 `<data_dir>/device.json`**：仅留本机，保存最近 8 个知识库、窗口布局、每库会话（标签页、历史、展开目录与面板状态）、`ffmpeg` 路径、字体缓存、壁纸取色开关与自定义快捷键。
- **启动与权限**：设置环境变量 `LAVA_VAULT` 可优先打开指定目录；首次启动仅显示「打开知识库」与最近列表；Android 11+ 引导授予 `MANAGE_EXTERNAL_STORAGE`（也可先使用私有本地库 `<data_dir>/vaults/local`）。

## 本地开发

依赖 Rust（Edition 2024）、NSH `0.11.1` 及目标平台原生依赖（Linux 需 GTK 4 开发包；Android 需 SDK、NDK 与 JDK 21）：

```sh
cargo run --offline
nsh run --offline --target linux
nsh run --offline --target android
```

提交前请遵守 [AGENTS.md](AGENTS.md) 并运行完整校验：

```sh
cargo fmt --all --check
cargo clippy --all-targets --workspace -- -D warnings
cargo test --workspace -- --nocapture
nsh check
nsh test --trace
```

Android 交叉 Clippy（Linux）：

```sh
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android26-clang" \
CC_aarch64_linux_android="$bin/aarch64-linux-android26-clang" \
CXX_aarch64_linux_android="$bin/aarch64-linux-android26-clang++" \
AR_aarch64_linux_android="$bin/llvm-ar" \
cargo clippy --lib -p nsh-app-lava --target aarch64-linux-android -- -D warnings
```

## 构建与发布

- **PR CI**（[`.github/workflows/ci.yml`](.github/workflows/ci.yml)）：在发起 PR 或手动触发时运行 `cargo fmt --check`、`clippy`、`cargo test` 与 `nsh check`。
- **Release**（[`.github/workflows/release.yml`](.github/workflows/release.yml)）：推送 `v*` 标签后并行构建 `linux-x86_64`、`windows-x86_64`、`macos-arm64`（ad-hoc 自签）与 `android-arm64`（使用 Repository Secrets 签名），生成 `SHA256SUMS.txt` 并创建草稿 Release。

## 文档与许可

- 设计与规范：[DESIGN.md](DESIGN.md)、[docs/ui-design.md](docs/ui-design.md)、[docs/requirements.md](docs/requirements.md)、[docs/tech-design.md](docs/tech-design.md)
- 开源协议：[MIT](LICENSE)
