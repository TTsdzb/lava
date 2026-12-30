# Lava

原生、轻量、纯本地优先的 Markdown 笔记应用，基于 **Rust + Native Shell (`nsh` `0.11.1`) + `nsh-m3` (`0.4.2`)** 构建，面向 **Linux、Windows、macOS 与 Android**（无 Electron / WebView 依赖）。

## 核心特性

- **目录即知识库**：直接读写本地 Markdown 文件夹，零数据库锁定。文件树默认折叠，并与已打开标签页、当前激活笔记、浏览历史、反向链接面板状态一并按知识库保存在本机 `device.json` 中；移动或重命名自动重写全库 AST 链接。
- **富格式阅读与写作**：
  - 支持基础 Markdown、`==高亮==`、`||黑幕||`、12+ 可折叠 Callout、11 种可点击写回的任务复选框。
  - 原生 RaTeX LaTeX 公式渲染、纯 Rust `mermaid-rs-renderer` SVG 图表与磁盘缓存。
  - 内置 **17 套**与界面主题严格隔离的代码高亮主题（`CodeTheme`）；阅读/编辑/分屏三模式及双向同步滚动。
  - 4 类补全（LaTeX 模糊匹配 / Callout / 库内路径与 `#标题` / 代码语言）、`Ctrl+Click` / `F12` 跳转、URL 粘贴自动成链、GFM 表格快捷键、快速切换（`Mod+P`）与命令面板（`F1` / `Mod+Shift+P`）。
- **规范化格式化与 Frontmatter**：保存时自动运行 `dprint-plugin-markdown` + AST 安全保护层（保护 `==` / `||` / `$` / Callout / 复选框）与中英文间距修正，支持选区/表格格式化、单步 `Ctrl+Z` 撤销，以及仅原地更新既有 YAML Frontmatter 的 `last-update`。
- **自动媒体管理与压缩**：统一按 BLAKE3 前 16 位哈希命名与去重；SVG 直通；桌面端将静态图转为 AVIF/WebP、动图转为动态 WebP，并通过本机 `ffmpeg`（未安装时原样保留并提示）处理音视频；移动端新媒体先暂存至 `assets-tmp/`，桌面端打开后原子转正并重写链接；支持手动扫描与清理孤立附件。
- **本地索引、冲突合并与莫奈主题**：增量内存索引与磁盘缓存支持全文/正则/目录搜索及反向链接；`notify` 文件监听 + 轮询兜底，内置 Syncthing 冲突与脏缓冲 Myers 行级对比合并（左红 `−` / 右绿 `+` + 实时预览）；Material 3 + 莫奈取色（支持桌面/平板/手机四档自适应布局、Android 12+ 壁纸取色与图片量化提色）。

## 下载与安装

### GitHub Releases

前往 [Releases](https://github.com/TTsdzb/lava/releases) 下载对应平台产物（`SHA256SUMS.txt` 提供校验和）：

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| Linux (x86_64) | `lava-v<ver>-linux-x86_64.tar.gz` | GTK 4 原生运行，解压后运行 `Lava/Lava` |
| Windows (x86_64) | `lava-v<ver>-windows-x86_64.zip` | 解压后运行 `Lava/Lava.exe` |
| macOS (arm64) | `lava-v<ver>-macos-arm64.zip` | **ad-hoc 自签名**；若首次打开被 Gatekeeper 拦截，可执行 `xattr -cr /Applications/Lava.app` 后再启动 |
| Android (arm64-v8a) | `lava-v<ver>-android-arm64.apk` | 已通过发布密钥签名，支持 API 26+ |

### Arch Linux (AUR)

仓库 [`packaging/aur/lava-bin/`](packaging/aur/lava-bin/) 提供了遵循 Arch Packaging Guidelines 的 `lava-bin` `PKGBUILD` 与 `.SRCINFO`（指向最新 GitHub Release 的预编译 x86_64 包）。将对应的 GitHub Release 公开后即可在该目录执行 `makepkg -si` 安装或推送至 AUR。

## 配置分层

- **库级共享配置 `<vault>/.lava.json`**：随知识库同步（外观模式、默认莫奈种子色、代码主题、字号/行高/可读行宽、格式化选项、媒体压缩策略、Frontmatter 与忽略规则）。打开已有库不会擅自创建该文件。
- **设备级本机配置 `<data_dir>/device.json`**：仅留本机（最近 8 个知识库、窗口与分屏比例、每库独立会话状态：`openTabs` / `activeTab` / `navHistory` / `backlinksPanelOpen` / `expandedFolders`、`ffmpeg` 路径、编辑器字体缓存、Android 壁纸取色开关与自定义快捷键）。

## 首次启动与 Android 权限

- 首次启动仅显示居中的 **「打开知识库」** 主操作与最近打开列表（不提前展示配色选择，避免打开知识库读取 `.lava.json` 后发生跳变）。
- Android 11+ 会引导授予 `MANAGE_EXTERNAL_STORAGE`（Android 8–10 请求传统读写权限），切回前台自动复检；也可先使用应用私有本地库 `<data_dir>/vaults/local`。
- 若设置了环境变量 `LAVA_VAULT`，启动时会优先打开指定目录。

## 本地开发与验证

依赖 Rust（Edition 2024）、NSH `0.11.1` 以及目标平台原生依赖（Linux 需 GTK 4 开发包；Android 需 SDK、NDK 与 JDK 21）。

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

依赖隔离检查：

```sh
cargo tree -p lava-core                              # 零 nsh-*
cargo tree -p nsh-app-lava                           # 零 onig / onig_sys
cargo tree -p nsh-app-lava --target aarch64-linux-android  # 零 onig / ravif / rav1e / webp-animation / libwebp / which
```

## 自动化构建与发布

- **CI**（[`.github/workflows/ci.yml`](.github/workflows/ci.yml)）：推送 `main` 或发起 PR 时在 `ubuntu-24.04` 执行 `cargo fmt --check`、`clippy`、`cargo test` 与 `nsh check`。
- **Release**（[`.github/workflows/release.yml`](.github/workflows/release.yml)）：推送形如 `v*` 的标签（如 `git tag v0.1.0 && git push origin v0.1.0`）时，并行编译 `linux-x86_64`、`windows-x86_64`、`macos-arm64`（ad-hoc 自签）与 `android-arm64`（使用 Repository Secrets `ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD`、`ANDROID_KEYSTORE_BASE64`、`ANDROID_KEYSTORE_PASSWORD` 签名），生成 `SHA256SUMS.txt` 并创建 **草稿 Release** 供手动检查后发布。

## 文档与许可

- 设计与交互规范：[DESIGN.md](DESIGN.md)、[docs/ui-design.md](docs/ui-design.md)
- 需求与技术设计：[docs/requirements.md](docs/requirements.md)、[docs/tech-design.md](docs/tech-design.md)
- 开源协议：[MIT](LICENSE)
