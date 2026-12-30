# Lava 技术架构与详细设计文档（Tech Design v1.0）

> **产品定位**：基于 Rust + Native Shell (`nsh` `0.11.1`) + `nsh-m3` (`0.4.2`) 构建的跨平台原生轻量化本地 Markdown 笔记应用。
> **目标平台**：Linux (GTK 4)、Windows (Win32 / Direct2D)、Android (API 26+，手机与平板)。
> **依据文档**：[requirements.md](file:///home/liusq/workspace/lava/docs/requirements.md)（v1.2）、[ui-design.md](file:///home/liusq/workspace/lava/docs/ui-design.md)、生态依赖调研报告（Swarm `#9` by `@research-core`）及项目工作区 `.nsh/types/nsh/*.d.ts` 实测接口定义。
> **设计原则**：零 WebView、零中心数据库、Syncthing 友好、核心领域纯 Rust 可测、所有 NSH/crate API 均经源码与类型声明实测验证。
> **工程约束（[AGENTS.md](file:///home/liusq/workspace/lava/AGENTS.md) & Workspace Lints）**：全仓禁止 `unwrap` / `expect` 系列方法（`clippy::unwrap_used = "deny"`、`clippy::expect_used = "deny"` 及 `clippy.toml` `disallowed-methods`）；避免 `unsafe` 代码块，确需使用时须紧贴代码块上方以 `// SAFETY:` 注明使用原因、原因参照（如有）与所调 `unsafe` 接口的约束/契约（`unsafe_op_in_unsafe_fn = "deny"`、`clippy::undocumented_unsafe_blocks = "deny"`、`clippy::multiple_unsafe_ops_per_block = "deny"`）。

---

## 1. 整体架构与 Crate / 模块分层

### 1.1 分层原则与依赖方向

遵循 NSH Coding Guides「依赖严格向下、纯领域逻辑与 NSH 引擎解耦」的原则，Lava 采用 **三层架构 + Cargo 双 Crate Workspace**，确保全部核心算法（路径规范化、AST 链接重写、Markdown 扩展解析、格式化保护、搜索索引、Monet HCT 计算、媒体转码状态机）均可通过 `cargo test -p lava-core` 在无图形引擎环境下独立高速验证。

```mermaid
flowchart TB
    subgraph UI["Presentation & Reactive Shell (crate: nsh-app-lava, src/)"]
        Shell["Adaptive Shell (Compact / Medium / Expanded / Large)"]
        Pages["Feature Views (Workspace / Sidebar / Settings / Conflicts / Orphan Assets)"]
        UiKit["App UI Layer (src/ui/ wrapping nsh-m3 0.4.2 + nsh-base 0.11.1)"]
        Stores["Reactive Stores (Copy structs of Signal / Stored / global)"]
        Shell --> Pages --> UiKit
        Pages --> Stores
    end

    subgraph Core["Headless Domain Core (crate: lava-core, Pure Rust, Zero NSH UI deps)"]
        Vault["vault/ (Atomic IO, Watcher, Conflict Detector, Config Split)"]
        Link["links/ (Vault-Root Resolver, AST Rewriter, Heading Slugger)"]
        Md["markdown/ (Parser, Extension Registry, LavaDocument IR, Callout/Checkbox/Spoiler)"]
        Fmt["format/ (dprint-plugin-markdown + Protect/Unprotect + CJK Passes)"]
        Render["render/ (Mermaid SVG + Cache, Isolated Syntax Theme Engine)"]
        Media["media/ (BLAKE3, AVIF/WebP Encode & Decode Fallback, ffmpeg, assets-tmp)"]
        Index["index/ (Full-text Regex Search, nucleo-matcher, Backlinks)"]
        Theme["theme/ (Monet HCT Palette, Font Discovery & Zip Installer)"]
    end

    subgraph Platform["Platform Adapters (src/platform/ & Cargo target cfg)"]
        Linux["Linux GTK4 (nsh-platform-linux, Desktop Transcode, move_to_trash)"]
        Windows["Windows Win32 (nsh-platform-windows, CREATE_NO_WINDOW, retry persist)"]
        Android["Android API 26+ (MANAGE_EXTERNAL_STORAGE, accent_color -> AdaptiveColor, assets-tmp only)"]
    end

    Stores --> Core
    UiKit --> Render
    Stores --> Platform
    Core -. "Adapter Traits" .-> Platform
```

### 1.2 Cargo Workspace 与目录结构

保持现有 `nsh.json`（`"rust": "."`, `"root": "App"`）不变，仅将根 `Cargo.toml` 的 `[workspace]` 扩展为包含纯 Rust 领域库 `crates/lava-core`：

```text
lava/
├── Cargo.toml                         # Workspace root + nsh-app-lava (UI & NSH entry)
├── nsh.json                           # NSH manifest (android.permissions, minSdk=26, root=App)
├── nsh.lock                           # Locked nsh-m3 0.4.2
├── assets/
│   ├── icons/                         # Material Symbols Rounded SVGs (single icon family)
│   └── themes/                        # Embedded .tmTheme syntax presets (GitHub/One/TokyoNight/RoséPine)
├── crates/
│   └── lava-core/                     # Pure Rust headless domain library (zero nsh-* deps)
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── config/                # VaultConfig (.lava.json) & DeviceConfig (device.json)
│           ├── text_coords/           # Utf16LineIndex: UTF-8 byte <-> UTF-16 offset/position mapper
│           ├── vault/                 # VaultFs, atomic_write, watcher, conflict, ignore rules
│           ├── links/                 # VaultPath, slugify, link_extractor, link_rewriter
│           ├── markdown/              # LavaDocument IR, ExtensionRegistry, callout/checkbox/spoiler/highlight
│           ├── frontmatter/           # yaml-rust2 reader + surgical date/last-update patcher
│           ├── format/                # FormatterPipeline, SyntaxProtector, dprint wrapper, CJK passes
│           ├── mermaid/               # DiagramRenderer trait, mermaid-rs-renderer impl, disk/LRU cache
│           ├── syntax/                # SyntaxEngine (syntect + two-face), isolated CodeTheme registry
│           ├── media/                 # Blake3 naming, avif_fallback (zenavif), desktop transcode, orphan scan
│           ├── index/                 # VaultIndex, full-text/regex search, nucleo switcher, backlinks
│           ├── completion/            # CompletionRegistry & built-in providers (LaTeX/Callout/Path/Lang)
│           ├── commands/              # CommandId, CommandSpec, CommandRegistry metadata
│           ├── theme/                 # Monet HCT generator (material-colors) + M3 token mapper
│           └── fonts/                 # Maple Mono NF CN detector (fontdb) + zip installer
└── src/                               # nsh-app-lava (NSH Rust UI crate)
    ├── lib.rs                         # #[native_module("lava/native")], App root, app_window()
    ├── main.rs                        # Desktop runner (`cargo run`)
    ├── platform/
    │   ├── mod.rs                     # TrashAdapter, StoragePermissionAdapter, WallpaperColorAdapter
    │   ├── desktop.rs                 # Linux/Windows: file_dialog(), move_to_trash(), ffmpeg runner
    │   └── android.rs                 # API 26–30+ storage permission bridge, resume rescan
    ├── store/                         # Copy handles of Signal<T>/Stored<T>; private fields, methods only
    │   ├── mod.rs                     # AppStores context bundle
    │   ├── vault_store.rs             # File tree, active vault, watcher loop, conflict list
    │   ├── workspace_store.rs         # Multi-tab state, nav history, reading/edit/split mode, dirty buffers
    │   ├── search_store.rs            # Vault search query/results, backlinks, Quick Switcher state
    │   ├── theme_store.rs             # Active Monet scheme, set_tokens/set_color_scheme bridge, syntax theme
    │   ├── media_store.rs             # Desktop assets-tmp transcode queue, progress, AVIF fallback cache
    │   └── font_store.rs              # Maple Mono NF CN status, download progress, register_font
    ├── ui/                            # App-owned M3/M3E styled controls (zero raw hex literals)
    │   ├── mod.rs
    │   ├── theme.rs                   # Semantic token accessors (`theme().color(...)`), motion tokens
    │   ├── icon.rs                    # Drawn SVG icons (Material Symbols Rounded)
    │   ├── controls.rs                # Button, IconButton, SegmentedModeBar, Select, Switch, Dialog, Toast
    │   ├── doc_render/                # nsh_base::text_view::Document adapter + CustomNodeRenderer registry
    │   │   ├── mod.rs                 # LavaDocument -> nsh_base::text_view::Document converter
    │   │   ├── code_block.rs          # Isolated-theme CodeBlockView (line numbers, lang badge, copy, h-scroll)
    │   │   ├── callout.rs             # Foldable 12+ Obsidian Callout card
    │   │   ├── checkbox.rs            # Diverse checkbox renderer + popover state picker + writeback
    │   │   ├── spoiler.rs             # ||黑幕|| hover/tap interactive pill
    │   │   ├── mermaid.rs             # Async SVG card + click-to-lightbox + error fallback
    │   │   └── media_cards.rs         # Image (+ AVIF fallback + |width/|center), Video, AudioCard
    │   └── overlays/                  # CommandPalette, DiffConflictModal, ImageLightbox, OrphanCleanupModal
    ├── shell/
    │   ├── mod.rs                     # Official M3 breakpoint router (<600 / 600–839 / 840–1199 / >=1200)
    │   ├── desktop_shell.rs           # Hidden TitleBar + NavRail + ResizablePanelGroup + Tabs
    │   ├── tablet_shell.rs            # 80dp NavRail + Collapsible Sidebar + Backlinks Sheet
    │   └── mobile_shell.rs            # NavStack + AppBar + Left Sheet Drawer + .pb_keyboard() Toolbar
    └── features/                      # Workspace panes (Reading / Editor / Split), Sidebar, Settings, Onboarding
```

### 1.3 可扩展模块化注册架构（Core Registry Traits）

为满足需求规格书 §3.4、§4 与 §8 的可扩展性要求，所有可变扩展点均定义为显式 Trait + Registry，内置功能本身也以相同接口注册，后续增量扩展无需修改主干流水线：

```rust
// 1. Markdown 扩展语法注册（解析 + 格式化保护协同）
pub trait MarkdownExtensionPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    /// 在格式化阶段保护该扩展语法（mask -> dprint -> unmask）
    fn mask_for_format<'a>(&self, input: &'a str, vault: &mut MaskTable) -> Cow<'a, str> {
        Cow::Borrowed(input)
    }
    /// 识别块级或行内自定义语法，返回 LavaBlock::Custom / LavaInline::Custom
    fn transform_document(&self, doc: &mut LavaDocument, source: &str);
}

// 2. Reading 视图自定义节点渲染器注册（映射到 TextView::render_custom）
pub type CustomNodeRenderFn =
    Box<dyn Fn(&nsh_base::text_view::CustomNode, &RenderContext) -> AnyElement + 'static>;

pub struct CustomNodeRendererRegistry {
    renderers: HashMap<&'static str, CustomNodeRenderFn>,
    // 内置注册: "callout", "mermaid", "spoiler", "task_ext", "video", "audio", "frontmatter"
}

// 3. 编辑器补全源注册（映射到 Editor::on_completion_request -> present_completions）
//    注：EditorCompletionRequest 的 offset/query_start/position 均为 UTF-16 码元，
//    由 lava_core::text_coords::Utf16LineIndex 统一换算为 UTF-8 cursor_byte 后传入 Provider，
//    返回的替换 UTF-8 字节区间再换算回 UTF-16 EditorRange。
pub struct CompletionContext<'a> {
    pub doc_text: &'a str,
    pub coords: &'a Utf16LineIndex,
    pub cursor_byte: usize,
    pub query_start_byte: usize,
    pub cursor_pos_utf16: EditorPosition,
    pub trigger: CompletionTrigger,
    pub trigger_char: Option<&'a str>,
    pub current_note: &'a VaultPath,
    pub vault_index: &'a VaultIndexSnapshot,
    pub enabled: &'a EditorEnhancementsConfig,
}

pub trait CompletionProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn trigger_chars(&self) -> &'static [&'static str];
    fn provide(&self, ctx: &CompletionContext<'_>) -> Option<Vec<CompletionCandidate>>;
}

// 4. 格式化流水线 & 代码块嵌入式格式化钩子
pub trait TextFormatPass: Send + Sync {
    fn id(&self) -> &'static str;
    fn apply(&self, input: &str, config: &FormatConfig) -> Result<String, FormatError>;
}

pub trait EmbeddedCodeFormatter: Send + Sync {
    fn supports_language(&self, lang: &str) -> bool;
    fn format_code(&self, lang: &str, code: &str, line_width: u32) -> Result<Option<String>, FormatError>;
}

// 5. 命令面板与快捷键统一命令注册（单事实源：Palette + Shortcut + Menu + Toolbar）
pub struct CommandDescriptor {
    pub id: &'static str,           // e.g. "format.document", "media.scan_assets_tmp"
    pub label: &'static str,        // e.g. "格式化当前文档"
    pub keywords: &'static [&'static str],
    pub group: &'static str,        // "格式化", "笔记", "视图", "媒体与同步"
    pub default_shortcut: Option<&'static str>, // e.g. Some("shift+alt+f")
    pub desktop_only: bool,
    pub requires_editor: bool,
}

// 6. 图表渲染器抽象（解耦 Mermaid 实现，允许无缝切换备选引擎）
pub trait DiagramRenderer: Send + Sync {
    fn language(&self) -> &'static str; // "mermaid"
    fn render_svg(&self, source: &str, theme: &DiagramTheme) -> Result<String, DiagramError>;
}
```

---

## 2. 经验证的依赖与 Crate 选型矩阵

以下选型整合了 Swarm `#9`（`@research-core` 对 crates.io / docs.rs 与跨平台编译特性的逐项验证）与工作区 `.nsh/types/nsh/*.d.ts` 实测结果。

### 2.1 核心框架依赖（NSH `0.11.1` & `nsh-m3` `0.4.2`）

| Crate | 版本 | 启用 Features | 用途与裁剪说明 |
| --- | --- | --- | --- |
| `nsh-core` | `0.11.1` | 默认 | 宿主原语（`view`/`text`/`scroll`/`image`/`svg`/`list`/`video`）、响应式信号、`audio_player`、剪贴板/选择器自由函数（`set_clipboard_text`/`clipboard_image`/`clipboard_files`/`pick_images`/`pick_files`）、`register_font`、`set_tokens`、`accent_color`、`window`、`data_dir`/`cache_dir` |
| `nsh-base` | `0.11.1` | **`default-features = false, features = ["editor", "math"]`** | `TextView`（含 RaTeX + KaTeX 原生数学排版）、`Editor`、`DiffView`（由 `editor` 特性启用，**不存在独立的 `diff-view` 特性**）、`Command`、`ResizablePanelGroup`、`Tabs`、`Dialog`、`Sheet`、`ShortcutInput`。**必须关闭默认特性**以剔除 `plot`/`rich-editor`/`term`，并且**必须排除 `highlight`**——因 `nsh-base/highlight` 会在所有非 wasm 目标（含 Android）拉入 `syntect/regex-onig`（C 依赖 `onig_sys`），而 Lava 已采用 `.highlighting(false)` + 自定义 `render_code_block` 走纯 Rust `syntect/default-fancy` |
| `nsh-m3` | `0.4.2` | 默认 | M3/M3E 组件（`app_bar`/`navigation_rail`/`navigation_bar`/`drawer`/`bottom_sheet`/`button`/`icon_button`/`extended_fab`/`card`/`chip`/`text_field`/`slider`/`snackbar`/`theme_reveal`/`theme_toggle_button`）与 `nsh_m3::theme::{ColorScheme, ColorOverrides}` |
| `nsh-platform-linux` | `0.11.1` | **`default-features = false, features = ["svg", "net", "sound", "webp"]`** | Linux GTK 4.14+ 桌面后端（`[target.'cfg(target_os = "linux")'.dependencies]`）；`sound` 支撑 `audio_player`/`video`，`webp` 支撑原生动图 WebP 解码 |
| `nsh-platform-windows` | `0.11.1` | **`default-features = false, features = ["svg", "net", "media", "webp"]`** | Windows Win32 / Direct2D 桌面后端（`[target.'cfg(target_os = "windows")'.dependencies]`）；`media` 支撑 `audio_player`/`video`，`webp` 支撑原生动图 WebP 解码 |
| `nsh-platform-android` | `0.11.1` | **`default-features = false, features = ["svg", "editor", "math"]`** | Android API 26+ 后端（`[target.'cfg(target_os = "android")'.dependencies]`）；暴露 `nsh_platform_android::permissions::request`；关闭默认特性同样避免隐式拉入 `highlight`/`onig_sys` C 依赖 |

### 2.2 领域核心依赖矩阵（来源：Swarm `#9` 验证）

| 子系统 | 选定 Crate | 精确版本 | 关键 Feature / Target 约束 | 纯 Rust | 选型理由（对比被淘汰方案） | Linux / Windows / Android 兼容性说明 |
| --- | --- | --- | --- | --- | --- | --- |
| **Markdown AST 与链接重写** | `pulldown-cmark` | `0.13.6` | 默认（运行时开 `ENABLE_MATH`、`ENABLE_YAML_STYLE_METADATA_BLOCKS` 等） | 是 | 零 DOM 流式解析，`into_offset_iter()` 直接输出精确 UTF-8 字节区间，自动跳过代码块/数学公式/Frontmatter；比 `comrak`（需行列转字节且分配更重）更适合字节级无损重写 | 全平台零障碍 |
| **YAML Frontmatter** | `yaml-rust2` + 轻量外科补丁器 | `0.13.2` | 默认 | 是 | `yaml-rust2` 活跃维护、YAML 1.2 合规，负责只读解析；写回 `last-update` 使用 ~50 行顶层标量行补丁器（而非重序列化），100% 保留注释、键序、引号与未知 Obsidian 属性（未来若需复杂 YAML 修改可平滑接入 `yaml-edit` `0.3.6`） | 全平台零障碍 |
| **Markdown 规范格式化** | `dprint-plugin-markdown` | `0.22.1` | 默认 | 是 | Deno `deno fmt` 同款纯 Rust AST 格式化引擎，提供 `format_text` / `format_text_range`、`ConfigurationBuilder` 与嵌入式代码块回调；零 Node.js | 全平台原生运行；必须经保护层 mask/unmask 保护扩展语法 |
| **中英文间距与中文标点** | `pangu` + 文本跨度标点表 | `0.3.0` | 默认 | 是 | 轻量、无全局状态、活跃维护；相比 `autocorrect` `2.14.2`（携带数十种语言 `pest` 文法增大包体且 `load_config` 为进程级全局状态不利于独立开关与命令），用 `pulldown-cmark` `Event::Text` 遍历驱动 `pangu` + 确定性上下文中文标点规则更安全、体积更小 | 全平台零障碍；线程安全 |
| **纯 Rust Mermaid → SVG** | `mermaid-rs-renderer` | `0.3.1` | `default-features = false` | 是 | 支持 ~13 种主流图（flowchart/sequence/class/state-v2/ER/pie/gantt/mindmap/gitGraph 等），仅输出纯 SVG 原语（**无 `<foreignObject>`**），与 NSH `svg()` / `resvg` 兼容，渲染仅 2–6ms；关闭默认 feature 剔除 CLI 与重复 `resvg`；抽象在 `DiagramRenderer` 后备选 `selkie-rs` `0.3.0`；淘汰依赖 Chromium 的 `mermaid-rs` `0.1.1` | 全平台纯 Rust；Android 上需注入已注册 CJK 字体名防止 `resvg` 中文宽度裁切 |
| **隔离语法高亮引擎** | `syntect` + `two-face` | `5.3.0` / `0.5.2` | `syntect`: `default-features = false, features = ["default-fancy"]`；`two-face`: `default-features = false, features = ["syntect-fancy"]` | 是* | 150+ 语言（与 `bat` v0.26 同步），有状态逐行高亮；相比 `tree-sitter-highlight`（每语言一个 C/C++ grammar crate，Android APK 暴涨数十 MB），`syntect`+`two-face` 体积可控；**必须禁默认 `onig` 特性改用 `fancy-regex`** 消除 C 依赖 | 全平台 100% 纯 Rust；内置 Catppuccin/Nord/Gruvbox 等主题，缺失主题以 `.tmTheme` 嵌入 |
| **静态图缩放与 AVIF 编码** | `image` + `ravif` | `0.25.10` / `0.13.0` | `ravif` 仅 `[target.'cfg(not(target_os = "android"))'.dependencies]`；无 NASM 时用 `default-features = false, features = ["threading"]` | 是* | 纯 Rust `rav1e` + `avif-serialize`，比 C `libaom` 跨平台构建简单；移动端不做转码（写 `assets-tmp/`），故 `ravif` 仅编译进桌面端 | Linux/Windows 桌面端可用；x86_64 启用 `asm` 提速 2–4× 需装 `nasm`，无 `nasm` 可退纯 Rust |
| **AVIF 纯 Rust 解码兜底** | `zenavif` | `0.2.0` | 默认（内部基于 `rav1d-safe` / `rav1d` `1.1.0`） | 是 | 替代依赖 C `dav1d`（需 Meson/Ninja/NDK）的 `image/avif-native`；支持 8/10/12-bit、Alpha、Grid、ICC/CICP；备选零 `unsafe` 的 `heifer` `1.3.0` | 覆盖 Android API 26–30 与未装 AV1 扩展的 Windows，全平台零 C 依赖 |
| **动图 GIF/APNG → 动图 WebP** | `gif` + `png` + `webp-animation` | `0.14.2` / `0.18.1` / `0.10.0` | 均仅桌面端 `[target.'cfg(not(target_os = "android"))'.dependencies]`；解码兜底可选 `image-webp` `0.2.5` | 解码纯 Rust；编码 C (`libwebp-sys2`) | `image-webp` 仅能编码单帧无损 WebP，不支持动图编码；`webp-animation`（`cc` 编译 `libwebp-sys2`）支持完整有损/无损动图 WebP 封装，且仅限桌面端，对 Android NDK 零负担 | Linux/Windows 桌面编译顺畅；Android 完全不引入 C `libwebp` |
| **内容哈希** | `blake3` | `1.8.9` | 默认 | 是 | 极速 SIMD/NEON 哈希，取前 16 位十六进制（64-bit）命名媒体文件 | 全平台零障碍 |
| **本机 `ffmpeg` 探测** | `which` | `7.0.3` | 仅桌面端 `cfg(not(target_os = "android"))` | 是 | 标准 PATH 可执行文件探测，支持设备级手动路径覆盖 | 仅 Linux/Windows |
| **全文/正则搜索与快速切换** | `regex` + `aho-corasick` + `memchr` + `nucleo-matcher` | `1.13.1` / `1.1.5` / `2.8.1` / `0.3.1` | 默认 | 是 | 相比 `tantivy` `0.27.0`（默认分词对 CJK 差、不支持跨 token 正则如 `\[!warning\]`、增包 8–15MB 且 Android mmap 锁隐患），内存索引 + SIMD/正则扫描对 100–10,000 篇笔记延迟仅 2–40ms，中文与正则精准度 100%；`nucleo-matcher` 提供 Unicode/CJK 友好模糊打分 | 全平台轻量零障碍 |
| **文件监听与原子写盘** | `notify` + `notify-debouncer-full` + `tempfile` | `9.0.1` / `0.8.0` / `3.27.0` | 默认 | 是 | `-full` 保留事件类型与重命名配对（识别 Syncthing `.syncthing.*.tmp`→重命名及 `.sync-conflict-*`）；`tempfile` 支持同目录原子 `persist` | Android 上需配合前台恢复全量 `(path, mtime, size)` 增量扫描及 `PollWatcher` 降级 |
| **桌面回收站** | **NSH 内置 `move_to_trash`**（取代 unmaintained `trash` `5.4.2`） | NSH `0.11.1` | 封装在 `TrashAdapter` Trait 后 | NSH 原生 | `#9` 指出 `trash` `5.4.2` 已标记 unmaintained；而工作区 `.nsh/types/nsh/desktop.d.ts:672` 与 `rust.md:787` 实测确认 NSH 0.11.1 已原生提供桌面端 `move_to_trash(path)`，无需引入停止维护的第三方 crate | Linux/Windows 调用 NSH `move_to_trash`；Android 走确认删除 |
| **莫奈 HCT 调色板** | `material-colors` | `0.5.0` | `features = ["quantize"]` | 是 | `SchemeTonalSpot` / `DynamicScheme` / `ThemeBuilder` 生成完整 40+ M3 亮/暗角色（含 `surface_container_lowest..highest`），`QuantizerCelebi` 实现从图片提色 | 全平台纯 Rust；配合 NSH 原生 `accent_color()` 零 JNI 接入 Android 12+ 壁纸色 |
| **字体发现与按需下载解压** | `fontdb` + `zip` | `0.24.0` / `9.9.0` | `zip`: `default-features = false, features = ["deflate"]` | 是 | `fontdb` 枚举 Linux/Windows 系统字体；`subframe7536/maple-font` 发布 `.zip`（含 `.ttf`），经 NSH `fetch` 下载后用纯 Rust `zip` 解压，无需 `reqwest`/`rustls`/`tar` | Android 上 `fontdb::load_system_fonts()` 为空操作，改直接扫描 `cache_dir/fonts/` 与 `/system/fonts` |
| **序列化 / 时间 / URL / 路径** | `serde`、`serde_json`、`chrono`、`percent-encoding`、`walkdir`、`thiserror` | SemVer 主线（`1` / `1` / `0.4` / `2` / `2` / `2`） | `chrono`: `clock`（本地时区 `YYYY-MM-DDTHH:mm:ss`） | 是 | Rust 生态标准基础库 | 全平台纯 Rust |

> **关键跨平台裁剪决策**：
> 1. 所有媒体**转码编码依赖**（`ravif`、`webp-animation`、`gif`、`png`、`which`）严格放入 `[target.'cfg(not(target_os = "android"))'.dependencies]`。
> 2. `nsh-base` 与 `nsh-platform-android` 均设置 `default-features = false` 并排除 `highlight`，彻底阻断 `onig_sys` C 依赖泄漏。
> 由此确保 Android 构建 **100% 纯 Rust、零 C/C++ NDK 编译链依赖**，大幅缩小 APK 体积并规避 NDK 工具链碎片化风险。

---

## 3. NSH `0.11.1` 与 `nsh-m3` `0.4.2` 精确能力映射

> 本节引用的每一个 Rust 类型、构造器、事件与 Ref API 均严格对照 `nsh-core` / `nsh-base` / `nsh-platform-*` `0.11.1` 实际 Rust 签名、工作区 `.nsh/types/nsh/*.d.ts` 及 `docs.rs/nsh-m3` 核实。

### 3.0 跨边界坐标映射：UTF-8 字节 ↔ UTF-16 码元（`lava_core::text_coords::Utf16LineIndex`）

在 `nsh-base` 中，**`EditorPosition.column`**、**`EditorCompletionRequest.{offset, query_start}`**、**`EditorDefinitionRequest.offset`** 以及 **`TextViewRange`**（基于 `Document::plain_text()`）均以 **UTF-16 code units** 计数；而 Rust `&str` 与 `pulldown-cmark` 的偏移量是 **UTF-8 bytes**（中文汉字为 3 UTF-8 字节 ↔ 1 UTF-16 码元，Emoji 代理对为 4 UTF-8 字节 ↔ 2 UTF-16 码元）。若直接混用坐标，中英文混排笔记的补全、跳链、格式化选区与高亮定位必然错位甚至 panic。

因此 `lava-core` 提供共享核心模块 **`Utf16LineIndex`**：
- 维护每行起始 UTF-8 字节偏移 `line_starts_utf8: Vec<usize>` 与起始 UTF-16 偏移 `line_starts_utf16: Vec<usize>`（文档加载或变更时线性构建，100KB 笔记 `< 0.2ms`）。
- 暴露统一双向换算接口：
  - `utf16_offset_to_utf8_byte(&self, text: &str, utf16_offset: usize) -> usize`
  - `utf8_byte_to_utf16_offset(&self, text: &str, byte_offset: usize) -> usize`
  - `utf16_pos_to_utf8_byte(&self, text: &str, pos: EditorPosition) -> usize`
  - `utf8_byte_to_utf16_pos(&self, text: &str, byte_offset: usize) -> EditorPosition`
  - `utf8_range_to_editor_range(&self, text: &str, range: Range<usize>) -> EditorRange`
  - `utf8_range_to_text_view_range(plain_text: &str, range: Range<usize>) -> TextViewRange`
- **强制接线点**：LSP 自动补全（§3.2）、`Ctrl+Click` 跳链（§3.2）、`Editor` 增量语法高亮 `EditorDecoration`（§6.3）、保存格式化最小 `EditorEdit` diff 与选区格式化（§7.2/§7.3）、表格 `Tab`/`Enter` 与实时中英加空格（§7.4）、阅读态搜索高亮与 `TextViewApi::reveal_range`（§3.1/§5.3）均强制经由 `Utf16LineIndex` 换算。

### 3.1 阅读模式（`nsh_base::text_view()`）

- **为何传 `.document(nsh_base::text_view::Document)` 而非仅传 `.markdown(...)`**：
  经实测 `nsh-base` 源码与 `.nsh/types/nsh/base.d.ts:2388, 2661` 确认：
  1. NSH 内置 `MarkdownOptions.alerts` 仅支持 5 种 GFM Alert（`note | tip | important | warning | caution`），不支持自定义标题、`+`/`-` 折叠以及 `info`/`danger`/`question`/`cite`/`summary`/`quote`/`attention`。
  2. NSH 内置 `ListItem`（TSX `TextViewListItem`）仅有 `checked: Option<bool>`，无法区分 `- [/]`、`- [-]`、`- [>]`、`- [<]`、`- [!]`、`- [?]`、`- [*]`、`- [n]`、`- [i]` 等扩展状态。
  3. `![alt|宽度]`、`![alt|center]` 与嵌入音视频链接需要预处理为结构化节点。
  - **解决方案**：由 `lava-core::markdown` 解析原始 Markdown 产出 `LavaDocument`，再无损转换为 **`nsh_base::text_view::Document`**（Rust 类型为 `Document`、`Block`、`Inline`、`CustomNode`、`CodeBlock`、`Image`）交给 `text_view().document(...)`：
    - 标准 GFM 块与行内节点（标题含确定性 `anchor`、表格、脚注、删除线、`==highlight==` 映射为 `Inline::Highlight`）直接由 `TextView` 原生排版。
    - LaTeX 行内 `$...$` 与块级 `$$...$$` 映射为 `Inline::Math` / `Block::Math`，**不设 `.render_math(...)`**，直接触发 `nsh-base` `math` 特性的 **RaTeX + KaTeX 字体原生排版**（零 WebView）。
    - 扩展节点（`callout`、`mermaid`、`spoiler`、`task_ext`、`video`、`audio`、`frontmatter`）映射为 `Block::Custom(CustomNode)` / `Inline::Custom(CustomNode)`，由 `.render_custom(...)` 查表分派给 `CustomNodeRendererRegistry`。
- **核心 Rust Props / Events / API 映射**：
  - `.document(move || Some(doc_memo.get()))`
  - `.selectable(true)`（仅施加在阅读区内容容器，不对侧边栏与工具栏开启，遵循 Coding Guides）
  - `.links(TextViewLinks::Report)` + `.on_link_press(|e: &TextViewLinkPressEvent| ...)`：拦截库内 `/notes/...`、相对路径与 `#anchor` 页内跳转；外部 `http(s)://` / `mailto:` 才调用 `open_url(&e.url)`
  - `.render_code_block(|block: &nsh_base::text_view::CodeBlock| ...)`：渲染隔离主题 `CodeBlockView`（行号、语言标签、复制按钮、横向 `scroll().horizontal()`）
  - `.render_image(|ctx: &InContext<nsh_base::text_view::Image, TextViewImageContext>| ...)`（单参数 `InContext`）：解析 `alt` 中的 `|宽度` / `|center`，解析库根路径为 `file://`，挂载 AVIF 纯 Rust 解码兜底；`ctx.context.link.is_none()` 时点击打开灯箱（或响应 `.on_image_press`）
  - `.on_task_press(|e: &TextViewTaskPressEvent| ...)`：标准任务列表兜底；多样复选框自定义节点直接携带源字节偏移回写
  - `.search_matches(matches)` + `.current_search_match(current)` + **`TextViewApi::reveal_range(range)`**：支持阅读态页内查找高亮与滚动定位（`range: TextViewRange` 由 `Utf16LineIndex::utf8_range_to_text_view_range` 对 `Document::plain_text()` 换算生成）
  - 居中可读行宽：外层 `scroll().flex_1()` 包裹居中的 `view().w_full().max_w(move || px(cfg.reading_max_width))`，不重复渲染文件名标题（遵循正文 `# 标题`）。

### 3.2 源码编辑模式（`nsh_base::editor()`）

- **基础编辑配置**（`nsh_base::editor` & `base.d.ts:4395-4515`）：
  - 大文件优先使用 `.default_value(...)` + `component_ref::<Editor>()`（通过 `handle.api::<EditorApi>()` 访问同步方法：`value()`、`selections()`、`scroll_offset()`、`visible_range()`、`replace_all()`、`edit()` 等在 Rust 中均为**同步调用，无 `.await`**）；通过 **`.on_change(move |text: &SharedString| ...)`**（对应 `EditorEvent::Change(SharedString)`）更新 `dirty` 状态、重建 `Utf16LineIndex` 并触发去抖预览与增量高亮。
  - `.language("markdown")`、`.line_numbers(true)`、`.soft_wrap(move || cfg.soft_wrap)`、`.folding(true)`、`.auto_indent(true)`、`.auto_close(true)`、`.active_line(true)`。
  - `.font_family(move || font_store.editor_font_family())`（默认 `"Maple Mono NF CN"`）、`.font_size(move || px(cfg.editor_font_size))`、`.line_height(move || px(cfg.editor_line_height))`（NSH 要求字体/字号/行高作为 `Editor` Props 传递以正确度量文本）。
- **语法主题隔离**：
  - `.highlighting(false)` 关闭 NSH 内置高亮（结合 `nsh-base` 排除 `highlight` 特性，无 `onig_sys`；`language("markdown")` 仍保留折叠、括号匹配与自动缩进）。
  - `.styles(move || syntax_theme_to_editor_styles(active_syntax_theme()))` 与 `.decorations(move || visible_syntax_decorations.get())`（所有 `EditorRange` 经 `Utf16LineIndex` 转 UTF-16 列号）施加独立 `CodeTheme` 配色（详参 §6.3）。
- **LSP 风格自动补全**（`base.d.ts:4380-4384, 4469-4473, 4501-4504`）：
  - `.completion(true)`、`.completion_trigger_characters(vec!["\\".into(), "[".into(), "(".into(), "/".into(), "`".into()])`。
  - `.on_completion_request(move |req: &EditorCompletionRequest| ...)` 先用 `Utf16LineIndex` 将 `req.offset` 与 `req.query_start`（UTF-16）转换为 UTF-8 字节偏移，调用 `CompletionRegistry::provide(...)`，再将候选替换区间换算回 UTF-16 `EditorRange`，生成 `Vec<EditorCompletionItem>`（含 `label`, `kind`, `detail`, `documentation`, `insert_text`, `filter_text`, `sort_text`, `range`），通过 `api.present_completions(req.id, items, Some(false))` 展示原生补全弹窗。
- **`Ctrl+Click` / `Cmd+Click` 跳链**（`base.d.ts:4389-4392, 4507-4508`）：
  - `.on_definition_request(move |req: &EditorDefinitionRequest| ...)`:
    - 先经 `Utf16LineIndex::utf16_offset_to_utf8_byte` 定位光标所在 UTF-8 字节；
    - `EditorDefinitionTrigger::Hover`（按住 Mod 悬停）：在当前行提取光标下的 Markdown 链接目标字节区间并经 `utf8_range_to_editor_range` 转为 UTF-16 `EditorRange`，调用 `api.present_definition_link(req.id, link_range)` 原生显示下划线与手型指针。
    - `EditorDefinitionTrigger::Press` / `Key`（Mod+点击或 `F12`）：解析目标库内路径与 `#anchor`，调用 `WorkspaceStore::open_link(...)` 跳转。
- **粘贴拦截（URL 选中成链 + 剪贴板图片/文件）**（`base.d.ts:4476, 4514`）：
  - `.paste_behavior(PasteBehavior::Report)` + `.on_paste(move |e: &PasteEvent| ...)`：完全由应用接管粘贴，单步撤销完成 URL 包裹、媒体入库或可选中文加空格（详参 §7.4）。
- **IME 组合态监测 & 拖拽入库**（`types.d.ts:188, 1090, 1178`）：
  - `Editor` 继承 `ComponentHostProps`，直接监听 `.on_composition_change(move |e| is_composing.set(e.composing))`（保障保存自动格式化与实时中英加空格绝不打断拼音/五笔组合态）与 `.on_file_drop(move |e| media_store.ingest_dropped_uris(&e.uris))`。
- **页内查找与替换（含正则）**（`base.d.ts:1286-1307, 4329-4332, 4438, 4486`）：
  - `.search(move || find_bar_search.get())`（`EditorSearch { query, case_sensitive, whole_word, regex, in_selection }`）+ `.on_search_change(...)` + 同步 `EditorApi::{run(EditorCommand::FindNext | FindPrevious), replace, replace_all}`。

### 3.3 桌面分屏模式与双向同步滚动

- **布局容器**：`nsh_base::resizable_panel_group()`（`base.d.ts:5109-5153`）内置两个 `resizable_panel()`（左 `editor()`，右 `scroll().flex_1().child(text_view())`），拖动分隔条在 NSH 核心层原生 60fps 完成，拖动结束后通过 `.on_resize` 将 `split_ratio` 持久化至设备级配置。
- **预览去抖解析**：编辑区变更触发 `150ms` 去抖任务（IME 组合态期间暂停），将文档解析为 `LavaDocument` 放到 `background()` 线程池执行，完成后回引擎线程更新预览信号，避免阻塞按键响应。
- **同步滚动策略（防回环锁）**：
  - 维护轻量 `ScrollSyncLock { active_side: Option<SplitSide>, unlock_at_ms: u64 }`（`Stored<T>`，非响应式，避免触发重渲染）与块级锚点表 `Vec<(source_line: usize, doc_fraction: f32)>`。
  - 左侧 `Editor::on_scroll({ offset, content_size, size })` 触发时（若锁未指向右侧）：计算当前顶部行号在锚点表中的比例（无锚点时退化为 `offset.y / (content_size.height - size.height)`），锁定 `Left` `120ms` 并调用右侧 **`scroll_ref.scroll_to(Point::new(px(0.0), px(target_y)), false)`**（`ElementRef::scroll_to` 2 参数签名）。
  - 右侧 `Scroll::on_scroll` 触发时对称映射回左侧 `editor_api.set_scroll_offset(Point::new(px(0.0), px(target_y)))`。

### 3.4 冲突对比视图（`nsh_base::diff_view()`）

用于「外部变更与本地未保存编辑冲突」和「Syncthing `.sync-conflict-*` 解决」两大场景（`base.d.ts:4043-4178`）：

- 桌面/平板宽屏 `.layout(DiffLayout::Split)`，手机窄屏 `.layout(DiffLayout::Unified)`；`.inline(DiffInline::WordAlt)` 突出词级差异；`.language("markdown")` + `.highlighting(false)` 配合隔离语法 `DiffDecoration`。
- `.render_hunk_actions(|hunk: &DiffHunk| ...)` 在每个变更块右上角提供「保留本地（`revert_hunk`）」与「采用外部（`accept_hunk`）」按钮；`.on_change(&DiffChange)` 实时更新合并态。
- 顶部栏提供 `previous_hunk()` / `next_hunk()` 导航、统计徽章（`on_stats_change` 的 `+added / -deleted`）以及一键全量决策按钮（「保留本地版本」/「采用外部版本」/「保存当前合并结果」）。

### 3.5 内嵌媒体播放器与图片灯箱

| 媒体类型 | NSH `0.11.1` / `nsh-m3` Rust 原语 | 实现细节 |
| --- | --- | --- |
| **图片** | `image(src)` + `TextView::render_image(&InContext<Image, TextViewImageContext>)` | `src` 映射为 `file://<vault>/assets/<hash>.<ext>`；解析 `alt` 里的 `\|宽度`（限制 `<= 100%`）与 `\|center`；NSH `image()` 原生支持动图 WebP/GIF/APNG 自动播放（Linux/Windows 需启用平台 `webp` 特性）；`on_error` 触发 `zenavif` 纯 Rust 解码兜底写入 `cache_dir/avif-decode/<hash>.png` |
| **图片灯箱** | `dialog()` + 可缩放 `scroll()` (`.zoom_range(1.0, 5.0)`, `.zoomable(true)`, `.center_content(true)`) + `image()` | 挂载在 `when(lightbox_open, ...)` 的原生 `dialog()` 上；支持双指捏合（移动/触控板）、`Ctrl+滚轮`（`on_wheel`）、双击调用 **`scroll_ref.zoom_to(scale, center_pt, true)`**（`ElementRef::zoom_to` 3 参数签名）、键盘左右切换当前笔记全部图片、Escape 关闭；底部悬浮 M3 胶囊工具栏仅显示缩放比、上下张、重置缩放、打开原文件及真实磁盘/图像头元数据（如 `AVIF · 1600×920 · 48 KB`，**绝不虚构已删源文件的压缩率百分比**） |
| **视频** | `nsh_core::prelude::video(url)` + `ElementRef::seek(f64)` | 通过 `Block::Custom("video")` 渲染；构造时直接传入 **`video("file://...")`**（无 `.src(...)` setter），配置 `.controls(true)`、`.paused(true)`、16:9 约束容器与 `element_ref`（调用 `video_ref.seek(seconds)`）；若平台解码失败（`on_error`），降级展示错误提示卡片与桌面 `open_path` 外部播放按钮 |
| **音频** | `nsh_core::audio::audio_player(src, PlayerSettings)` + `nsh_m3::slider()` | 通过 `Block::Custom("audio")` 渲染原生 M3 音频卡片：用 `audio_player(src, PlayerSettings::default())` 创建播放器句柄，在 `spawn` 协程中通过 **`while let Some(ev) = player.next().await`** 消费 `AudioEvent`（Load/Progress/End/Error），驱动播放/暂停按钮、`slider()` 进度条（拖动调用 **`player.seek(Duration::from_secs_f64(sec))`**）与倍速切换（`0.75x / 1x / 1.25x / 1.5x / 2x`）；组件卸载时在 `cleanup` 调用 **`player.close()`**（及 `Drop`）释放底层音频资源 |

### 3.6 命令面板与快速切换（`nsh_base::command()` & `shortcut_input()`）

- 使用 `dialog()` + `nsh_base::command()`（`base.d.ts:3580-3653`）统一承载双模式：
  - **Quick Switcher（默认 `Ctrl+P`）**：设 `.filterable(false)`，由 `lava-core` 的 `nucleo-matcher` 对笔记标题、库根路径与二级标题做 CJK 友好模糊打分后实时回填 `.items(Vec<CommandItem>)`。
  - **Command Palette（默认 `F1` / `Ctrl+Shift+P`，或在 Quick Switcher 中输入 `>` 切换）**：列出 `CommandRegistry` 全部注册命令（分组显示、右侧用 `key_label(shortcut)` 渲染平台快捷键样式）。
- **默认快捷键分工与自定义**：`格式化当前文档` 默认绑定 **`Shift+Alt+F`**（`shift+alt+f`），**`Ctrl+Shift+F`（`mod+shift+f`）严格保留给全库全文搜索**；设置页直接使用 `nsh_base::shortcut_input()`（`base.d.ts:5465-5485`）录制用户自定义按键组合并写入设备级配置，运行时通过 `on_key_with_handle` 动态替换快捷键绑定。

### 3.7 响应式自适应外壳（严格遵循 M3 官方 4 级宽度断点，对齐 `docs/ui-design.md`）

使用 NSH 响应式 **`nsh_core::prelude::window()`**（读取 `window().width.0`）与 `is_desktop()` / `os()` 计算官方 Material 3 四级窗口宽度断点（状态保存在外层 Store，避免窗口跨越断点时丢失已打开笔记和草稿）：

| M3 断点 | 逻辑宽度 | 目标形态 | NSH / `nsh-m3` 布局映射 |
| --- | --- | --- | --- |
| **Compact** | `< 600dp` | Android 手机 | `nav_stack()` + `nav_page()`（配 `on_dismiss` 同步返回栈）+ `nsh_m3::app_bar()` + 左侧抽屉 `sheet().side(Placement::Left)`（承载文件树/搜索/反向链接）+ 全屏阅读（配 `nsh_m3::extended_fab()` 切换编辑）或全屏 `editor()` + 底部 `48dp` Markdown 快捷工具栏（**通过外层 `.pb_keyboard()` / `env(keyboard-inset-height)` 贴附软键盘上方**；不使用仅支持 iOS 的 `InputAccessoryView`）+ `on_back_press(...)` 处理 |
| **Medium** | `600–839dp` | 竖屏平板 / 折叠屏 / 窄桌面窗 | `nsh_m3::navigation_rail()`（`80dp`）+ 抽屉式可折叠侧栏 `sheet()` + 单栏宽屏阅读/编辑区 + 反向链接以右侧 `sheet().side(Placement::Right)` 弹出 |
| **Expanded** | `840–1199dp` | 横屏平板（如 `1194×834`）/ 标准桌面窗 | `nsh_m3::navigation_rail()`（平板 `80dp` / 桌面 `56pt`）+ 可折叠持久侧栏（`256dp`）+ 多标签阅读/编辑或双栏分屏（进入分屏时自动折叠侧栏保障编辑可读宽）+ 反向链接以右侧 `sheet()` 弹出 |
| **Large** | `≥ 1200dp` | 宽屏桌面（Linux GTK4 / Windows Win32，如 `1440×900`） | `app_window().attributes(WindowAttributes { title_bar: Some(TitleBarOptions { style: TitleBarStyle::Hidden, .. }), .. })` + `title_bar()`（`44pt`）+ 紧凑 `navigation_rail()`（`56pt`）+ `resizable_panel_group()`（左侧 `fixed(true)` 持久侧栏 `200–380pt` + 中央多标签 `tabs()`/`tab()` 阅读/编辑/50:50 分屏工作区 + 可同时展开的右侧反向链接面板 `268pt`） |

---

## 4. 笔记库存储、配置分层与 Syncthing 安全机制

### 4.1 共享配置（`.lava.json`）与设备配置（`data_dir` / `cache_dir`）严格分层

#### A. 库级共享配置：`<vault>/.lava.json`（随 Syncthing 同步）

**写入约束**：仅在用户主动修改库级偏好时原子写入；字段按字母序稳定格式化（pretty JSON，2 空格缩进），带 `schemaVersion` 以支持未来向前兼容升级；未知字段用 `#[serde(flatten)] extra: BTreeMap<String, Value>` 透传保留，避免低版本覆盖高版本配置。

```json
{
  "schemaVersion": 1,
  "theme": {
    "appearance": "system",
    "monetSeed": "#C4532D",
    "syntaxLight": "catppuccin-latte",
    "syntaxDark": "catppuccin-frappe"
  },
  "typography": {
    "editorFontFamily": "Maple Mono NF CN",
    "readingFontSize": 16,
    "editorFontSize": 14,
    "lineHeight": 1.75,
    "readingMaxWidth": 700
  },
  "editor": {
    "softWrap": true,
    "lineNumbers": true,
    "autoSaveDelayMs": 1200,
    "enhancements": {
      "latexCompletion": true,
      "calloutCompletion": true,
      "pathCompletion": true,
      "codeLangCompletion": true,
      "urlPasteLink": true,
      "cjkAutoSpaceOnEdit": false,
      "tableNavigation": true
    }
  },
  "formatting": {
    "formatOnSave": true,
    "dprint": {
      "lineWidth": 80,
      "textWrap": "maintain",
      "emphasisKind": "asterisks",
      "strongKind": "asterisks"
    },
    "cjkSpacing": true,
    "cjkPunctuation": false
  },
  "media": {
    "staticImageFormat": "avif",
    "imageQuality": 75,
    "maxLongEdge": 2560,
    "animatedImageFormat": "webp",
    "videoPreset": "h264-aac-crf23",
    "audioFormat": "m4a",
    "autoTranscodeTmpOnDesktop": true
  },
  "frontmatter": {
    "autoCreateOnNewNote": true,
    "autoUpdateLastUpdateExistingOnly": true,
    "addFrontmatterToPlainNotesOnSave": false
  },
  "vault": {
    "ignorePatterns": [".stfolder", ".stversions", ".obsidian", ".git", ".lava.json", ".lava-tmp-*"],
    "sortOrder": "name_asc",
    "useTrashOnDesktop": true,
    "confirmBeforeDelete": true
  }
}
```

#### B. 设备级本机配置与缓存（绝不进入笔记库目录）

通过 NSH 原生 `nsh_core::data_dir()` 与 `nsh_core::cache_dir()`（`rust.md:775-780`；Android 上默认 `filesDir/nsh/<app_id>` 与 `cacheDir/nsh/<app_id>`）定位，在引擎线程读取后将拥有权 `PathBuf` 传入后台任务：

- **持久本机配置 `<data_dir>/device.json`**：
  ```json
  {
    "schemaVersion": 1,
    "lastVaultPath": "/home/user/Notes",
    "recentVaults": ["/home/user/Notes"],
    "window": { "width": 1440, "height": 900, "maximized": false, "sidebarWidth": 256, "splitRatio": 0.5 },
    "sessionByVault": {
      "<vault_id_hash>": {
        "openTabs": ["/notes/index.md"],
        "activeTab": "/notes/index.md",
        "navHistory": ["/notes/index.md"],
        "backlinksPanelOpen": true
      }
    },
    "ffmpegPath": null,
    "customEditorFontPath": null,
    "androidFollowWallpaperColor": true,
    "shortcuts": {
      "quickSwitcher": "mod+p",
      "commandPalette": "f1",
      "globalSearch": "mod+shift+f",
      "toggleMode": "mod+e",
      "toggleSplit": "mod+\\",
      "formatDocument": "shift+alt+f"
    }
  }
  ```
- **可重建缓存目录 `<cache_dir>/`**：
  - `index/<vault_hash>.bin`：笔记元数据、标题锚点与反向链接快照缓存（按 `(path, mtime, size)` 校验增量失效）。
  - `mermaid/<blake3(src+theme+font)>.svg`：纯 Rust Mermaid 渲染结果缓存。
  - `avif-decode/<blake3_16>.png`：纯 Rust `zenavif` 解码兜底位图缓存。
  - `fonts/MapleMono-NF-CN/*.ttf`：应用内按需下载的 Maple Mono NF CN 字体文件。

### 4.2 原子写盘与自写去重（Syncthing 安全保障）

所有写盘（笔记 `.md`、`.lava.json`、媒体文件、设备配置）统一通过 `lava_core::vault::atomic_write(target, bytes)` 执行：

1. 在目标文件**同一父目录**创建隐藏临时文件：`tempfile::Builder::new().prefix(".lava-tmp-").tempfile_in(parent_dir)`（保证与目标同文件系统，Linux/Android `rename(2)` 与 Windows `MoveFileExW` 为真正原子替换，且 `.lava-tmp-*` 不会被识别为笔记文件）。
2. 写入完整字节并调用 `file.as_file().sync_all()` 刷盘。
3. 将 `(canonical_path, blake3_hash, timestamp)` 注册到内存 `SelfWriteTracker`（TTL 3s），避免自身保存触发「外部修改」误判。
4. 调用 `temp.persist(target)` 原子替换；**Windows 专项加固**：捕获 `PermissionDenied` / `ERROR_SHARING_VIOLATION`（Defender 或 Syncthing 短暂读锁）执行最多 3 次指数退避重试（`25ms → 75ms → 150ms`）。

### 4.3 文件监听、外部变更冲突与 `.sync-conflict-*` 处理流

```mermaid
sequenceDiagram
    participant FS as Disk / Syncthing
    participant Watch as notify-debouncer-full (300ms)
    participant Store as VaultStore & WorkspaceStore
    participant UI as Editor / Reading / DiffView

    FS->>Watch: Modify / Rename (.syncthing.*.tmp -> note.md)
    Watch->>Store: Debounced VaultFsEvent (ignoring .st*/.lava-tmp-*)
    alt Matches .sync-conflict-* regex
        Store->>UI: Register in ConflictStore + Show Conflict Banner
    else Target is open note
        Store->>Store: Compute disk BLAKE3 & check SelfWriteTracker
        alt Matches SelfWriteTracker
            Store-->>Store: Ignore (own atomic write)
        else Tab is CLEAN (no unsaved local edits)
            Store->>UI: Silent reload + preserve scroll/caret + re-index
        else Tab is DIRTY (unsaved local edits)
            Store->>UI: Mark tab conflicted + Open DiffView (Disk vs Local)
            UI->>Store: User chooses Keep Local / Accept Disk / Save Merged
            Store->>FS: atomic_write(note.md, resolved)
        end
    end
```

- **Syncthing 冲突文件识别**：严格遵循 Syncthing 官方命名 `<stem>.sync-conflict-<YYYYMMDD>-<HHMMSS>-<7-char-device-id>.<ext>`（例如 `Syncthing 同步策略.sync-conflict-20261229-213510-7K9P2QX.md`，末段为 7 位大写字母数字设备 ID，绝非自定义标签如 `-ANDROID.md`），使用正则 `^(.+)\.sync-conflict-(\d{8})-(\d{6})-([A-Z0-9]{7})(\.[^.]+)?$` 识别全库冲突副本并与原始基文件配对，在顶栏/文件树醒目标注红点数量。打开冲突项即在 `DiffView` 中对比「原文件 vs 冲突副本（标注 7 位设备 ID 与时间戳）」，解决后原子写回主文件并将 `.sync-conflict-*` 移入回收站（Android 确认删除）。
- **状态真实性约束（零虚构同步态）**：Lava 为纯本地文件应用，**不接入 Syncthing REST API**，因此界面与状态栏**绝不展示虚构的实时同步状态**（如“已同步”/“Syncthing 刚刚同步”），仅展示本地 100% 真实可观测的事实：当前文档本地保存状态（`已保存` / `未保存`）、本地扫描到的 `.sync-conflict-*` 冲突文件数、本地 `/assets-tmp/` 待压缩文件数与笔记总数。
- **Android 监听健壮性**：Android 上 `notify` `INotifyWatcher` 虽可监听 `/storage/emulated/0/...`，但受 OEM `inotify` 数量限制（`ENOSPC`）及后台冻结影响。因此：
  1. 初始化 `INotifyWatcher` 失败时自动降级为 `notify::PollWatcher`（前台 5 秒轮询，后台暂停）；
  2. 每次 App 恢复前台（lifecycle active）时在 `background()` 执行一次毫秒级 `(rel_path, mtime, size)` 全库增量对账，无缝补齐休眠期间 Syncthing 的全部变更。

### 4.4 Android `MANAGE_EXTERNAL_STORAGE` 权限引导与降级

- **`nsh.json` 清单配置**（对旧版存储权限显式限定 `maxSdkVersion: 29`）：
  ```json
  {
    "android": {
      "minSdk": 26,
      "permissions": [
        "MANAGE_EXTERNAL_STORAGE",
        { "name": "READ_EXTERNAL_STORAGE", "maxSdkVersion": 29 },
        { "name": "WRITE_EXTERNAL_STORAGE", "maxSdkVersion": 29 }
      ]
    }
  }
  ```
- **运行时引导状态机**：
  - **Android 11+ (API 30+)**：`MANAGE_EXTERNAL_STORAGE` 属于特殊应用权限（不可用普通运行时弹窗请求）。`src/platform/android.rs` 通过薄 JNI 桥（`ndk-context` + `jni`）调用 `Environment.isExternalStorageManager()` 检查授权；未授权时展示全屏引导卡片，用户点击「前往系统授权」时拉起 `Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION`（携带 `package:<app_id>` URI，异常时降级至 `ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION` 或 NSH 自由函数 `open_app_settings()`）；App 回到前台后自动复检。
  - **Android 8–10 (API 26–29)**：通过 `nsh_platform_android::permissions::request(&["android.permission.READ_EXTERNAL_STORAGE", "android.permission.WRITE_EXTERNAL_STORAGE"])` 申请标准存储权限。
  - **未授权降级路径**：允许用户一键「使用应用私有本地库」（`<data_dir>/vaults/local`），可立即正常写作与阅读，后续随时在设备设置中开启所有文件访问并切换至外部 Syncthing 目录（如 `/storage/emulated/0/Notes`）。
- **NSH Capabilities 策略**：Lava 为本地全信任独立 Rust 应用，需要读写用户任选的笔记库路径，因此在 `nsh.json` 中**不硬编码受限 `capabilities.fs.read` 白名单**，而是在 `lava-core::links::VaultPath` 层实施严格的**库根路径越界防护（Path Confinement）**，确保笔记中任何恶意 `../../etc/passwd` 链接均无法逃逸当前笔记库目录。

---

## 5. 库根路径链接引擎与精准重构

### 5.1 规范化路径规则与读取兼容

| 链接类型 | 统一写入规范 | 读取解析兼容 | 明确不做（v1.2 §9） |
| --- | --- | --- | --- |
| 跨笔记链接 | `[标题](/notes/dir/note.md)` | 兼容 `./note.md`、`../dir/note.md`、`dir/note.md`（按当前笔记父目录归约至库根 `/...`） | 不做 Obsidian 最短文件名模糊解析 |
| 页内/跨笔记锚点 | `[小节](#标题)` / `[小节](/notes/dir/note.md#标题)` | 空格按 `%20` 编解码；解析时 percent-decode 查盘，写入时仅对空格/特殊字符编码 | 不内置旧库一键迁移工具 |
| 正式媒体 | `![alt](/assets/<16hex>.avif)` | 支持 `![alt\|宽度](...)`、`![alt\|center](...)` 及相对媒体路径兼容 | — |
| 移动端临时媒体 | `![alt](/assets-tmp/<16hex>.<ext>)` | 同上；桌面端自动毕业重写至 `/assets/` | — |

- **`VaultPath` 不变量**：内部始终以 `/` 开头、使用 POSIX 正斜杠 `/`（Windows 磁盘读写前再转换为 `PathBuf`）、消除 `.` 与 `..`、拒绝任何向上逃逸出库根的路径；大小写敏感性在 Linux 按原样、Windows/Android 共享文件系统上同时维护 lowercase 索引防止重名冲突。
- **确定性标题锚点 Slug 算法**：
  - 移除标题行内 Markdown 语法标记后取纯文本 → ASCII 转小写、保留全部 CJK / Unicode 字母数字 → 空白与标点折叠为单个 `-` → 去首尾 `-` → 同文档重名标题依次追加 `-1`、`-2`。
  - 阅读态 `nsh_base::text_view::Block::Heading` 的 `anchor`、目录跳转、跨笔记 `#anchor` 与路径补全共用同一 `slugify_headings(md)` 函数，保证 100% 一致。

### 5.2 字节级精确 AST 链接重写算法

应用于 **笔记重命名/移动**、**目录重命名/移动** 及 **桌面端 `assets-tmp/` 毕业迁移** 三大重构场景：

1. **AST 定位**：用 `pulldown-cmark` `0.13.6`（开启 `ENABLE_TABLES | ENABLE_FOOTNOTES | ENABLE_STRIKETHROUGH | ENABLE_TASKLISTS | ENABLE_MATH | ENABLE_YAML_STYLE_METADATA_BLOCKS`）执行 `Parser::new_ext(src, opts).into_offset_iter()`。代码块、行内代码、数学公式与 YAML Frontmatter 中的文本天然被跳过，绝不误改示例文本！
2. **精确 URL 字节子区间提取**：
   - 对于 `Event::Start(Tag::Link { link_type, dest_url, .. } | Tag::Image { .. })` 的原始字节切片 `src[range]`：
     - **Inline 链接** `[label](dest "title")` / `![alt|400](<dest with space>)`：使用平衡括号扫描器找到与标签闭合 `]` 紧邻的 `(` 之后的精确 `dest` 字节跨度（兼容 `<...>` 包裹与括号嵌套），**完全不动 `label`、`alt|修饰`、`title` 与周围空白**。
     - **Reference 链接定义** `[ref-id]: dest "title"`：补充独立的行级引用定义扫描器（排除前述代码/公式/Frontmatter 字节区间），精确提取定义行中的 `dest` 字节跨度。
3. **目标匹配与锚点保留**：
   - 将提取出的 `raw_dest` 拆分为 `(path_part, optional_fragment)`（如 `"/notes/a.md"` + `Some("#设计")`）。
   - `percent_decode(path_part)` 后，相对路径基于当前笔记目录规范化为 `VaultPath`。
   - 若命中重写映射表 `RewriteMap`（支持单文件精确映射与目录前缀映射），生成规范库根新路径 `percent_encode_spaces(new_vault_path) + optional_fragment`。
   - **移动笔记自身出链保护**：当某笔记从 `/a/note.md` 移至 `/b/note.md` 时，顺带扫描该笔记内部的相对路径 `./`/`../` 出链，按旧父目录解析后改写为规范库根 `/...`，避免移动导致自身出链失效。
4. **逆序应用与原子提交**：
   - 按 `byte_range.start` **从大到小逆序**替换字符串字节切片，保证前序偏移永不漂移。
   - 若某文件在 `WorkspaceStore` 中正处于打开编辑态：干净态直接原子写盘并重载；脏编辑态先通过 `EditorApi::edit(edits)` 应用内存重构（保留撤销栈），并在需要时落盘。
   - 其余未打开文件并发批量执行 `atomic_write`，任一文件失败记录详细回滚/重试报告（特别地，`assets-tmp/` 删除仅在全库引用文件全部成功落盘后执行）。

### 5.3 反向链接（Backlinks）索引

`VaultIndex` 为每篇笔记维护：
- `forward_links: HashMap<VaultPath, Vec<ExtractedLink>>`（保存时仅重解析单篇，`< 1ms`）
- `backlinks: HashMap<VaultPath, Vec<BacklinkHit>>`（包含 `source_path`, `source_title`, `line`, `byte_range`, `snippet`, `target_anchor`）

阅读/编辑任意笔记时，侧边栏 Backlinks 面板直接 O(1) 读取 `backlinks.get(&current_path)`，点击条目直接跳转到来源笔记的精确位置（编辑态调用 `editor_api.go_to_line(line)`；阅读态经 `Utf16LineIndex::utf8_range_to_text_view_range` 将 `Document::plain_text()` 的匹配 UTF-8 跨度转为 UTF-16 `TextViewRange` 后调用 `text_view_api.reveal_range(range)`）。

---

## 6. 富格式 Markdown 渲染与可扩展架构

### 6.1 渲染总流水线（`lava-core::markdown` → `nsh_base::text_view::Document`）

```mermaid
flowchart LR
    Raw["Raw Markdown UTF-8"] --> FM["1. Frontmatter Stripper\n(yaml-rust2 read -> Custom 'frontmatter')"]
    FM --> Parse["2. pulldown-cmark 0.13.6\n(GFM + Math + Footnotes + Byte Offsets)"]
    Parse --> Ext["3. MarkdownExtensionPlugin Pass\n(Callouts / Diverse Checkboxes / ==highlight== / ||spoiler|| / Mermaid / Media)"]
    Ext --> IR["4. LavaDocument IR\n(Pure Rust, testable in lava-core)"]
    IR --> Adapter["5. To nsh_base::text_view::Document\n(Native Math/Tables/Headings + CustomNode)"]
    Adapter --> TV["6. TextView + CustomNodeRendererRegistry\n(render_custom / render_code_block / render_image)"]
```

### 6.2 扩展语法详细实现规范

| 特性 | 解析策略（`lava-core`） | 渲染与交互（`src/ui/doc_render/`） |
| --- | --- | --- |
| **GFM + `==highlight==`** | `pulldown-cmark` 原生解析标题/列表/表格/删除线/脚注；文本节点内用状态机识别 `==([^=\n]+)==`（跳过代码与数学） | 直接映射为 `Inline::Highlight`，样式绑定 M3 `tertiaryContainer` / `onTertiaryContainer`（`radius-xs`） |
| **Obsidian Callouts `> [!type][+-] Title`** | 拦截 `BlockQuote` 首段首行匹配 `^\[!([a-zA-Z0-9_-]+)\]([+-])?(?:[ \t]+(.+))?$`；支持 12+ 必选类型（`note`/`info`/`tip`/`important`/`warning`/`danger`/`caution`/`question`/`cite`/`summary`/`quote`/`attention`）及别名，递归保留内部完整块级 `children` | 映射为 `Block::Custom("callout")`，渲染经 M3 HCT 色彩协调（`material_colors::blend::harmonize` + 色相最小分离保护，确保即使 Android 壁纸莫奈种子为绿色 `#3D6A4E` 时 `[!tip]` 等语义色依然清晰可辨）派生的 M3 语义色卡片（对齐 `ui-design.md`）；`+`/`-` 可点击折叠展开（折叠态仅显示标题行，状态按 `(note_path, byte_offset)` 存入 `ReadingViewState`），内部正文由嵌套 `text_view().document(children)` 完整支持公式、表格、代码块与嵌套 Callout |
| **LaTeX 公式 `$...$` / `$$...$$`** | `pulldown-cmark` `ENABLE_MATH` 产出 `InlineMath` / `DisplayMath` | 直接映射为 `Inline::Math` / `Block::Math`，由 `nsh-base` `math` 特性（RaTeX + KaTeX 字体）零 WebView 原生排版；语法错误公式降级以等宽原文加柔和错误边框显示 |
| **Mermaid 纯 Rust SVG** | 识别语言为 `mermaid` 的围栏代码块，转为 `Block::Custom("mermaid")` | 由 `DiagramRenderer`（默认 `mermaid-rs-renderer` `0.3.1`, `default-features = false`）在 `background()` 异步渲染为纯 SVG（无 `<foreignObject>`）；注入当前 M3 Light/Dark 配色与 CJK 字体族；按 `(blake3(code), appearance, palette_hash)` 落盘缓存于 `<cache_dir>/mermaid/`；通过 NSH `svg()` / `image("data:image/svg+xml,...")` 显示，支持点击进入灯箱缩放，解析失败时展示错误原因与「查看源码」切换 |
| **多样复选框** | 拦截列表项首行匹配 `^\[([^\]]?)\] `（支持标准 `[ ]`/`[x]`/`[X]` 及扩展 `[/]`/`[-]`/`[>]`/`[<]`/`[!]`/`[?]`/`[*]`/`[n]`/`[i]`），将 `state_char` 与精确 `bracket_byte_offset` 存入 `Block::Custom("task_ext")` | 渲染对应 Material Symbols 矢量状态图标与语义色（`[-]` 附带删除线）；**阅读态单击直接切换状态**（`[ ]` ↔ `[x]`，扩展态单击切 `[x]`，右键/长按弹出 `popover()` 快速切换任意扩展符号）并执行单字节精准回写（分屏态经 `Utf16LineIndex` 换算后走 `EditorApi::edit` 保撤销栈，纯阅读态走 `atomic_write`） |
| **黑幕 `||内容||`** | 行内插件扫描 `\|\|(.+?)\|\|`（自动排除代码/数学/链接，**显式不兼容旧 `<span class="hidden">`**），保留内部行内格式并附 `byte_offset` | 映射为 `Inline::Custom("spoiler")`；遮蔽态实心 `inverseSurface` 胶囊，揭开态 `surfaceContainerHigh` + `outline` 描边；桌面端 hover 临时窥视、点击锁定显隐，移动端点击切换显隐 |
| **Nerd Font 图标** | 原始 Unicode PUA 码点透传 | 编辑器、代码块默认字体为 **Maple Mono NF CN**；阅读态在 `ThemeStore` 构建主题时通过 `Theme::set_font("font-sans", "<系统 CJK 无衬线>, Maple Mono NF CN")`（并经 `set_tokens(theme.into_tokens())` 生效）将已探测/下载注册的 `Maple Mono NF CN` 纳入正文回退栈，确保阅读正文中的 Nerd Font PUA 图标同样原生绘制 |

### 6.3 严格隔离的代码语法高亮主题引擎

- **隔离铁律**：代码块背景（`base`）、顶栏/行号槽（`mantle`）、分隔线（`crust`）、行号（`overlay0`）与全部语法 token 颜色**完全来自独立 `CodeTheme` 数据结构**，绝不从 Monet HCT 派生；外框仅使用 `1px` `outlineVariant` 与页面自然衔接。
- **双模式独立配置**：`.lava.json` 中 `theme.syntaxLight`（默认 `catppuccin-latte`）与 `theme.syntaxDark`（默认 `catppuccin-frappe`）各自独立选择，随亮/暗外观自动切换。
- **17 套预置主题来源**（覆盖需求 §8 全部 7 大主题家族：`4+2+2+3+1+2+3 = 17`）：
  - 直接取自 `two-face` `0.5.2` 内置（7 套）：`Catppuccin`（Latte / Frappé / Macchiato / Mocha，4 套）、`Nord`（1 套）、`Gruvbox`（Light / Dark，2 套）。
  - 编译期嵌入精简 `.tmTheme`（或 `syntect::dumps` 二进制快照）于 `assets/themes/`（10 套）：`GitHub`（Light / Dark，2 套）、`One`（Light / Dark，2 套）、`Tokyo Night`（Day / Night / Storm，3 套）、`Rosé Pine`（Dawn / Moon / Main，3 套）。
- **底层结构化配色扩展能力（满足需求 §8）**：
  ```rust
  #[derive(Clone, Debug, Serialize, Deserialize)]
  pub struct CodeTheme {
      pub id: String,
      pub display_name: String,
      pub is_dark: bool,
      pub chrome: CodeChromePalette,      // base, mantle, crust, active_line, selection, line_number, cursor
      pub tokens: CodeTokenPalette,       // text, comment, keyword, function, string, type_name, number, operator, tag, math
      pub tm_theme_source: ThemeSource,   // BuiltinTwoFace(&str) | EmbeddedTmTheme(&[u8]) | CustomStructured(CodeTokenPalette)
  }

  pub trait SyntaxThemeProvider: Send + Sync {
      fn list_themes(&self) -> Vec<&CodeTheme>;
      fn resolve(&self, id: &str) -> Option<&CodeTheme>;
      fn register_custom(&mut self, theme: CodeTheme); // 预留未来加载用户自定义结构化 JSON / .tmTheme 配色
  }
  ```
- **统一渲染到三大场景**：
  1. **Reading 代码块（`TextView::render_code_block`）**：后台/缓存用 `syntect::easy::HighlightLines` 生成每行彩色片段，渲染顶部语言标签 + 一键复制按钮（调用 NSH 自由函数 `set_clipboard_text(...)` + 勾选反馈）、左侧 `tabular-nums` 行号槽、右侧 `scroll().horizontal()` 不折行代码区。
  2. **Source Editor（`Editor`）**：设 `.highlighting(false)`，将 `CodeTheme.chrome` 映射到 `EditorStyles`（背景、行号槽、当前行、选区、光标），并在后台增量高亮当前文档（优先高亮 `editor_api.visible_range()` 上下 ±80 行缓冲，超长文档避免全量重算卡顿），将高亮字节区间经 `Utf16LineIndex` 换算为 UTF-16 `EditorRange` 后构造 `Vec<EditorDecoration>` 注入编辑器。
  3. **DiffView**：同样支持复用 `CodeTheme` 输出 `DiffDecoration`。

---

## 7. 规范化格式化与写作增强流水线

### 7.1 `dprint-plugin-markdown` 语法保护与多阶段格式化流水线

```mermaid
flowchart LR
    In["Source Markdown"] --> P1["Stage 1: SyntaxProtector::mask()\nLaTeX / Callout Header / Custom Checkbox / ||spoiler||"]
    P1 --> P2["Stage 2: dprint-plugin-markdown 0.22.1\nformat_text / format_text_range + EmbeddedCodeFormatter Hook"]
    P2 --> P3["Stage 3: SyntaxProtector::unmask()\nStrict 1:1 Sentinel Integrity Verify (abort on mismatch)"]
    P3 --> P4["Stage 4a (Optional): CJK Spacing\npulldown-cmark Event::Text -> pangu 0.3.0"]
    P4 --> P5["Stage 4b (Optional): CJK Punctuation\nEvent::Text -> CJK-context Punct Table"]
    P5 --> Out["Formatted Markdown -> Minimal EditorEdit Diff"]
```

- **四大扩展语法保护机制（防 `dprint` 破坏）**：
  1. **LaTeX 保护（`$$...$$` / `$...$`）**：先于 `dprint` 扫描并替换为纯字母数字不可断行哨兵（块级占位符 `<!--LAVA_MATH_BLK_0-->`、行内占位符 `LAVAMATHINL0Z`），防止 `dprint` 转义下划线 `_`、重排多行公式或打断 `\\`。
  2. **Callout 头部保护（`> [!type][+-] Title`）**：将首行 `[!type]+ Title` 替换为带换行锚定的哨兵，防止 `textWrap: always` 将下一行正文合并进 Callout 标题行。
  3. **多样复选框保护（`- [/]`、`- [-]` 等）**：映射为标准 `- [x] LAVACHK_<hex>_ `，让 `dprint` 正常统一列表缩进与项目符号，同时不会转义方括号，unmask 时精准还原原状态符号。
  4. **黑幕保护（`||...||`）**：替换为无空格行内哨兵 `LAVASPOILER<id>Z`，防止 `dprint` 转义 `|` 或在黑幕中间强制折行。
  - **零损坏断言**：`unmask()` 校验每个已注册哨兵恰好出现 1 次；若出现任意异常，直接返回 `FormatError::ProtectionInvariantFailed`，**绝不修改用户笔记**。
- **代码块嵌入式格式化钩子**：`dprint_plugin_markdown::format_text` 的第 3 个回调 `|tag, code, width|` 委托给 `EmbeddedCodeFormatter` 注册表（一期默认返回 `Ok(None)` 原样保留，预留后续接入 JSON/TOML/Rust 格式化器）。
- **中文排版安全范围**：Stage 4 绝不对原始文本盲跑正则，而是用 `pulldown-cmark` 遍历 `Event::Text` 字节跨度（天然跳过 YAML Frontmatter、代码块、行内代码、数学公式、URL 与链接目标，并额外跳过 Callout 头部和 `||` 分隔符）：
  - **中英数加空格**：调用 `pangu::spacing(span)`（`pangu` `0.3.0`）处理纯文本跨度，并处理跨相邻内联节点边界（如 `中文**Bold**文本` → `中文 **Bold** 文本` 的可选边界检查）。
  - **全角/半角中文标点规整**：在包含中文字符的文本跨度内，仅将紧邻中文字符的半角标点 `, ? ! ; : ( )` 转为全角 `，？！；：（）`，严格避开数字小数点 `3.14`、时间 `10:30`、版本号 `v1.2`、省略号 `...` 与纯英文短语。

### 7.2 保存时自动格式化（IME 安全、光标与撤销栈保全）

- **触发时机**：仅在用户显式保存（`Ctrl+S` / 保存按钮）或切出源码编辑（切回阅读态/切标签页）时触发；**绝不在打字防抖自动保存或中文 IME 组合态下执行**。
- **IME 保护**：检查 `EditorStore::is_composing`（来自 `Editor::on_composition_change`）；若为 `true`，挂起本次格式化请求，待 `composing` 变为 `false` 后再决定是否触发。
- **光标稳定与单步撤销**：
  1. 在 `background()` 运行 `FormatterPipeline::format(&text, &cfg)`；若返回 `None`（无变更）直接跳过。
  2. 计算旧文本与新文本的最小变更 UTF-8 字节区间（利用首尾公共前缀/后缀裁剪或行级 diff，避免无关行重排导致光标跳到文末），再通过 `Utf16LineIndex::utf8_range_to_editor_range` 换算为 UTF-16 `Vec<EditorEdit>`。
  3. 同步读取当前视口偏移 `let scroll_offset = editor_api.scroll_offset();`（Rust `EditorApi` 为同步接口），通过 **`editor_api.edit(edits)`** 一次性提交（`base.d.ts:4319` 明确承诺：`edit()` 作为**单个撤销步**入栈且 selections 自动跟随文本偏移更新！）。
  4. 按需调用 `editor_api.set_scroll_offset(scroll_offset)` 保持视口零抖动；用户一次 `Ctrl+Z` 即可完整撤回格式化。

### 7.3 命令面板 7 大格式化与维护指令

均支持在有选区时先将 `editor_api.selections()`（UTF-16 `EditorPosition`）经 `Utf16LineIndex` 换算为 UTF-8 字节跨度，优先通过 `dprint::format_text_range` / 选区字节区间作用于选区，再把结果经 `Utf16LineIndex` 换算回 UTF-16 `EditorEdit` 提交；无选区时作用于全文：

| 命令 ID | 命令面板标题 | 作用管线 |
| --- | --- | --- |
| `format.document` | `格式化当前文档`（默认快捷键 `Shift+Alt+F`，`Ctrl+Shift+F` 保留给全库全文搜索） | 完整管线（保护 → `dprint` → 还原 → 已启用的中文排版规则） |
| `format.dprint_only` | `仅规范化 Markdown 结构 (dprint)` | 保护 → `dprint-plugin-markdown` → 还原 |
| `format.cjk_spacing` | `中英文与数字自动加空格` | AST 文本跨度 `pangu` 间距优化 |
| `format.table` | `格式化 Markdown 表格` | 定位光标所在完整 GFM 表格行区间 → `dprint::format_text_range` 对齐列宽 |
| `format.cjk_punctuation` | `修正中文全角/半角标点` | AST 文本跨度中文标点规整 |
| `frontmatter.touch_last_update` | `更新 Frontmatter 修改时间 (last-update)` | 外科补丁更新/写入 `last-update` |
| `media.scan_assets_tmp` | `立即扫描并压缩临时媒体 (assets-tmp)` | （仅桌面端）立即触发 `MediaQueueStore` 扫描并执行延迟压缩闭环 |

### 7.4 写作增强交互实现

- **选中粘贴 URL 自动成链**：`Editor` 启用 `paste_behavior(PasteBehavior::Report)`；`on_paste(e)` 中：
  1. 若 `e.files` 或 `e.uris` 非空 → 转交媒体插入流水线。
  2. 若 `e.text.trim()` 为合法 `http://` / `https://` URL，且主选区非空、单行、且选区文本自身非 URL → 调用 `api.edit(vec![EditorEdit { range, text: format!("[{selected}]({url})") }])` 单步成链。
  3. 否则调用 `api.insert(e.text)` 正常粘贴（若用户开启了粘贴自动中英加空格则先做文本级处理）。
- **输入时中英文/数字实时自动加空格（`editor.enhancements.cjkAutoSpaceOnEdit`）**：
  - 仅在 `.lava.json` 启用 `cjkAutoSpaceOnEdit: true` **且 `!is_composing`**（未处于中文 IME 组合态）时生效，绝不打断拼音/五笔候选上屏。
  - **局部边界检查（非全文重跑）**：在 `on_change` 中读取同步 `editor_api.selections()` 主光标（仅当无选区且光标单步前移插入字符时），经 `Utf16LineIndex` 定位光标前后的 UTF-8 字符对，检查是否构成 `CJK ↔ Latin/Digit` 紧邻边界。
  - **AST 语法安全豁免**：轻量词法/AST 探测确认光标所在偏移**不在** YAML Frontmatter、围栏/缩进代码块、行内代码 `` `...` ``、LaTeX `$...$`/`$$...$$`、URL 或 Markdown 链接目标 `](...)` 内。
  - **防 `on_change` 重入循环与撤销栈洁净**：维护非响应式防重入标志 `suppress_auto_space_once: Stored<bool>`——调用 `editor_api.edit(vec![EditorEdit { range: utf16_boundary, text: " ".into() }])` 前置为 `true`，在随后触发的那次 `on_change` 中立即清零并跳过检测，光标精确停留在新字符之后且可正常撤销。
- **表格快捷编辑（`Tab` / `Shift+Tab` / `Enter`）**：
  - 当 `Editor` 聚焦时注册 focus-scoped 快捷键：在 Rust 侧使用 **`on_key_with_handle`**（传入 **`KeyOptions { over_focused: OverFocused::Always, .. }`**，并将返回的 `KeyHandle` 存入 `Stored<Option<KeyHandle>>` 在 `on_blur` 时 drop 释放；或者直接挂在 `when(editor_focused, ...)` 响应式 owner 下随焦点自动创建/销毁）。
  - 触发时先检查补全弹窗是否未打开，再经 `Utf16LineIndex` 检查光标所在行是否属于 GFM 表格块：
    - 非表格内或补全弹窗打开时：透传执行默认 `EditorApi::run(EditorCommand::Indent | Outdent | Newline)`。
    - 表格内 `Tab` / `Shift+Tab`：计算下一/上一单元格起止 UTF-8 列并换算为 UTF-16 `EditorPosition`，定位并选中单元格内容；若位于末行末格且按 `Tab`，自动追加一行等列数空行，调用 `dprint::format_text_range` 对齐表格并将光标置于新行第 1 格。
    - 表格内 `Enter`：非空行插入新行并跳至第 1 格；若当前为全空尾行，删除该空行并退出表格进入普通段落。
- **YAML Frontmatter 自动维护规则**：
  - **新建笔记**：若 `frontmatter.autoCreateOnNewNote == true`，生成：
    ```markdown
    ---
    date: 2026-12-29T22:30:00
    ---

    # 笔记标题
    ```
  - **保存已有笔记**：先用锚定检测确认文件开头是否**原本已存在**合法 YAML Frontmatter（`^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)`）：
    - 若已有 Frontmatter 且 `autoUpdateLastUpdateExistingOnly == true`：用外科行补丁器原地更新 `last-update: YYYY-MM-DDTHH:mm:ss`（若尚无该键则在 `date:` 行后或闭合 `---` 前插入），不破坏注释、其他字段格式及未知属性。
    - 若原本无 Frontmatter：默认**不强行补头**，仅当用户在 `.lava.json` 主动开启 `addFrontmatterToPlainNotesOnSave: true` 时才补充。

---

## 8. 多格式媒体管线与移动端 `assets-tmp/` 延迟压缩闭环

### 8.1 内容寻址与哈希命名

- 使用 `blake3` `1.8.9` 计算最终落盘文件内容的 BLAKE3 摘要，取前 **16 位小写十六进制字符**（64-bit）：
  - 正式媒体：`<vault>/assets/<hash16>.<ext>`，Markdown 写入 `![alt](/assets/<hash16>.<ext>)`。
  - 移动端临时媒体：`<vault>/assets-tmp/<hash16>.<orig_ext>`，Markdown 写入 `![alt](/assets-tmp/<hash16>.<orig_ext>)`。
- **天然去重与碰撞防护**：若目标路径已存在，比较文件长度与完整 256-bit BLAKE3 哈希；内容一致则直接复用实现天然去重；极端碰撞时自动扩展为 24 位十六进制。

### 8.2 跨端插入与桌面转码矩阵

| 媒体类别 | 输入格式 | 桌面端处理（`#[cfg(not(target_os = "android"))]`） | 移动端处理（Android） |
| --- | --- | --- | --- |
| **静态图** | PNG / JPEG / WebP(静) / BMP / TIFF | `image` `0.25.10` 解码 + EXIF 自动旋转 + 长边超限 `Lanczos3` 缩放 → `ravif` `0.13.0`（或 WebP，按 `.lava.json` 质量/格式）编码至 `assets/<h>.avif` | 原样计算 BLAKE3 存入 `assets-tmp/<h>.<ext>` |
| **矢量图** | SVG | 保持原样，按 BLAKE3 存入 `assets/<h>.svg` | 原样存入 `assets/<h>.svg`（无需二次转码） |
| **动图** | GIF / APNG | `gif` `0.14.2` / `png` `0.18.1` 全画布逐帧合成 RGBA → `webp-animation` `0.10.0` 编码为动图 WebP 存入 `assets/<h>.webp` | 原样存入 `assets-tmp/<h>.<gif\|png>` |
| **视频** | MP4 / MOV / MKV / WebM | 探测 `ffmpeg`（优先设备配置 `ffmpegPath`，次选 `which::which("ffmpeg")`），调用安全预设 `-c:v libx264 -preset medium -crf 23 -pix_fmt yuv420p -movflags +faststart -c:a aac -b:a 128k`（Windows 加 `CREATE_NO_WINDOW = 0x08000000`），通过 `-progress pipe:1 -nostats` 与 `ffprobe` 汇报进度 → `assets/<h>.mp4`；未找到 `ffmpeg` 时降级原样存入 `assets/<h>.<ext>` 并弹窗提示前往设备设置指定路径 | 原样存入 `assets-tmp/<h>.<ext>` |
| **音频** | M4A / MP3 / WAV / FLAC / OGG / Opus | 调用 `ffmpeg` 转码为 M4A（`-vn -c:a aac -b:a 128k -movflags +faststart`）或 Opus（`-vn -c:a libopus -b:a 96k`）→ `assets/<h>.<m4a\|opus>`；缺 `ffmpeg` 同上降级提示 | 原样存入 `assets-tmp/<h>.<ext>` |

- **插入入口全覆盖**：剪贴板粘贴（`Editor::on_paste` + NSH 自由函数 `clipboard_image()` / `clipboard_files()`）、文件拖拽（`on_file_drop`）、桌面系统文件选择（`file_dialog().open_files()`）、移动端相册与文件选择（`pick_images(...)` / `pick_files(...)`）。
- **全平台 AVIF 解码兜底**：当系统 `Image` 视图（如 Android API 26–30 或未装 AV1 扩展的 Windows）触发 `on_error` 无法直接解码 `.avif` 时，由 `AvifFallbackDecoder` 在 `background()` 调用纯 Rust `zenavif` `0.2.0`（`rav1d` `1.1.0`）解码为 PNG 并原子写入 `<cache_dir>/avif-decode/<hash>.png`，随后更新 `image(src)` 显示，同一哈希仅解码一次。

### 8.3 桌面端 `assets-tmp/` 后台自动毕业闭环

```mermaid
flowchart TD
    T["Trigger: Desktop Startup / notify on assets-tmp / Command Palette"] --> S["Scan assets-tmp/ (skip .syncthing.*.tmp & mtime < 2s)"]
    S --> Q["Enqueue in MediaQueueStore (concurrency = 2)"]
    Q --> X["Transcode to temp file (ravif / webp-animation / ffmpeg)"]
    X -->|"Failed"| Keep["Preserve assets-tmp/<old> + Record error + Toast"]
    X -->|"Success"| H["Compute final BLAKE3-16 -> atomic persist assets/<new>.<ext>"]
    H --> R["AST Link Rewriter: /assets-tmp/<old> -> /assets/<new>.<ext> across all .md"]
    R -->|"Any note rewrite failed"| Keep2["Keep assets-tmp/<old> (safe idempotent retry next time)"]
    R -->|"All referencing notes persisted"| Del["Delete assets-tmp/<old> + Emit completion toast"]
```

- **幂等与防 Syncthing 竞态**：跳过以 `.syncthing.` / `.lava-tmp-` 开头及距上次修改不足 2 秒的文件，确保 Syncthing 已完全同步落盘；遵循「先落盘新资产 → 再原子重写全部引用笔记 → 最后才删除临时源文件」严格顺序，任何一步中断重启后均可安全幂等续跑，绝不产生断链。由于临时源文件毕业后即删除且不维护额外体积元数据表，后续灯箱与媒体信息仅展示真实文件格式、分辨率与当前磁盘大小，不伪造历史压缩百分比。

### 8.4 手动孤立附件清理（防同步误删）

- 仅通过菜单/命令面板**手动触发**「扫描孤立附件」，绝不自动静默删除。
- 扫描算法：枚举 `assets/` 与 `assets-tmp/` 全部文件，减去 `VaultIndex`（及当前未保存脏缓冲区）中所有已引用的媒体路径集合。
- 预览面板展示：缩略图、文件名、体积、修改时间（修改时间 `< 24h` 的条目显示「近期同步保护」提醒且默认不勾选），用户勾选确认后在桌面端移入回收站（`move_to_trash`）、Android 端二次确认删除。

---

## 9. 搜索、快速切换、莫奈 HCT 主题与字体策略

### 9.1 全文搜索、正则检索与索引缓存

- **内存索引架构（`lava-core::index::VaultIndex`）**：
  - 放弃 `tantivy`（中文默认分词差、跨词元正则失效、APK 体积与 Android mmap 隐患，详见 `#9`），采用轻量化纯 Rust 内存文档表 + 磁盘元数据快照（`<cache_dir>/index/<vault_id>.bin`）。
  - 冷启动时加载缓存快照并后台流式校验 `(path, mtime, size)`，仅重解析变更笔记，1,000 篇笔记秒级就绪。
- **检索管线**：
  - 普通关键词：使用 `aho-corasick` `1.1.5`（支持大小写敏感开关）与 `memchr` `2.8.1` 行界定位。
  - 正则表达式：编译 `regex` `1.13.1`（附带错误语法即时提示，防 ReDoS 由 `regex` 线性时间 NFA 引擎天然保证）。
  - 目录过滤：按规范库根前缀（如 `/notes/work/`）过滤候选集。
  - 异步防过期：搜索在 `background()` 运行并携带递增 `query_gen: u64`，旧查询结果直接丢弃；返回结果含匹配行号、高亮片段字节区间，点击直达对应笔记与精确位置。
- **快速切换（Quick Switcher）**：使用 `nucleo-matcher` `0.3.1` 对笔记标题、路径与标题锚点实时模糊打分，完美支持中英文混输与路径片段缩写匹配。

### 9.2 莫奈动态取色（HCT）与 `nsh-m3` / NSH 主题桥接

```mermaid
flowchart LR
    subgraph SeedSource["Seed Resolution"]
        And["Android 12+: device.androidFollowWallpaperColor\n-> Reactive NSH accent_color(): Option<AdaptiveColor> -> RGB"]
        VaultSeed["Desktop / Android Override:\n.lava.json theme.monetSeed (Preset / Picker / Image QuantizerCelebi)"]
    end

    SeedSource --> HCT["material-colors 0.5.0\nSchemeTonalSpot (Light & Dark 40+ M3 Roles)"]
    HCT --> Bridge["ThemeBridge (src/store/theme_store.rs)"]
    Bridge --> NshTheme["nsh set_tokens(theme.into_tokens()) + set_color_scheme(...)"]
    Bridge --> M3Theme["nsh_m3::theme::ColorScheme / ColorOverrides"]

    Iso["CodeTheme Registry (syntect + two-face)\n.lava.json syntaxLight / syntaxDark"] -. "Strictly Isolated (Zero Monet link)" .-> CodeUI["CodeBlockView / Editor / DiffView"]
```

- **Android 12+ 壁纸动态取色（零 JNI 主路径）**：
  - NSH `0.11.1` 在 Rust 侧原生暴露响应式 **`accent_color() -> Option<AdaptiveColor>`**（对应 TSX `accentColor()`），由 Android 系统动态颜色（以及 Windows / Linux Portal accent color）驱动。
  - 当 Android 设备的 `device.json` 开启 `androidFollowWallpaperColor: true`（默认开启）且 `accent_color()` 返回 `Some(adaptive)` 时，先按当前明暗外观将 `AdaptiveColor` 解析为 sRGB `Rgb(r, g, b)`，再直接作为种子输入 `material-colors` `0.5.0` `SchemeTonalSpot` 生成一致且高对比度的完整 40+ M3 亮/暗角色，无需编写脆弱的 JNI 色板读取代码（仅在未来需要 1:1 复刻 OEM 非标准 tonal stop 时才预留 API 31+ `system_accent1_500` JNI 可选适配器）。
- **从图片提取种子色**：用户选取图片后先用 `image` 缩放到 `128×128`，经 `material_colors::quantize::QuantizerCelebi` + `Score` 提取高质主色，预览确认后写入 `.lava.json` `theme.monetSeed`。
- **Callout 语义色 HCT 协调（Harmonization）**：
  - 针对 12+ 种 Obsidian Callout 语义色（`note`/`info`、`tip`、`important`、`warning`/`caution`/`attention`、`danger`、`question` 等），不写死与动态主题割裂的静态色值，而是在 `lava-core::theme` 中调用 **`material_colors::blend::harmonize(semantic_base, active_monet_seed)`** 使各语义色向当前莫奈种子色轻微偏转以融入整体色调；同时施加**最小 HCT 色相分离约束（`ΔHue ≥ 35°`）**——当 Android 12+ 壁纸莫奈种子本身为绿色系（如松林苔青 `#3D6A4E`）时，`[!tip]` 自动向青绿/松石绿偏移，确保语义卡片与壳层主色/容器色始终层次分明。
- **统一注入 `nsh_base` 与 `nsh_m3`**：
  - `ThemeStore` 将 M3 全部角色（`surface`, `surfaceContainerLowest..Highest`, `primary`, `secondaryContainer`, `tertiaryContainer`, `errorContainer`, `outlineVariant` 等，与 [ui-design.md](file:///home/liusq/workspace/lava/docs/ui-design.md) §2.2–§2.4 完全对齐）同时映射到：
    1. 构造 `Theme`（同时写入标准 shadcn 别名如 `background`/`foreground`/`card`/`popover`/`muted`/`accent`/`border`/`input`/`ring`/`sidebar`、Lava 领域语义 token 如 `callout-note-bg`/`spoiler-bg`/`diff-added-bg`，并通过 `Theme::set_font("font-sans", ...)` 配置含 `Maple Mono NF CN` 的正文回退字体栈），调用 NSH Rust 运行时接口 **`set_tokens(theme.into_tokens())`** 与 `set_color_scheme(...)`，保证所有 `nsh_base` 控件随莫奈无缝换肤；
    2. `nsh_m3::theme::ColorScheme` / `ColorOverrides`，驱动全部 `nsh_m3` 组件。
  - 亮/暗切换结合 `nsh_m3::theme_reveal()` 实现发散式切换动效，遵循 `reduce_motion()` 降级为瞬切。

### 9.3 字体策略（Maple Mono NF CN 系统优先 + 按需下载）

1. **启动探测**：
   - 若 `device.json` 配置了 `customEditorFontPath` 且文件可读，直接读入字节调用 NSH `register_font(bytes)`（`index.d.ts:398-399`）。
   - 否则在 Linux / Windows 上用 `fontdb` `0.24.0`（`load_system_fonts()`）检索 `"Maple Mono NF CN"`；在 Android 上（`load_system_fonts` 为空操作）直接检查 `<cache_dir>/fonts/MapleMono-NF-CN/`。
   - 若已命中本地缓存的 `.ttf` 文件，批量调用 `register_font` 立即生效，并刷新 `Theme::set_font("font-sans", ...)` + `set_tokens(theme.into_tokens())` 以同步启用阅读态 Nerd Font 回退。
2. **按需一键下载**：
   - 若系统与缓存均未检测到，编辑器先优雅回退至系统等宽字体，并在设置页及首次进入编辑态时展示非阻塞提示条。
   - 用户点击「一键下载 Maple Mono NF CN」后，在 `spawn` 中通过 NSH 原生 `fetch` 下载 `subframe7536/maple-font` 对应版本的 `MapleMono-NF-CN-unhinted.zip`（HiDPI/Android/桌面显示锐利），流式/异步写入临时文件，使用纯 Rust `zip` `9.9.0`（`default-features = false, features = ["deflate"]`，强制校验 zip-slip 路径安全）解压 `.ttf` 到 `<cache_dir>/fonts/MapleMono-NF-CN/`，随后逐个调用 `register_font(bytes)` 并更新 `font-sans` 回退栈，**零重启即时生效**。

---

## 10. 技术风险、缓解策略与分阶段实施路线图

### 10.1 关键技术风险与缓解矩阵

| 风险项 | 严重度 | 根因说明 | 工程缓解策略 |
| --- | --- | --- | --- |
| **1. `dprint-plugin-markdown` 误伤扩展语法** | 高 | `dprint` 按 CommonMark/GFM 规则重排段落与转义符号，可能破坏 `$$...$$`、`> [!type]`、`- [/]` 与 `\|\|spoiler\|\|` | 引入严格 `SyntaxProtector` mask/unmask 层 + 1:1 哨兵完整性校验（任何不匹配立即中止不改写）；在 `lava-core` 建立覆盖 50+ 边界用例的黄金回归测试集（含中英混排、嵌套列表、表格内公式、多行 Callout） |
| **2. Android NDK 跨编译失败与 APK 膨胀** | 高 | `onig_sys`、`dav1d`、`libwebp`、`tree-sitter` 等 C 依赖极易在 Android NDK 编译失败或导致包体膨胀；且 `nsh-base` 默认特性含 `highlight` 会隐式拉入 `syntect/regex-onig` (`onig_sys`) | `nsh-base` 与 `nsh-platform-android` 均强制 `default-features = false` 并**排除 `highlight`**（仅开 `editor`/`math`/`svg`）；应用层 `syntect`/`two-face` 用 `default-fancy` 纯 Rust；AVIF 解码兜底用纯 Rust `zenavif` (`rav1d`)；所有转码编码 crate（`ravif`/`webp-animation`/`which`）严格 `cfg(not(target_os = "android"))` |
| **3. `ravif` x86_64 汇编依赖 `nasm`** | 中 | `ravif` 默认 `asm` 特性在 Linux/Windows x86_64 构建环境需要 `nasm` 编译器 | 在 CI 与构建文档明确安装 `nasm`（提速 2–4×），并在 `Cargo.toml` 中通过可选 feature `avif-asm` 隔离，无 `nasm` 环境可无痛退回纯 Rust `threading` 模式 |
| **4. Android `MANAGE_EXTERNAL_STORAGE` 限制与 `inotify` 上限** | 高 | API 30+ 无法用普通弹窗申请；OEM 限制 `inotify` watch 数量且后台会冻结进程 | 提供专用引导页跳转系统特殊权限页 + 应用私有目录降级模式；`notify` 监听失败自动退 `PollWatcher`；App 每次回到前台强制跑一次毫秒级 `(path, mtime, size)` 增量扫描补齐 Syncthing 变更 |
| **5. `Editor` 超长文档语法高亮与分屏预览卡顿** | 中 | 全量同步高亮或每次按键重解析整篇文档会阻塞 NSH 引擎线程 | 预览解析 150ms 去抖 + 移入 `background()` 线程池；`Editor` 语法 `EditorDecoration` 按 `visible_range()` ±80 行增量计算并缓存各行 `syntect::ParseState`，确保万行笔记流畅输入 |
| **6. Android / Linux 上 Mermaid SVG 中文裁切或方块字** | 中 | `mermaid-rs-renderer` 的文本宽度估算偏拉丁字符，且 Android 上 `resvg` 默认不扫 `/system/fonts` | 渲染前为中文标签适当增加节点水平 padding，并在生成 SVG 中注入已注册的 CJK 字体族；启动时确保将缓存/系统 CJK 字体注册至 SVG 渲染环境；通过 `DiagramRenderer` Trait 保留切换 `selkie-rs` 退路 |
| **7. Windows 原子写盘遭遇 Syncthing / Defender 短暂文件锁** | 中 | Windows 上 `MoveFileExW` 覆盖正在被扫描的文件可能瞬间报 `ERROR_SHARING_VIOLATION` | `atomic_write` 内置 3 次指数退避重试（`25ms/75ms/150ms`），失败时绝不丢弃内存脏状态并给出清晰重试提示 |
| **8. 表格 `Tab`/`Enter` 与编辑器默认缩进/补全弹窗冲突** | 中 | 补全弹窗开启时 `Tab`/`Enter` 应确认补全而非触发跳格 | 表格按键拦截器严格检查「仅当补全弹窗未激活且光标在 GFM 表格行内」才接管，其余情况交回 `Editor` 原生行为 |

### 10.2 分阶段实施路线图与验收标准

| 阶段 | 核心交付内容 | 验证与放行门禁 |
| --- | --- | --- |
| **M0 · 工程骨架与领域基建** | 拆出 `crates/lava-core` Workspace（含 `Utf16LineIndex` 坐标映射）；配置 `Cargo.toml`（`nsh-base` `default-features = false, features = ["editor", "math"]`、Linux `sound`/`webp`、Windows `media`/`webp`、Android `svg`/`editor`/`math` 及桌面专属转码依赖）与 `nsh.json`（`MANAGE_EXTERNAL_STORAGE` + `maxSdkVersion: 29` 旧权限 + `minSdk=26`）；建立 `.lava.json` / `device.json` 配置模型、原子写盘与 `src/ui/` M3 基础组件库 | `cargo check --all-targets`、`cargo test -p lava-core`（含 UTF-8↔UTF-16 中英文/Emoji 坐标单测）通过；确认 Android 依赖树零 `onig_sys`；`nsh check` 零警告；`Headless` 启动冒烟测试通过 |
| **M1 · 笔记库管理、链接引擎与阅读模式** | 目录树增删改移（含 `move_to_trash`）与忽略规则；`VaultPath` + AST 字节级链接重写器；`LavaDocument` → `nsh_base::text_view::Document` 渲染管线（GFM、`==highlight==`、12+ 折叠 Callout、原生 LaTeX、纯 Rust Mermaid SVG、多样复选框点击回写、`||spoiler||`、隔离主题代码块、图片灯箱、Video/Audio 卡片） | `lava-core` 链接重写/锚点/扩展解析单测 ≥ 90% 核心覆盖；`nsh test` 验证复选框点击回写、黑幕切换、Callout 折叠与库内跳链；Linux/Windows 实机亮/暗截图验收 |
| **M2 · 源码编辑器、分屏与写作增强** | `Editor` 隔离主题增量高亮、`Maple Mono NF CN` 探测与按需下载注册；4 大 LSP 补全源（LaTeX/Callout/路径/代码语言）；`Ctrl+Click` `definition_link`；URL 选中粘贴成链；表格 `Tab`/`Enter` 导航；桌面分屏 `ResizablePanelGroup` 与双向防回环同步滚动 | `Headless` 测试覆盖补全请求/接受、粘贴成链、表格追加行；实机验证 CJK IME 输入不卡顿与分屏同步滚动无抖动 |
| **M3 · 格式化管线、Frontmatter 与命令面板** | `dprint-plugin-markdown` + `SyntaxProtector` + CJK 间距/标点可选后处理；IME 安全/光标稳定/单步撤销的 Format-on-Save；YAML Frontmatter `date` 与外科 `last-update`；`Command` 面板（7 大格式化指令）+ `ShortcutInput` 自定义快捷键 | 50+ 复杂 Markdown 黄金样本格式化往返测试零损坏；验证 `Ctrl+Z` 一次撤回格式化且无 Frontmatter 笔记不被强行补头 |
| **M4 · 媒体管线与跨端 `assets-tmp/` 闭环** | BLAKE3-16 命名去重；桌面 `ravif` AVIF + `webp-animation` 动图 WebP + `ffmpeg` 探测/自定义路径/预设转码；`zenavif` 全平台 AVIF 解码兜底；移动端 `assets-tmp/` 写入与桌面端自动扫描 → 转码 → 全库链接原子重写 → 删除闭环；手动孤立附件清理面板 | 集成测试模拟「移动插入 `assets-tmp/` → 桌面毕业迁移 → 链接原子更新 → 失败保留源文件」全链路；验证缺 `ffmpeg` 优雅降级 |
| **M5 · 搜索、反向链接、同步冲突与莫奈主题** | 内存全文/正则搜索（`regex`/`aho-corasick`）+ `nucleo-matcher` Quick Switcher + Backlinks 实时面板；`notify-debouncer-full` 外部变更重载与 `DiffView` 冲突合并；`.sync-conflict-*` 识别与解决；`material-colors` HCT 调色板 + 图片提色 + Android 12+ `accent_color()` 跟随 + `nsh_m3::theme_reveal` | 1,000 篇中英文笔记检索延迟 < 20ms；外部修改脏缓冲触发 `DiffView` 零数据丢失；亮/暗与多莫奈种子下代码块配色严格隔离验证 |
| **M6 · 三端适配、Android 权限与发布打包** | 完善官方 M3 四级断点 Compact (`<600dp`) / Medium (`600–839dp`) / Expanded (`840–1199dp`) / Large (`≥1200dp`)（手机抽屉 + `.pb_keyboard()` 底部快捷工具栏 + 返回手势）；Android `MANAGE_EXTERNAL_STORAGE` 引导与私有库降级；`nsh test --trace` 性能基线与全量键盘/无障碍验收；`nsh package` 产出 Linux、Windows、Android 安装包 | Linux GTK4、Windows Win32、Android (API 26+ 手机与平板) 三端实机冒烟与视觉检查清单全项通过 |
