# Lava Material You (M3 / M3E) UI & Interaction Design Specification (v4.3)

> **Product**: Lava — Native, lightweight, local-first Markdown notes app (Rust + Native Shell `nsh` 0.11.1 + `nsh-m3` 0.4.2)
> **Targets**: Linux (GTK 4), Windows (Win32), Android (API 26+, Phone & Tablet)
> **Penpot Workspace**: `https://design.penpot.app/?screen=workspace&team-id=7d3e61e0-34c6-81f6-8008-fdb7c79eedbf&file-id=af0d4999-2a12-80e9-8009-2bbe2be6ac0a&page-id=af0d4999-2a12-80e9-8009-2bbe2be6ac0b`
> **Normative Basis**: `docs/requirements.md` (v1.2), `docs/tech-design.md`, Official Material Design 3 (M3 / M3E), and NSH Design Guides (`nsh-design-guides`)

---

## 1. Product Model, Visual Thesis & Strict Realism Rules

### 1.1 Task-First Architecture & Iconography Semantics
Every Lava screen serves the user's real local-file workflow:
- **Primary task**: Read, write, search, and cross-link plain-file Markdown notes inside a local vault folder with zero database lock-in.
- **Objects in user mental model**: Local Vault Folder → Real Folder Tree (`/notes/...`) → Markdown Notes → Content-Hashed Media (`/assets/<16-hex>.<ext>`, mobile `/assets-tmp/<16-hex>.<ext>`) → Backlinks → Local Conflict Files (`.sync-conflict-*`).
- **Visual thesis**: Calm, warm editorial Material Design 3 / M3 Expressive (M3E). Default vault seed **熔岩赤陶 (`#C4532D`)** gives subtle warmth to chrome surfaces while keeping the reading canvas quiet and unobstructed. Strong color, bold weights, badges, and Filled Primary buttons remain scarce (one primary commit per decision area).
- **Zero web-template clichés & mandatory vector icons**:
  - **No left-edge colored bars** on active rows or tabs — selection uses M3 tonal container pills (`secondaryContainer`).
  - **Drawn vector icons only** (single family: **Material Symbols Rounded**, 1.75px stroke, SVG assets via `src/ui/icon.rs`) — never Unicode glyphs (`▾ ✕ ☰ ✓`), text placeholders (`"[]"`, `"图"`, `"格式"`), or emoji in UI chrome or toolbars (including `07B` Mobile Quick Toolbar!).
  - **Backlinks icon**: Always a **Link / Two-Way Link** icon — never an undo arrow (`↺`).
  - **Settings icon**: Always an unmistakable **6-tooth hollow-center mechanical gear** (`24×24` viewBox cog path + centered circular hole `r=3.2`) — never a sun (`☼`).
  - **Desktop custom hidden title bar** (`TitleBarStyle::Hidden`, `44pt`, `.window_drag(true)`, OS caption buttons inset via `title_bar()`).
  - **Opaque tonal surfaces** on Linux & Android < 12; reading & editing panes remain 100% opaque across every platform.

### 1.2 Hard Realism & Product-Copy Guardrails
1. **Zero design-spec meta commentary or engineering jargon inside product screens**: No `"严格独立于莫奈主题"`, `"无 WebView"`, `"Catppuccin Frappé · Maple Mono"` in editor chrome, `"壁纸莫奈 · #3D6A4E"`, `"Android 14 · API 34"`, `"dprint-plugin-markdown"`, or `"原子写入 .lava.json"`. Always keep `.lava.json` lowercase.
2. **Only display locally verifiable state — ZERO fake Syncthing status or impossible stats**:
   - Never display `"Syncthing · 刚刚同步"`, `"已同步"`, or `"合并后同步至 Syncthing"`.
   - Accurate Android permission copy (`07E`): `"直接读写共享目录，可与 Syncthing 等外部工具协作"`.
   - Real Syncthing conflict naming: `Syncthing 同步策略.sync-conflict-20261229-213510-7K9P2QX.md`.
   - Unified `/assets-tmp/` pending count across EVERY screen (`02A`, `02B`, `04B`, `06A`, `06C-1`, `07C`, `07E`): **`3 项待压缩`** (matching the exact 3 items in `04B`'s queue).
   - Image Lightbox (`05C`) displays ONLY real file metadata (`AVIF · 1600×920 · 48 KB`), `1 / 1` with disabled prev/next arrows, and preserves the EXACT Light raster image (`#FFFBF8` card) over the dark scrim (images do not invert in dark mode).
3. **Strict distinct 16-hex BLAKE3 media filenames everywhere**:
   - Permanent assets: `/assets/9f3a81c4b2e07d11.avif` (IO ring diagram), `/assets/3d7e91a50b4c6f28.mp4` (demo video), `/assets/8c2f41b09e12a7c3.m4a` (meeting audio).
   - Pending `/assets-tmp/` assets (`04B` & `07B`): `/assets-tmp/c81e4a92d3f05b1a.jpg` (mobile temp image), `/assets-tmp/7a4b9e21f0c38d65.mov` (temp video waiting on `ffmpeg`), `/assets-tmp/e5b02c81a49f3d12.png` (decode-failed image).
   - Orphan assets (`05D-3`): `/assets/91b0c4d2e8a7f103.avif`, `/assets/4a2f80c1b9e6d312.png`, `/assets/7f1e3b90c2a4d851.m4a`.
4. **Typography & CJK punctuation craft**:
   - Zero space before Chinese full-stop `。` after inline links (`NSH 渲染管线调研。`, never `NSH 渲染管线调研 。`).
   - Clean single-line search title truncation on narrow sidebars (`Rust 异步运行时与零拷贝 IO 笔…`, never orphaned `记.md` on line 2).
   - Symmetric LaTeX typesetting (`02A`, `04A`, `04B`, `06B`, `07A`): upper limit `n` centered directly above `Σ` (identical center X to lower limit `i = 1`), and subscript `sched` snug right beside `δ`.

### 1.3 App `ui` Layer & `nsh/base` Ownership
Feature modules compose only Lava's `src/ui/` controls (wrapping `nsh-m3` 0.4.2 + `nsh-base` 0.11.1):

| Lava `src/ui/` Component | Underlying Primitive | Behavior & Contract |
| --- | --- | --- |
| `Button`, `IconButton`, `Fab` | `nsh_m3::Button` / `nsh_base::Button` | `filled`, `tonal`, `outlined`, `text`/`ghost`, `danger`; single `size` controls height, padding, font, icon, radius |
| `SegmentedModeBar` | `nsh_base::ToggleGroup` | Unified pill outer silhouette (`radius-full`), single sliding tonal indicator (`阅读` / `编辑` / `分屏`) |
| `DocTabs` | `nsh_base::Tabs` / `Tab` | Arrow navigation, unsaved dot synchronized with save status, close button, overflow scroll arrows + tab-list menu |
| `NavRail`, `TreeRow` | `nsh_m3::navigation_rail` / `List` | Labeled items (`文件`, `搜索`, `反链`, `设置`), strictly ONE active pill at a time; true indented folder hierarchy |
| `Select`, `Combobox` | `nsh_base::Select` / `Combobox` | Desktop popup ≥ trigger width (`cover=false`, `align=end`); Mobile bottom sheet |
| `Menu`, `ContextMenu` | `nsh_base::Menu` + `Submenu` | Desktop cascading submenus; Mobile bottom sheet |
| `Dialog`, `AlertDialog`, `Sheet` | `nsh_base::Dialog` / `AlertDialog` / `Sheet` | Escape / Android back dismisses topmost layer and restores focus to trigger |
| `Switch`, `Checkbox`, `Input`, `Slider` | `nsh_m3` / `nsh_base` equivalents | Immediate feedback on reversible toggles; `2px` outward `focus-visible:` ring |
| `Toast` | `nsh_base::Toast` | Desktop bottom-right card (swipe sideways); Mobile bottom capsule above toolbar (swipe down) |

---

## 2. Material You (M3 / HCT) Color Token System

### 2.1 Monet Seed & Appearance Ownership Strategy (Unified Across All 3 Platforms)
- **Vault-Shared (`.lava.json`, per `requirements.md §6`) on Desktop, Tablet & Mobile**:
  - **`深浅外观模式`**: Unified option order and default selected value **`跟随系统` [SELECTED] | `浅色` | `深色`** across ALL 3 platforms (`05D-1` Desktop, `06C-2` Tablet, `07E` summary row, `07G` Mobile sub-page).
  - **`默认莫奈种子色` (`theme.monet_seed`)**: Unified **4 presets** (**熔岩赤陶 `#C4532D`** [default], **松林苔青 `#3D6A4E`**, **群青墨蓝 `#3F5AA9`**, **暮紫靛青 `#7B4B94`**) + **`#C4532D` Custom HEX input** + **`从图片提色…`** (`QuantizerCelebi` image extraction) across ALL 3 platforms (`05D-1`, `06C-2`, `07G`).
- **Android 12+ Device-Local Override**: `device.follow_android_wallpaper = true` is a device-local toggle (`06C-1` Tablet Device tab, `07E` Mobile Device card) reading OS wallpaper Monet via NSH `accent_color()`. Turning it off cleanly falls back to `.lava.json`'s `theme.monet_seed` (`"关闭后将回落使用 .lava.json 中的默认莫奈种子色"`). All Mobile screens (`07A–07G`, Light & Dark) showcase unified **松林苔青 (`#3D6A4E`)** wallpaper Monet.

### 2.2 Volcanic Terracotta (`#C4532D`) — Light & Dark M3 Tokens (WCAG Verified)

| M3 Semantic Token | Light Hex | Dark Hex | Usage | Contrast (L / D) |
| --- | --- | --- | --- | --- |
| `primary` / `onPrimary` | `#9C3B1A` / `#FFFFFF` | `#FFB59D` / `#5B1A03` | Primary CTA, links, active search match ring, focus ring | `6.88:1` / `7.75:1` |
| `primaryContainer` / `onPrimaryContainer` | `#FFDBD0` / `#3B0D00` | `#7E2B0E` / `#FFDBD0` | FAB fill, prominent active badges, active Find match fill | `13.10:1` / `7.28:1` |
| `secondary` / `onSecondary` | `#77574D` / `#FFFFFF` | `#E7BDB0` / `#442A21` | Quiet accent icons | `6.45:1` / `7.69:1` |
| `secondaryContainer` / `onSecondaryContainer` | `#F5DDD5` / `#2C150E` | `#5D4036` / `#FFDBD0` | Nav Rail active pill, active tree row, active tab/segment, tonal buttons | `13.26:1` / `7.24:1` |
| `tertiary` / `onTertiary` | `#6B5D2F` / `#FFFFFF` | `#D8C58D` / `#3A2F05` | Pending media accent | `6.50:1` / `7.74:1` |
| `tertiaryContainer` / `onTertiaryContainer` | `#F5E1A7` / `#231B00` | `#52461A` / `#F5E1A7` | `==highlight==`, non-active Find/Search match tint, `assets-tmp` chip | `13.20:1` / `7.21:1` |
| `error` / `onError` | `#BA1A1A` / `#FFFFFF` | `#FFB4AB` / `#690005` | Destructive actions, conflict accent, errors | `6.46:1` / `7.72:1` |
| `errorContainer` / `onErrorContainer` | `#FFDAD6` / `#410002` | `#93000A` / `#FFDAD6` | `.sync-conflict-*` pill & banner surface | `13.26:1` / `7.24:1` |
| `surface` / `onSurface` | `#FFFBF8` / `#231917` | `#1A120F` / `#F1DFDA` | Reading canvas, Settings ground, primary text | `16.69:1` / `14.34:1` |
| `surfaceContainerLowest` | `#FFFFFF` | `#140D0B` | Elevated cards inside `surfaceContainerLow`, LaTeX/Mermaid cards | — |
| `surfaceContainerLow` | `#F9F1EC` | `#221A17` | Title Bar, Sidebar, Backlinks Panel | — |
| `surfaceContainer` | `#F3EAE4` | `#271E1B` | Left Nav Rail, Settings grouped cards | — |
| `surfaceContainerHigh` | `#EDE3DC` | `#322825` | Popovers, Menus, LSP Autocomplete, Command Palette | — |
| `surfaceContainerHighest` | `#E7DDD6` | `#3D332F` | Inactive switch track, progress tracks | — |
| `onSurfaceVariant` | `#53433E` | `#D8C2BB` | Secondary labels, timestamps, paths | `9.11:1` / `10.86:1` |
| `outline` / `outlineVariant` | `#85736D` / `#D8C2BB` | `#A08C86` / `#53433E` | Button strokes, 1px hairlines | — |
| `inverseSurface` / `inverseOnSurface` | `#392E2B` / `#FFEDE7` | `#F1DFDA` / `#392E2B` | Toast, Tooltip, concealed `||黑幕||` solid pill | — |

### 2.3 Forest Moss (`#3D6A4E`) — Complete Light & Dark Android Wallpaper Monet Tokens (`07A–07G`)

| M3 Semantic Token | Moss Light Hex | Moss Dark Hex | Contrast (L / D) |
| --- | --- | --- | --- |
| `primary` / `onPrimary` | `#2D6A46` / `#FFFFFF` | `#95D5A9` / `#00391D` | `6.44:1` / `7.72:1` |
| `primaryContainer` / `onPrimaryContainer` | `#B1F1C4` / `#00210F` | `#12512F` / `#B1F1C4` | `13.27:1` / `7.24:1` |
| `secondaryContainer` / `onSecondaryContainer` | `#D2E8D5` / `#0E1F13` | `#384B3C` / `#D2E8D5` | `13.27:1` / `7.25:1` |
| `tertiaryContainer` / `onTertiaryContainer` | `#BFEAF9` / `#001F27` | `#224D59` / `#BFEAF9` | `13.05:1` / `7.19:1` |
| `surface` / `onSurface` | `#F6FBF4` / `#171D18` | `#101511` / `#DFE4DD` | `16.34:1` / `14.31:1` |
| `surfaceContainerLow` / `surfaceContainer` | `#EFF5EE` / `#E9EFE8` | `#181D19` / `#1C211D` | — |
| `surfaceContainerHigh` / `surfaceContainerHighest` | `#E3E9E2` / `#DDE4DC` | `#262B27` / `#313632` | — |
| `onSurfaceVariant` / `outlineVariant` | `#414942` / `#C1C9BF` | `#C1C9BF` / `#414942` | `8.87:1` / `10.88:1` |
| `inverseSurface` / `inverseOnSurface` | `#2C322D` / `#EDF3EC` | `#DFE4DD` / `#2C322D` | — |

### 2.4 M3 HCT-Harmonized Domain Semantic Tokens (Callouts, Checkboxes, DiffView, Spoiler)
Under green **松林苔青 (`#3D6A4E`, Hue 143°)**, `[!tip]` harmonizes with `ΔHue ≥ 35°` separation into Cyan-Teal (`#DFF4F7` / `#005561` Light, `#102C31` / `#80D4E0` Dark, `Δ49°`):

| Domain Role | Terracotta Light (bg / fg / stroke) | Terracotta Dark (bg / fg / stroke) | Forest Moss Light (bg / fg / stroke) | Forest Moss Dark (bg / fg / stroke) |
| --- | --- | --- | --- | --- |
| **Callout `[!note]` / `[!info]`** | `#E7EFFB` / `#1A4A8A` / `#B7CEF2` | `#1D283A` / `#A8C7FA` / `#334A6E` | `#E6EFFB` / `#1A4A8A` / `#B5CDF2` | `#1C283B` / `#A8C7FA` / `#324A6F` |
| **Callout `[!tip]`** | `#E4F3EA` / `#185E37` / `#B2DFC3` | `#182C22` / `#8DD8A8` / `#2D5440` | **`#DFF4F7` / `#005561` / `#9CD6DF`** *(Δ49°)* | **`#102C31` / `#80D4E0` / `#245760`** |
| **Callout `[!important]`** | `#F3E8FB` / `#5D2A8A` / `#D7BDF2` | `#2C1F38` / `#D7B4F8` / `#4E3866` | `#F2E8FB` / `#5D2A8A` / `#D5BBF1` | `#2B1F39` / `#D7B4F8` / `#4D3866` |
| **Callout `[!warning]` / `[!caution]`** | `#FEF1D9` / `#7B4A00` / `#F2CE91` | `#332614` / `#F7C97E` / `#5C4524` | `#FEF1D9` / `#7B4A00` / `#F2CE91` | `#332614` / `#F7C97E` / `#5C4524` |
| **Callout `[!danger]`** | `#FDEBE9` / `#9A1B1B` / `#F3B7B3` | `#381B1D` / `#F9ABA8` / `#663135` | `#FDEBE9` / `#9A1B1B` / `#F3B7B3` | `#381B1D` / `#F9ABA8` / `#663135` |
| **Callout `[!question]`** | `#E2F3F4` / `#0C595E` / `#A8DCDF` | `#162C2E` / `#8AD4D8` / `#2A5357` | `#E8ECFA` / `#2C438A` / `#BCC8EE` | `#1D243C` / `#B0C4FA` / `#374470` |
| **DiffView Standard Semantics** | Left Removed: `-` `#FDECEB`/`#8C1D18` · Right Added: `+` `#E6F4EA`/`#15572E` · Spacer: `#F3EAE4` hatched | Left Removed: `-` `#391D1F`/`#F9B0AC` · Right Added: `+` `#192E22`/`#9EE2B3` | Same (never flip red/green across sides!) | Same |

- **All 11 Diverse Checkboxes (`01`)**: `[ ]` 待办, `[x]` 已完成, `[/]` 进行中, `[-]` 已取消 *(strikethrough ONLY on `已取消任务`; explanatory note `"删除线仅作用于任务文本"` remains un-struck!)*, `[>]` 已顺延, `[<]` 已排期, `[!]` 重要/阻塞, `[?]` 待确认, `[*]` 标星, `[n]` 备注, `[i]` 信息.

---

## 3. Strictly Isolated Code Syntax Highlighting Theme System (17 Presets)

- **Default Light**: **Catppuccin Latte** (`base #EFF1F5`, `mantle #E6E9EF`, `crust #DCE0E8`, `surface0 #CCD0DA`, `text #4C4F69`, `overlay0 #8C8FA1`, `mauve #8839EF`, `blue #1E66F5`, `green #40A02B`, `yellow #DF8E1D`, `peach #FE640B`, `teal #179299`, `red #D20F39`, `pink #EA76CB`).
- **Default Dark**: **Catppuccin Frappé** (`base #303446`, `mantle #292C3C`, `crust #232634`, `surface0 #414559`, `text #C6D0F5`, `overlay0 #737994`, `mauve #CA9EE6`, `blue #8CAAEE`, `green #A6D189`, `yellow #E5C890`, `peach #EF9F76`, `teal #81C8BE`, `red #E78284`, `pink #F4B8E4`).
- **All 17 Built-In Presets (`6 Light + 11 Dark`, all shown on `01`)**: Catppuccin (Latte, Frappé, Macchiato, Mocha), GitHub (Light, Dark), One (Light, Dark), Tokyo Night (Day, Night, Storm), Nord, Gruvbox (Light, Dark), Rosé Pine (Dawn, Moon, Main).

---

## 4. Exact Official M3 Type Scale, Live Binding, Radii & Breakpoints

### 4.1 Exact Official M3 Type Scale, Document Headings & Live `typographyRefId` Binding Contract (13 Styles)
- **STRICT FONT-SIZE ALLOWLIST ACROSS ALL 28 BOARDS**: `{11, 12, 13, 14, 16, 22, 28, 36}` — ZERO stray sizes, strict floor `11px`.
- **13 PENPOT LIBRARY TYPOGRAPHIES**:
  - **9 Official M3 UI Chrome Styles** *(strictly official M3 weights `400`/`500`)*: `Display Small (400)`, `Headline Medium (400)`, `Title Large (400)`, `Title Medium (500)`, `Body Large (400)`, `Body Medium (400)`, `Label Large (500)`, `Label Medium (500)`, `Label Small (500)`.
  - **2 Dedicated Document Heading Styles** *(bold editorial hierarchy for Markdown prose only)*: **`Doc / H1` (`28 / 36`, weight `600`)** & **`Doc / H2` (`22 / 28`, weight `600`)** — applied to ALL Markdown document H1/H2 headings in Reading & Preview views (`02A`, `02C`, `03`, `04A`, `04B`, `06A`, `06B`, `07A`, plus specimen on `01`). UI chrome titles stay strictly on official M3 weights (`400`/`500`).
  - **2 Monospace Code Styles**: `Mono/Editor 14 (400)`, `Mono/Code 13 (400)`.
- **MANDATORY LIVE PENPOT TYPOGRAPHY BINDING (`typographyRefId`)**: Every standard UI, Reading, and Document Heading text node MUST call `text.applyTypography(libTypo)` and MUST NOT subsequently overwrite `fontSize`, `fontWeight`, or `lineHeight` on the whole shape so `typographyRefId` stays 100.0% live! Code/editor/diff layers bind `Mono/Editor 14` or `Mono/Code 13` (`JetBrains Mono`) and apply `Noto Sans SC` ONLY on non-ASCII `TextRange` runs.

| Penpot Library Typography Style | Role | Size / Line-Height | Weight | Penpot Font *(App Runtime)* | Usage |
| --- | --- | --- | --- | --- | --- |
| `M3/Display Small` | `displaySmall` | `36 / 44` | **`400`** | `Noto Sans SC` | Design System hero / Onboarding display |
| `M3/Headline Medium` | `headlineMedium` | `28 / 36` | **`400`** | `Noto Sans SC` | Large UI chrome headlines & Empty/Onboarding headers |
| `M3/Title Large` | `titleLarge` | `22 / 28` | **`400`** | `Noto Sans SC` | Dialog & Modal Titles, Settings page headers |
| `M3/Title Medium` | `titleMedium` | `16 / 24` | **`500`** | `Noto Sans SC` | Top App Bar, Callout Title, Settings Card Header |
| `M3/Body Large` | `bodyLarge` | `16 / 28` | **`400`** | `Noto Sans SC` | Reading mode prose (`1.75×` CJK line-height, `max-w: 720px`) |
| `M3/Body Medium` | `bodyMedium` | `14 / 20` | **`400`** | `Noto Sans SC` | Sidebar tree rows, lists, settings descriptions, snippets |
| `M3/Label Large` | `labelLarge` | `14 / 20` | **`500`** | `Noto Sans SC` | Buttons, Document Tabs, Segmented Controls, Drawer Items |
| `M3/Label Medium` | `labelMedium` | `12 / 16` | **`500`** | `Noto Sans SC` | Badges, Chips, Nav Rail labels, Metadata, Status bar |
| `M3/Label Small` | `labelSmall` | `11 / 16` | **`500`** | `Noto Sans SC` | Eyebrows, Keycaps, Compact gutter line numbers (**FLOOR**) |
| **`Doc / H1`** *(ID `78f5fb39-9bc2-8094-8009-2c84beb4619d`)* | `docH1` | `28 / 36` | **`600`** | `Noto Sans SC` | **ALL Markdown `# 标题` (H1) in Reading & Preview views** (`02A`, `04A`, `04B`, `06B`, `07A`, `01`) |
| **`Doc / H2`** *(ID `78f5fb39-9bc2-8094-8009-2c84bf01576b`)* | `docH2` | `22 / 28` | **`600`** | `Noto Sans SC` | **ALL Markdown `## 二级标题` (H2) in Reading & Preview views** (`02A`, `02C`, `03`, `04A`, `04B`, `06A`, `06B`, `07A`, `01`) |
| `Mono/Editor 14` | `monoEditor` | `14 / 22` | **`400`** | `JetBrains Mono` *(Maple Mono NF CN)* | ALL Source Editors (`02B`, `02C`, `03`, `07B`) & DiffView (`05B`) |
| `Mono/Code 13` | `monoCode` | `13 / 20` | **`400`** | `JetBrains Mono` *(Maple Mono NF CN)* | ALL fenced code blocks, inline code, paths & hashes |

### 4.2 Official M3 Radii, State Layers, Elevation & 4-Tier Breakpoints
- **M3 Radii**: `xs: 4px`, `sm: 8px`, `md: 12px`, `lg: 16px`, `xl: 28px`, `full: 9999px`.
- **M3 State Layers**: `Hover 8%`, `Focus 10%` (+ `2px` outward `primary` ring), `Pressed 10%` (+ `0.97`/`0.95`), `Dragged 16%`, `Disabled 12%/38%`.
- **M3 Elevation**: `Level 0` (flat + 1px hairline) → `Level 5` (`12dp` modal dialogs).
- **Official M3 Breakpoints**: **Compact** `< 600dp` (Mobile `393×852`), **Medium** `600–839dp`, **Expanded** `840–1199dp` (Android Tablet Landscape `1194×834`, `06A–06C-2`), **Large** `≥ 1200dp` (Desktop `1440×900`).

---

## 5. Frozen Single Canonical Note, Search Results & Backlinks

### 5.1 Verbatim 49-Line Canonical Markdown Note (`/notes/architecture/Rust 异步运行时与零拷贝 IO 笔记.md`)
Shared 100% verbatim across `02A`, `02B`, `02C`, `03`, `04A`, `04B`, `06A`, `06B`, `07A`, `07B`. Count audit: literal **`原子写入`** appears **EXACTLY 3 times** (Lines `13`, `15`, `24` → matches `04A`/`06B`/`07D-1` `"当前笔记 3 处匹配"`!); literal **`原子`** appears **EXACTLY 5 times** (Lines `13`, `15`, `18`, `24`, `35` → matches `02B` In-Page Find **`2 / 5`** with Line `15` as the active match!).

```markdown
01  ---
02  date: 2026-12-20T09:15:00
03  last-update: 2026-12-29T21:40:12
04  tags: [rust, nsh]
05  ---
06
07  # Rust 异步运行时与零拷贝 IO 笔记
08
09  在跨端知识库中，基于 `tokio::runtime` 与 ==零拷贝缓冲区== 可显著降低延迟，详见 [NSH 渲染管线调研](/notes/architecture/NSH%20渲染管线调研.md)。
10
11  实测提示：||底层通过 io_uring 提交环避免多次 syscall||。
12
13  ## 原子写入与媒体去重
14  > [!tip]+ 性能优化建议
15  > 所有写盘统一走临时文件与原子写入，避免外部同步产生半截文件；媒体按内容哈希平铺存入 `/assets/`。
16
17  > [!warning]- 跨平台文件锁注意事项
18  > Windows 下安全软件扫描可能短暂占用目标文件，原子重命名需保留短暂重试间隔。
19
20  ```rust
21  pub async fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
22      let mut tmp = NamedTempFile::new_in(path.parent().unwrap())?;
23      tmp.write_all(data)?;
24      tmp.persist(path).map(|_| ()) // 原子写入保证写盘完整
25  }
26  ```
27  ## 延迟估算与流程管线
28
29  $$
30  T_{\text{total}} = \sum_{i=1}^{n} \left( \frac{B_i}{R_{\text{io}}} + \delta_{\text{sched}} \right)
31  $$
32
33  ```mermaid
34  flowchart LR
35      A[保存笔记] --> B[格式规范化] --> C[原子落盘]
36  ```
37
38  ![IO 环架构|center](/assets/9f3a81c4b2e07d11.avif)
39
40  ## 跨端验证清单与媒体记录
41
42  - [x] 完成 BLAKE3 16 位媒体哈希去重
43  - [/] 接入格式化保护层与中英文间距处理
44  - [ ] 验证 Android 12+ 壁纸莫奈取色
45  - [!] 验证冲突文件对比合并流程
46
47  ![原型动效演示](/assets/3d7e91a50b4c6f28.mp4)
48
49  ![架构讨论录音](/assets/8c2f41b09e12a7c3.m4a)
```

- **Mobile `07B`**: Appends Line `51  ![白板草图](/assets-tmp/c81e4a92d3f05b1a.jpg)` and soft-wraps ALL long lines (**Lines 38, 47, 49, AND 51**) onto continuation visual rows with zero right-edge clipping.
- **Split Editing (`02C` & `03`)**: Start Left Editor at exact Line `27`, typing `T_{\text{total}} = \sum_{i=1}^{n} \fr|` on Line `30` with Fuzzy Match (`nucleo-matcher`) popup (`LaTeX 补全 · 模糊匹配 4 项`: `\frac{a}{b}`, `\mathfrak{g}`, `\frown`, `\tfrac{a}{b}` highlighting `f` & `r`).

### 5.2 Frozen `SEARCH_RESULTS` Constant (Identical Across `04A`, `06B`, `07D-1`)
Query: **`原子写入`** · Filter: `目录: /notes/architecture` · Summary: **`3 篇笔记 · 7 处匹配`** (`3 + 2 + 2 = 7`):
1. `Rust 异步运行时与零拷贝 IO 笔…` *(1-line clean truncation on narrow `04A`/`06B` sidebars; full `Rust 异步运行时与零拷贝 IO 笔记.md` on wide `07D-1`)* · badge **`3`** · `/notes/architecture`
   - Verbatim snippet: `## [原子写入]与媒体去重 · 所有写盘统一走临时文件与[原子写入]，避免外部同步产生半截文件…`
2. `Syncthing 同步策略.md` · badge **`2`** · `/notes/architecture`
   - Verbatim snippet: `所有笔记保存均经由[原子写入]保护，避免外部同步读取到未落盘的半截文件…`
3. `2026-Q4 架构演进.md` · badge **`2`** · `/notes/architecture`
   - Verbatim snippet: `保存链路经格式化保护层后走[原子写入]，全程保持纯文件便携与本地索引一致…`

*(In `04A` & `06B` right-hand Reading Pane, ALL 3 literal occurrences of `原子写入` — Line 13 H2, Line 15 Callout, Line 24 Code comment — are highlighted with an M3 match pill matching `"当前笔记 3 处匹配"`!)*

### 5.3 Frozen `BACKLINKS` Constant (Identical Across `02A` & `07D-2`, Clean Rendered Link Text — NO `[...]`!)
1. **`NSH 渲染管线调研.md`** (`/notes/architecture/NSH 渲染管线调研.md` · `第 18 行`):
   `单线程 UI 与后台异步任务的零拷贝传递细节，详见 ` + **primary-colored `Rust 异步运行时与零拷贝 IO 笔记`** + `。`
2. **`Syncthing 同步策略.md`** (`/notes/architecture/Syncthing 同步策略.md` · `第 24 行`):
   `为防止半截写盘，所有保存流程均复用 ` + **primary-colored `Rust 异步运行时与零拷贝 IO 笔记`** + ` 中的 atomic_write。`
3. **`2026-Q4 架构演进.md`** (`/notes/architecture/2026-Q4 架构演进.md` · `第 41 行`):
   `移动端 /assets-tmp/ 队列与 BLAKE3 去重基线参见 ` + **primary-colored `Rust 异步运行时与零拷贝 IO 笔记`** + `。`

---

## 6. Penpot Multi-Page Structure, Library Assets & 28-Board Canvas Grid

### 6.1 Multi-Page Structure & Real Penpot Library (Verified v4.2 Build)
- **Page 1 (`af0d4999-2a12-80e9-8009-2bbe2be6ac0b`)**: All **28 boards** on a verified zero-overlap 7-row grid (`overlaps: []`, `page1MasterComponentsCount: 0`).
- **Page 2 (`Components`)**: **18 cleanly named Reusable Main Components** (`doubledComps: []`), instantiated on EVERY board (`zeroCompBoards: []`).
- **Library Colors (`170` colors)**: Full `Lava Light/Dark`, full `Moss Light/Dark`, HCT-harmonized Callouts, isolated `Catppuccin Latte/Frappé` (**`100.0%`** fill binding across all `27/27` product screens `02A–07G` including `06C-1`, `06C-2`, and `07G`, `lowColorBoards: []`).
- **Library Typographies (`13/13` = `9` Official M3 + `2` Doc Headings + `2` Mono)**: Official M3 UI weights (`400`/`500`), dedicated bold Markdown prose headings (`Doc / H1` `78f5fb39-9bc2-8094-8009-2c84beb4619d`, `Doc / H2` `78f5fb39-9bc2-8094-8009-2c84bf01576b`), and `JetBrains Mono` (`400`), **live-bound via `applyTypography` with `typographyRefId` preserved at `100.0%`** across ALL text nodes (`100%` exact match on all 5 updated/new v4.2 boards, `0` UI-chrome weight-600, `strayFontSizes: []`, `codeEditorViolations: []`, `unboundTypoCount: 0`).
- **Design Tokens, Touch Targets & Prototype**: `6` Token Sets / `4` Token Themes (`Lava Light`, `Lava Dark`, `Moss Light`, `Moss Dark`); `3` named Flows · **`80`** wired click interactions (`0` broken); verified Android `≥ 48dp` targets on `07E` (`MobileSwitchVaultBtn` `48dp`, `VaultRow_AppearanceMode` `54dp`, `VaultRow_MonetSeed` `62dp`) and `07G` (Back `48×48dp`, Segmented `48dp`, 4 Seed cards `158×68dp`, HEX input `48dp`, `从图片提色…` `48dp`); `0` occurrences of `"统一一"`; `04B` verified clearances (`row→menu 4px`, `menu→pop 12px`, `pop→footer 22px`); `bannedStringsFound: []`.

### 6.2 Master 28-Board Canvas Grid (`Page 1`, Zero Overlaps Verified)

| Row | Section Banner (`x, y`) | Board Name | Penpot Shape ID | `x` | `y` | `w` | `h` | Theme / M3 Class |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| **1** | `01 · DESIGN SYSTEM, M3 TOKENS & LIBRARY` (`0, 64`) | `01 · Design System & Tokens` | `78f5fb39-9bc2-8094-8009-2bfdc9bde966` | `0` | `120` | `2640` | `1900` | Light+Dark Spec |
| **2** | `02 · DESKTOP CORE WORKSPACE (1440 × 900 · LARGE)` (`0, 2180`) | `02A · Desktop — Reading Mode (Light)` | `78f5fb39-9bc2-8094-8009-2bfe51f11407` | `0` | `2240` | `1440` | `900` | Light Lava + Latte |
| **2** | — | `02B · Desktop — Source Edit Mode (Light)` | `78f5fb39-9bc2-8094-8009-2bfe860028f0` | `1560` | `2240` | `1440` | `900` | Light Lava + Latte |
| **2** | — | `02C · Desktop — Split Mode & LSP (Light)` | `78f5fb39-9bc2-8094-8009-2bfeaf11d328` | `3120` | `2240` | `1440` | `900` | Light Lava + Latte |
| **2** | — | `03 · Desktop — Split Mode & LSP (Dark)` | `78f5fb39-9bc2-8094-8009-2bfed1760e87` | `4680` | `2240` | `1440` | `900` | Dark Lava + Frappé |
| **3** | `03 · DESKTOP SEARCH, FILE OPS & STATES (1440 × 900)` (`0, 3300`) | `04A · Desktop — Full-Text Search & Tab Overflow` | `78f5fb39-9bc2-8094-8009-2bfefe4d812c` | `0` | `3360` | `1440` | `900` | Light Lava |
| **3** | — | `04B · Desktop — File Context Menu & Media Queue` | `78f5fb39-9bc2-8094-8009-2bff3828e062` | `1560` | `3360` | `1440` | `900` | Light Lava |
| **3** | — | `04C · Desktop — Onboarding, Empty & Loading States` | `78f5fb39-9bc2-8094-8009-2bff6b9b6ca0` | `3120` | `3360` | `1440` | `900` | Light Lava (2×2) |
| **4** | `04 · DESKTOP OVERLAYS & WORKFLOWS` (`0, 4420`) | `05A · Overlay — Command Palette (F1)` | `78f5fb39-9bc2-8094-8009-2bff958fc9bb` | `0` | `4480` | `1024` | `720` | Light Modal |
| **4** | — | `05B · Overlay — Syncthing Conflict DiffView` | `78f5fb39-9bc2-8094-8009-2bffc3adb707` | `1144` | `4480` | `1200` | `760` | Light Modal |
| **4** | — | `05C · Overlay — Image Lightbox Viewer` | `78f5fb39-9bc2-8094-8009-2bffd112cb7b` | `2464` | `4480` | `1120` | `720` | Dark Scrim Stage |
| **5** | `05 · DESKTOP SETTINGS (5 SINGLE-PURPOSE PAGES · VAULT VS DEVICE)` (`0, 5400`) | `05D-1 · Settings — Appearance & Monet Themes` | `78f5fb39-9bc2-8094-8009-2bfffde93fd9` | `0` | `5460` | `1080` | `760` | Light Modal (Vault) |
| **5** | — | `05D-2 · Settings — Editor, Typography & Formatting` | `78f5fb39-9bc2-8094-8009-2c0008065e32` | `1200` | `5460` | `1080` | `760` | Light Modal (Vault) |
| **5** | — | `05D-3 · Settings — Media Compression & Orphan Cleanup` | `78f5fb39-9bc2-8094-8009-2c002cb548e5` | `2400` | `5460` | `1080` | `760` | Light Modal (Vault) |
| **5** | — | `05D-4 · Settings — Vault, Ignore Rules & Frontmatter` | `78f5fb39-9bc2-8094-8009-2c00578fe731` | `3600` | `5460` | `1080` | `760` | Light Modal (Vault) |
| **5** | — | `05D-5 · Settings — Local Tools & Font Cache (Device)` | `78f5fb39-9bc2-8094-8009-2c0060c6e03e` | `4800` | `5460` | `1080` | `760` | Light Modal (Device) |
| **6** | `06 · TABLET ANDROID EXPANDED LANDSCAPE (1194 × 834)` (`0, 6380`) | `06A · Tablet — Expanded Reading (Light)` | `78f5fb39-9bc2-8094-8009-2c008cc2b24d` | `0` | `6440` | `1194` | `834` | Light Lava (48dp) |
| **6** | — | `06B · Tablet — Expanded Full-Text Search (Light)` | `78f5fb39-9bc2-8094-8009-2c00b48197b0` | `1314` | `6440` | `1194` | `834` | Light Lava (48dp) |
| **6** | — | `06C-1 · Tablet — Settings (Android Device)` | `78f5fb39-9bc2-8094-8009-2c70d831eb45` | `2628` | `6440` | `1194` | `834` | Light Lava (Device) |
| **6** | — | `06C-2 · Tablet — Settings (Vault .lava.json)` | `78f5fb39-9bc2-8094-8009-2c8a39e3f1f9` | `3942` | `6440` | `1194` | `834` | Light Lava (Vault) |
| **7** | `07 · MOBILE ANDROID (393 × 852 · UNIFIED MOSS #3D6A4E)` (`0, 7434`) | `07A · Mobile — Reading Mode (Light · Wallpaper Monet)` | `78f5fb39-9bc2-8094-8009-2c00ee417dcf` | `0` | `7494` | `393` | `852` | Light Moss + Latte |
| **7** | — | `07B · Mobile — Source Editor & Toolbar (Dark · Wallpaper Monet)` | `78f5fb39-9bc2-8094-8009-2c00f7509cfb` | `493` | `7494` | `393` | `852` | Dark Moss + Frappé |
| **7** | — | `07C · Mobile — Navigation Drawer (Folder Tree)` | `78f5fb39-9bc2-8094-8009-2c012f027909` | `986` | `7494` | `393` | `852` | Light Moss Drawer |
| **7** | — | `07D-1 · Mobile — Full-Text Search` | `78f5fb39-9bc2-8094-8009-2c0158f9a5a0` | `1479` | `7494` | `393` | `852` | Light Moss |
| **7** | — | `07D-2 · Mobile — Backlinks` | `78f5fb39-9bc2-8094-8009-2c0161813681` | `1972` | `7494` | `393` | `852` | Light Moss |
| **7** | — | `07E · Mobile — Settings (Vault vs Device)` | `78f5fb39-9bc2-8094-8009-2c0199958370` | `2465` | `7494` | `393` | `852` | Light Moss |
| **7** | — | `07F · Mobile — First-Launch & Storage Permission` | `78f5fb39-9bc2-8094-8009-2c019fd412e7` | `2958` | `7494` | `393` | `852` | Light Moss |
| **7** | — | `07G · Mobile — Appearance & Monet Seed (Vault .lava.json)` | `78f5fb39-9bc2-8094-8009-2c95d6cc0693` | `3451` | `7494` | `393` | `852` | Light Moss (Vault) |

---

## 7. Key v4.3 Board Specifications & Polish Contracts

- **`01 · Design System & Tokens`**: `13` Library Typography specimens (`9` official M3 UI styles `400`/`500`, **`Doc / H1` `28/36` `600` & `Doc / H2` `22/28` `600`** for Markdown headings, `2` Mono `400`); `- [-]` strikethrough strictly on `已取消任务` leaving explanatory note `"删除线仅作用于任务文本"` cleanly un-struck; unified `3 项待压缩` chip.
- **`02A · Desktop Reading`**: Verbatim canonical note (`Doc / H1` & `Doc / H2` weight `600`, `NSH 渲染管线调研。` zero space before `。`), symmetric LaTeX (`n` centered directly above `Σ`, `sched` snug right next to `δ`), frozen `BACKLINKS` (§5.3, no `[...]` brackets), `3 项待压缩`; **File Tree (`STEP = 20px`)** aligns every folder's icon (`notes` `x=92`, `architecture`/`journal`/`reading` `x=112`) pixel-for-pixel with its direct child files' icons (`x=112`) and direct child subfolders' chevrons (`x=92`); **Document Outline** uses a `16px` vector list icon + `TitleMedium` (`16px 500`) `文档大纲` header + `1px` `outlineVariant` bottom divider, `M3/Label Large` (`14px 500`) active H1 (`x=1196`), and full `+20px` indented `M3/Body Medium` (`14px 400`, `onSurfaceVariant`) H2 rows (`x=1216`, zero half-indent).
- **`02B · Desktop Source Edit`**: Unified `STEP = 20px` folder/child icon-aligned file tree matching `02A`; soft-wrapped Line 09; In-Page Find `原子` (`2 / 5`) highlighting **Line 15** as the **Active Match** (strong `#FFDBD0` primaryContainer fill + `1.5px #9C3B1A` border) vs Lines 13, 18, 24 with soft `#F5E1A7` tertiaryContainer fill; exact measured glyph bounds on Line 24 `// 原子` (zero leading space, zero cut `子`); Line 13 caret cleanly between `子` and `写` (never overlapping `写`); `3 项待压缩`.
- **`02C` & `03` Split Modes**: Exact Line 27 sync, `\fr|` caret cleanly after `r`, Fuzzy Match (`模糊匹配 · 4 项`) highlighting `f`/`r`, `Doc / H2` (`600`) in Preview pane, Video above Audio.
- **`04A` Desktop Search & Overflow**: Frozen `SEARCH_RESULTS` (§5.2) with clean 1-line truncated title `Rust 异步运行时与零拷贝 IO 笔…`; right-hand Reading Pane uses `Doc / H1` & `Doc / H2` (`600`), highlights all **3** literal occurrences of `原子写入` (Lines 13, 15, 24); symmetric LaTeX.
- **`04B` Context Menu & Media Queue**: Unified `STEP = 20px` folder/child icon-aligned file tree matching `02A`;
  - **Context Menu Target Highlight & Non-Overlapping Anchor (#1)**: Highlight `"NSH 渲染管线调研.md"` tree row with explicit selected/context-target M3 fill (`surfaceContainerHigh` + subtle `outlineVariant` border) and anchor the right-click context menu cleanly **below** that row (`y = rowBottom + 4px`, zero overlap over the row text).
  - **Media Queue Popover Clearance (#2)**: Position the `assets-tmp` pending queue popover cleanly **above** the `"临时媒体队列 /assets-tmp/"` sidebar footer header (`bottom <= footerHeaderTop - 8px`) with zero half-clipped text peeking out below.
  - Rich canonical Reading Pane (`Doc / H1` & `Doc / H2` `600`, `NSH 渲染管线调研。`, symmetric LaTeX), coherent `ffmpeg` missing banner (`选择路径…` → `05D-5`), 3-item `assets-tmp` queue (`c81e4a92d3f05b1a.jpg` 68%, `7a4b9e21f0c38d65.mov` waiting `ffmpeg`, `e5b02c81a49f3d12.png` decode error + retry).
- **`04C` Desktop Onboarding, Empty & Loading States**: Card 1 (`1 · 首次启动引导`) displays **ZERO appearance/color picker** (since vault color comes from `.lava.json` once a vault is opened) and **ONLY the single centered Filled Primary CTA `打开知识库`** (removing unused secondary buttons before any vault is open); Card 2 (`2 · 空知识库状态`) keeps `新建笔记` + `打开所在目录` once a vault is open.
- **`05A` Command Palette (`F1`)**: Filtered on `> 格式化` (`匹配 7 条格式化命令`): `格式化当前文档` (`Shift+Alt+F`), Row 2 `切换「段落换行策略」` (matching `05D-2`), `中英文与数字自动加空格` (`Ctrl+Alt+S`), `修正中文全角与半角标点`, `格式化选中表格`, `切换「保存时自动格式化」`, and `打开格式化与排版设置` (`Ctrl+,`).
- **`05B` Syncthing Conflict DiffView** *(OS-path-agnostic for Desktop & Tablet reuse via `previous-screen`!)*:
  - **Strict Standard Diff Semantics**: Left pane (`本地版本`) uses ONLY `-` / Red (`#FDECEB`/`#8C1D18`); Right pane (`冲突副本`) uses ONLY `+` / Green (`#E6F4EA`/`#15572E`).
  - **Exact Verified Line Math**:
    - Context `12 / 12`: `## 写盘与外部同步协作`
    - Hunk #1 (`✓ 已采纳远端`, Left 2 lines `13–14` + hatched spacer ↔ Right 3 lines `13–15`): `tmp.write_all(normalized.as_bytes())?;` / `tmp.persist_with_retry(path, 3)?;` / `// Windows 文件锁重试 3 次 (50ms)`
    - Context `15 / 16`: `临时媒体统一暂存至 /assets-tmp/ 目录。`
    - Context `27 / 28`: `## 媒体哈希去重策略`
    - Hunk #2 (`✓ 已保留本地`, Left `28` Red ↔ Right `29` Green): Left `使用 BLAKE3 前 16 位十六进制字符平铺存入 /assets/。` vs Right `使用 SHA-256 前 12 位存入 /assets/。`
    - Context `29 / 30`: `保留失败转码原文件并在队列中提供重试入口。`
    - **Merged Result Preview**: Exact post-Hunk-1 line numbers **`13`–`15`** (Right Hunk #1) and **`29`** (Left Hunk #2)!
- **`05C` Image Lightbox Viewer**: Displays the **EXACT Light diagram card (`#FFFBF8` background, `SQ Ring → Kernel IO → CQ Ring`)** from `02A` over the dark scrim (zero dark-mode inversion of raster image!), `47%` matching `适应窗口`, `1 / 1` with disabled prev/next arrows, OS-path-agnostic for Desktop & Tablet reuse via `previous-screen`.
- **`05D-1..05D-5` Desktop Settings (Full 5×5 Left-Nav Mesh + Direct Close to `02A`)**:
  - **`05D-1`**: Vault `.lava.json` Appearance with unified option order & selection **`跟随系统` [SELECTED] | `浅色` | `深色`**; all **4 Monet Seed presets** (`熔岩赤陶 #C4532D`, `松林苔青 #3D6A4E`, `群青墨蓝 #3F5AA9`, `暮紫靛青 #7B4B94`) + `#C4532D` Custom HEX input + `从图片提色…`; 17 isolated Code Highlight Themes.
  - **`05D-2`**: Interactive M3 Steppers (`−  16 px  +`, `−  14 px  +`, `−  1.75 ×  +`), M3 Slider (`720 px` with track/thumb/`640–960px`), **`段落换行策略` Segmented Selector (`保持原样` | `自动折行` | `不折行`)**, `保存时自动格式化`, independent `中英文与数字自动加空格`, `修正中文全角与半角标点` (helper typo fixed: **`"统一中文语境下的全角逗号与句号"`**), URL/Table & LSP toggles.
  - `05D-3`: Vault `.lava.json` ONLY — Static AVIF/WebP, Animated WebP, Video H.264/CRF/AAC preset, Audio M4A/Opus preset, Orphan Cleanup (`3 项 · 2.4 MB`).
  - **`05D-4`**: Locked built-in ignore chips (`.stfolder`, `.stversions`, `.lava.json`, `.git`, `.obsidian` with lock icon and **NO `×`**) vs removable user custom chips (`drafts/ ×`, `node_modules ×`), vault dir `~/Documents/Notes` + `切换/新建知识库…`, Frontmatter rules.
  - **`05D-5`**: **Coherent with `04B`'s missing `ffmpeg` state!** Displays amber status pill `未检测到系统 PATH 中的 ffmpeg`, empty path input (`未配置，请选择本机 ffmpeg 可执行文件`), Filled Primary button **`手动选择路径…`**, plus `Maple Mono NF CN` download/cache and `~/.cache/lava/index/vault-notes.index`.
- **`06A`, `06B`, `06C-1`, `06C-2` Tablet Android Expanded Landscape (`1194×834`)**:
  - **Unified Tablet Shell Parity (#5, #7)**: ALL 4 Tablet boards share identical Android Tablet Status Bar (`28dp`, **including the Wi-Fi icon beside battery**) and identical top-left rail **Pencil (`edit`)** FAB (never `+`). Tabs on `06A` & `06B` use clean **icon-less tabs** (NO file icon on `NSH 渲染管线调研.md ×`, NO dirty dot, matching Desktop `02A` 100%).
  - **`06A` Reading (#6, #7, #9)**: Clean icon-less multi-tab bar (`Rust 异步运行时… ×` | `NSH 渲染管线调研.md ×` | `+`, saved state matching `128 篇笔记 · 已保存`); **directory tree matches Desktop `02A` & Mobile `07C`** (`notes/` → indented `architecture/`, `journal/`, `reading/` + root `assets/ [42]` — **`assets-tmp` folder removed from tree**, appearing exclusively in the dedicated bottom `3 项待压缩` badge); `Doc / H2` (`600`) in lower canonical half (AVIF + 4 tasks + Video + Audio).
  - **`06B` Full-Text Search (#7, #9)**: Clean icon-less multi-tab bar (saved state, no dirty dot); frozen `SEARCH_RESULTS` (§5.2, 1-line clean title `Rust 异步运行时与零拷贝 IO 笔…`); right-hand Reading Pane uses `Doc / H1` & `Doc / H2` (`600`), highlights all **3** occurrences of `原子写入` + symmetric LaTeX + `NSH 渲染管线调研。`.
  - **`06C-1 · Tablet — Settings (Android Device)` (`x: 2628, y: 6440`)**: Identical Tablet shell (Wi-Fi status bar + Pencil FAB); Left nav contains ONLY **2 clean, 100%-wired top-level tabs** (`本机设备与权限` [active] / `知识库共享设置 (.lava.json)` [wired → `06C-2`], ZERO dead links!); Right pane holds ONLY Android device settings: Storage path `/storage/emulated/0/Documents/Notes` + `MANAGE_EXTERNAL_STORAGE`, `跟随系统壁纸动态莫奈取色` switch (helper: `"关闭后将回落使用 .lava.json 中的默认莫奈种子色"`), **`源码编辑器字体` (`Maple Mono NF CN · 已缓存至本机 (18 MB)`)** card matching `07E` & `05D-5`, and `临时媒体队列 (3 项待压缩)` card; Close `×` → `06A`.
  - **`06C-2 · Tablet — Settings (Vault .lava.json)` (`x: 3942, y: 6440`)**: Identical Tablet shell (Wi-Fi status bar + Pencil FAB); Left nav active on `知识库共享设置 (.lava.json)` (`本机设备与权限` wired → `06C-1`); Right pane holds Vault `.lava.json` controls: **深浅外观模式 (`跟随系统` [SELECTED] | `浅色` | `深色`)**, all **4 Monet Seed presets** (`熔岩赤陶 #C4532D`, `松林苔青 #3D6A4E`, `群青墨蓝 #3F5AA9`, `暮紫靛青 #7B4B94`, 标注「关闭「跟随壁纸取色」时生效」) + **`#C4532D` Custom HEX input** + **`从图片提色…`**, **浅色/深色代码高亮 (`Catppuccin Latte / Frappé`)**, **排版与格式化开关**, and **媒体转码策略 (`图片 AVIF Q82` · `视频 H.264 CRF23` · `音频 M4A 128k`, matching `05D-3` 100%)**; Close `×` → `06A`.
- **`07A–07G` Mobile Android (`393×852`, Unified Forest Moss `#3D6A4E`)**:
  - `07A`: Verbatim canonical note (`Doc / H1` & `Doc / H2` `600`, `NSH 渲染管线调研。`, 5-line `JetBrains Mono` Rust block w/ scroll bar, symmetric LaTeX, Cyan-Teal `[!tip]+`).
  - **`07B`**: Soft-wraps ALL long lines (**Lines 38, 47, 49, AND 51**) onto continuation visual rows with zero right-edge clipping; **pure Material Symbols vector SVG Quick Toolbar** (Undo, Redo, Heading, Bold, Code, Link, Checkbox, Quote, Formula, Attach Media, Indent — ZERO text placeholders!).
  - **`07C` Drawer**: Dedicated to Folder Tree (NO `搜索 / 反链` segmented tabs! NO `assets-tmp` folder row); clean navigation list items below tree (`全文搜索 ›` → `07D-1`, `反向链接 (3) ›` → `07D-2`, `设置 ›` → `07E`), unified `3 项待压缩`, Android path `/storage/emulated/0/Documents/Notes`.
  - `07D-1` Search: Frozen `SEARCH_RESULTS` (§5.2, all 3 notes `3+2+2=7`, literal `原子写入` highlights).
  - `07D-2` Backlinks: Frozen `BACKLINKS` (§5.3, primary-colored rendered links, NO `[...]` brackets).
  - **`07E` Mobile Settings (Android `≥ 48dp` Touch Targets)**: Accurate Syncthing copy (`直接读写共享目录，可与 Syncthing 等外部工具协作`), unified `3 项待压缩`, `Maple Mono NF CN · 已缓存至本机 (18 MB)`, Android vault path `/storage/emulated/0/Documents/Notes` & `跟随系统壁纸动态莫奈取色` under Device section; inside the bottom **`知识库设置（写入 .lava.json）`** card, replaces cramped inline pills/circles with **two roomy `≥ 52dp`-tall M3 list rows** (`深浅外观模式 · 跟随系统 ›` and `默认莫奈种子色 · 熔岩赤陶 #C4532D ›`), both navigating to **`07G`**, alongside code highlight & formatting preferences.
  - `07F`: Android onboarding & `MANAGE_EXTERNAL_STORAGE` denied guidance (`/storage/emulated/0/Documents/Notes`).
  - **`07G · Mobile — Appearance & Monet Seed (Vault .lava.json)` (`x: 3451, y: 7494, 393×852`)** **[NEW v4.2]**: Dedicated touch-friendly Vault appearance sub-page (`←` returns to `07E`) with **`48dp`-tall** full-width segmented `深浅外观模式` (`跟随系统` [SELECTED] | `浅色` | `深色`), **`≥ 60dp`-tall 2×2 grid** for all 4 Monet Seed presets (`熔岩赤陶 #C4532D`, `松林苔青 #3D6A4E`, `群青墨蓝 #3F5AA9`, `暮紫靛青 #7B4B94`), **`48dp`-tall** `#C4532D` Custom HEX input, and **`48dp`-tall** `从图片提色…` button (`QuantizerCelebi`).

---

## 8. Complete Penpot Prototype Interaction Map (3 Flows · 80 Exact Click Interactions)

Every single wired Penpot click interaction across **3 named flows** (`Desktop Workspace Flow`, `Tablet Expanded Flow`, `Mobile Android Flow`) is listed 1-to-1 below (prose count = **80**, table rows = **80**). Shared OS-agnostic overlays (`05A`, `05B`, `05C`) close via **`previous-screen`**; Desktop Settings `05D-1..05D-5` implement a full **5×5 sidebar mesh (`20` cross-links)** and close directly to **`02A`**; Tablet Settings **`06C-1` ↔ `06C-2`** have 100%-wired 2-tab switching and both close directly to **`06A`**; Mobile Settings **`07E`** opens **`07G`** from both Vault appearance rows and returns via `←`.

| # | Flow | Source Board | Trigger Element | Action / Target Board | Animation |
| --- | --- | --- | --- | --- | --- |
| 1 | Desktop | `02A · Desktop Reading (Light)` | Segmented `编辑` | `navigate-to` → `02B · Desktop Source Edit (Light)` | Dissolve `180ms` |
| 2 | Desktop | `02A · Desktop Reading (Light)` | Segmented `分屏` | `navigate-to` → `02C · Desktop Split (Light)` | Dissolve `180ms` |
| 3 | Desktop | `02B · Desktop Source Edit (Light)` | Segmented `阅读` | `navigate-to` → `02A · Desktop Reading (Light)` | Dissolve `180ms` |
| 4 | Desktop | `02B · Desktop Source Edit (Light)` | Segmented `分屏` | `navigate-to` → `02C · Desktop Split (Light)` | Dissolve `180ms` |
| 5 | Desktop | `02C · Desktop Split (Light)` | Segmented `阅读` | `navigate-to` → `02A · Desktop Reading (Light)` | Dissolve `180ms` |
| 6 | Desktop | `02C · Desktop Split (Light)` | Segmented `编辑` | `navigate-to` → `02B · Desktop Source Edit (Light)` | Dissolve `180ms` |
| 7 | Desktop | `02C · Desktop Split (Light)` | Top bar Theme Toggle (`🌙`) | `navigate-to` → `03 · Desktop Split (Dark)` | Dissolve `200ms` |
| 8 | Desktop | `03 · Desktop Split (Dark)` | Top bar Theme Toggle (`☀`) | `navigate-to` → `02C · Desktop Split (Light)` | Dissolve `200ms` |
| 9 | Desktop | `02A · Desktop Reading (Light)` | Left Rail `搜索` | `navigate-to` → `04A · Desktop Search & Overflow` | Dissolve `160ms` |
| 10 | Desktop | `04A · Desktop Search & Overflow` | Left Rail `文件` | `navigate-to` → `02A · Desktop Reading (Light)` | Dissolve `160ms` |
| 11 | Desktop | `02A · Desktop Reading (Light)` | Tree `3 项待压缩` badge | `navigate-to` → `04B · Desktop Context & Queue` | Dissolve `180ms` |
| 12 | Desktop | `04B · Desktop Context & Queue` | Main workspace dismiss | `navigate-to` → `02A · Desktop Reading (Light)` | Dissolve `160ms` |
| 13 | Desktop | `04B · Desktop Context & Queue` | Banner `[选择路径…]` | `navigate-to` → `05D-5 · Settings Local Tools` | Dissolve `180ms` |
| 14 | Desktop | `02A · Desktop Reading (Light)` | Top bar Quick Switcher (`F1`) | `navigate-to` → `05A · Overlay Command Palette` | Dissolve `180ms` |
| 15 | Desktop | `05A · Overlay Command Palette` | `Esc` keycap | **`previous-screen`** | Dissolve `150ms` |
| 16 | Desktop | `05A · Overlay Command Palette` | Backdrop scrim | **`previous-screen`** | Dissolve `150ms` |
| 17 | Desktop | `02A · Desktop Reading (Light)` | Top bar `1 个冲突文件` pill | `navigate-to` → `05B · Overlay Conflict DiffView` | Dissolve `200ms` |
| 18 | Desktop | `02A · Desktop Reading (Light)` | Tree `冲突` badge | `navigate-to` → `05B · Overlay Conflict DiffView` | Dissolve `200ms` |
| 19 | Desktop | `05B · Overlay Conflict DiffView` | `保存合并结果` button | **`previous-screen`** | Dissolve `180ms` |
| 20 | Desktop | `05B · Overlay Conflict DiffView` | Close `×` | **`previous-screen`** | Dissolve `160ms` |
| 21 | Desktop | `02A · Desktop Reading (Light)` | AVIF caption `放大查看` | `navigate-to` → `05C · Overlay Image Lightbox` | Dissolve `200ms` |
| 22 | Desktop | `05C · Overlay Image Lightbox` | Top bar `关闭 Esc` | **`previous-screen`** | Dissolve `160ms` |
| 23 | Desktop | `02A · Desktop Reading (Light)` | Left Rail `设置` gear | `navigate-to` → `05D-1 · Settings Appearance` | Dissolve `200ms` |
| 24 | Desktop | `05D-1 · Settings Appearance` | Nav `编辑器、排版与格式化` | `navigate-to` → `05D-2 · Settings Editor` | Dissolve `140ms` |
| 25 | Desktop | `05D-1 · Settings Appearance` | Nav `媒体压缩与孤立附件` | `navigate-to` → `05D-3 · Settings Media` | Dissolve `140ms` |
| 26 | Desktop | `05D-1 · Settings Appearance` | Nav `知识库与 Frontmatter` | `navigate-to` → `05D-4 · Settings Vault` | Dissolve `140ms` |
| 27 | Desktop | `05D-1 · Settings Appearance` | Nav `本机工具与字体缓存` | `navigate-to` → `05D-5 · Settings Local Tools` | Dissolve `140ms` |
| 28 | Desktop | `05D-2 · Settings Editor` | Nav `外观与莫奈主题` | `navigate-to` → `05D-1 · Settings Appearance` | Dissolve `140ms` |
| 29 | Desktop | `05D-2 · Settings Editor` | Nav `媒体压缩与孤立附件` | `navigate-to` → `05D-3 · Settings Media` | Dissolve `140ms` |
| 30 | Desktop | `05D-2 · Settings Editor` | Nav `知识库与 Frontmatter` | `navigate-to` → `05D-4 · Settings Vault` | Dissolve `140ms` |
| 31 | Desktop | `05D-2 · Settings Editor` | Nav `本机工具与字体缓存` | `navigate-to` → `05D-5 · Settings Local Tools` | Dissolve `140ms` |
| 32 | Desktop | `05D-3 · Settings Media` | Nav `外观与莫奈主题` | `navigate-to` → `05D-1 · Settings Appearance` | Dissolve `140ms` |
| 33 | Desktop | `05D-3 · Settings Media` | Nav `编辑器、排版与格式化` | `navigate-to` → `05D-2 · Settings Editor` | Dissolve `140ms` |
| 34 | Desktop | `05D-3 · Settings Media` | Nav `知识库与 Frontmatter` | `navigate-to` → `05D-4 · Settings Vault` | Dissolve `140ms` |
| 35 | Desktop | `05D-3 · Settings Media` | Nav `本机工具与字体缓存` | `navigate-to` → `05D-5 · Settings Local Tools` | Dissolve `140ms` |
| 36 | Desktop | `05D-4 · Settings Vault` | Nav `外观与莫奈主题` | `navigate-to` → `05D-1 · Settings Appearance` | Dissolve `140ms` |
| 37 | Desktop | `05D-4 · Settings Vault` | Nav `编辑器、排版与格式化` | `navigate-to` → `05D-2 · Settings Editor` | Dissolve `140ms` |
| 38 | Desktop | `05D-4 · Settings Vault` | Nav `媒体压缩与孤立附件` | `navigate-to` → `05D-3 · Settings Media` | Dissolve `140ms` |
| 39 | Desktop | `05D-4 · Settings Vault` | Nav `本机工具与字体缓存` | `navigate-to` → `05D-5 · Settings Local Tools` | Dissolve `140ms` |
| 40 | Desktop | `05D-5 · Settings Local Tools` | Nav `外观与莫奈主题` | `navigate-to` → `05D-1 · Settings Appearance` | Dissolve `140ms` |
| 41 | Desktop | `05D-5 · Settings Local Tools` | Nav `编辑器、排版与格式化` | `navigate-to` → `05D-2 · Settings Editor` | Dissolve `140ms` |
| 42 | Desktop | `05D-5 · Settings Local Tools` | Nav `媒体压缩与孤立附件` | `navigate-to` → `05D-3 · Settings Media` | Dissolve `140ms` |
| 43 | Desktop | `05D-5 · Settings Local Tools` | Nav `知识库与 Frontmatter` | `navigate-to` → `05D-4 · Settings Vault` | Dissolve `140ms` |
| 44 | Desktop | `05D-1 · Settings Appearance` | Close `×` | `navigate-to` → **`02A · Desktop Reading (Light)`** | Dissolve `160ms` |
| 45 | Desktop | `05D-2 · Settings Editor` | Close `×` | `navigate-to` → **`02A · Desktop Reading (Light)`** | Dissolve `160ms` |
| 46 | Desktop | `05D-3 · Settings Media` | Close `×` | `navigate-to` → **`02A · Desktop Reading (Light)`** | Dissolve `160ms` |
| 47 | Desktop | `05D-4 · Settings Vault` | Close `×` | `navigate-to` → **`02A · Desktop Reading (Light)`** | Dissolve `160ms` |
| 48 | Desktop | `05D-5 · Settings Local Tools` | Close `×` | `navigate-to` → **`02A · Desktop Reading (Light)`** | Dissolve `160ms` |
| 49 | Desktop | `05D-4 · Settings Vault` | `切换/新建知识库…` button | `navigate-to` → `04C · Desktop Onboarding & States` | Dissolve `180ms` |
| 50 | Desktop | `04C · Desktop Onboarding & States` | `打开知识库` CTA | `navigate-to` → `02A · Desktop Reading (Light)` | Dissolve `200ms` |
| 51 | Desktop | `04C · Desktop Onboarding & States` | `新建笔记` CTA | `navigate-to` → `02A · Desktop Reading (Light)` | Dissolve `200ms` |
| 52 | Tablet | `06A · Tablet Expanded Reading` | Left Rail `搜索` | `navigate-to` → `06B · Tablet Full-Text Search` | Dissolve `160ms` |
| 53 | Tablet | `06B · Tablet Full-Text Search` | Left Rail `文件` | `navigate-to` → `06A · Tablet Expanded Reading` | Dissolve `160ms` |
| 54 | Tablet | `06A · Tablet Expanded Reading` | Tree `冲突` badge | `navigate-to` → `05B · Overlay Conflict DiffView` | Dissolve `200ms` |
| 55 | Tablet | `06A · Tablet Expanded Reading` | AVIF caption `放大查看` | `navigate-to` → `05C · Overlay Image Lightbox` | Dissolve `200ms` |
| 56 | Tablet | `06A · Tablet Expanded Reading` | Left Rail `设置` gear | `navigate-to` → **`06C-1 · Tablet Settings (Android Device)`** | Dissolve `200ms` |
| 57 | Tablet | `06B · Tablet Full-Text Search` | Left Rail `设置` gear | `navigate-to` → **`06C-1 · Tablet Settings (Android Device)`** | Dissolve `200ms` |
| 58 | Tablet | `06C-1 · Tablet Settings (Android Device)` | Nav `知识库共享设置 (.lava.json)` | `navigate-to` → **`06C-2 · Tablet Settings (Vault .lava.json)`** | Dissolve `140ms` |
| 59 | Tablet | `06C-2 · Tablet Settings (Vault .lava.json)` | Nav `本机设备与权限` | `navigate-to` → **`06C-1 · Tablet Settings (Android Device)`** | Dissolve `140ms` |
| 60 | Tablet | `06C-1 · Tablet Settings (Android Device)` | Close `×` | `navigate-to` → **`06A · Tablet Expanded Reading`** | Dissolve `160ms` |
| 61 | Tablet | `06C-2 · Tablet Settings (Vault .lava.json)` | Close `×` | `navigate-to` → **`06A · Tablet Expanded Reading`** | Dissolve `160ms` |
| 62 | Tablet | `06B · Tablet Full-Text Search` | Result card `Rust 异步运行时…` | `navigate-to` → `06A · Tablet Expanded Reading` | Dissolve `160ms` |
| 63 | Mobile | `07A · Mobile Reading (Light)` | Bottom-right Edit FAB | `navigate-to` → `07B · Mobile Editor (Dark)` | Dissolve `200ms` |
| 64 | Mobile | `07B · Mobile Editor (Dark)` | Top-left `←` button | `navigate-to` → `07A · Mobile Reading (Light)` | Dissolve `200ms` |
| 65 | Mobile | `07A · Mobile Reading (Light)` | Top-left Menu hamburger | `navigate-to` → `07C · Mobile Drawer` | Slide right `240ms` |
| 66 | Mobile | `07C · Mobile Drawer` | Right scrim / active note | `navigate-to` → `07A · Mobile Reading (Light)` | Slide left `200ms` |
| 67 | Mobile | `07A · Mobile Reading (Light)` | Top bar Search icon | `navigate-to` → `07D-1 · Mobile Full-Text Search` | Slide left `220ms` |
| 68 | Mobile | `07C · Mobile Drawer` | Drawer nav item `全文搜索 ›` | `navigate-to` → `07D-1 · Mobile Full-Text Search` | Slide left `220ms` |
| 69 | Mobile | `07C · Mobile Drawer` | Drawer nav item `反向链接 (3) ›` | `navigate-to` → `07D-2 · Mobile Backlinks` | Slide left `220ms` |
| 70 | Mobile | `07D-1 · Mobile Full-Text Search` | Segmented `反向链接 (3)` | `navigate-to` → `07D-2 · Mobile Backlinks` | Dissolve `160ms` |
| 71 | Mobile | `07D-2 · Mobile Backlinks` | Segmented `全文搜索` | `navigate-to` → `07D-1 · Mobile Full-Text Search` | Dissolve `160ms` |
| 72 | Mobile | `07D-1 · Mobile Full-Text Search` | Top-left Back `←` | `navigate-to` → `07A · Mobile Reading (Light)` | Slide right `200ms` |
| 73 | Mobile | `07D-2 · Mobile Backlinks` | Top-left Back `←` | `navigate-to` → `07A · Mobile Reading (Light)` | Slide right `200ms` |
| 74 | Mobile | `07C · Mobile Drawer` | Drawer nav item `设置 ›` | `navigate-to` → `07E · Mobile Settings` | Slide left `240ms` |
| 75 | Mobile | `07E · Mobile Settings` | Top-left Back `←` | `navigate-to` → **`07C · Mobile Drawer`** | Slide right `220ms` |
| 76 | Mobile | `07E · Mobile Settings` | `切换知识库目录…` button | `navigate-to` → `07F · Mobile Onboarding & Permission` | Slide left `220ms` |
| 77 | Mobile | `07F · Mobile Onboarding & Permission` | `前往系统设置授权` CTA | `navigate-to` → `07A · Mobile Reading (Light)` | Dissolve `220ms` |
| 78 | Mobile | `07E · Mobile Settings` | Vault row `深浅外观模式 · 跟随系统 ›` | `navigate-to` → **`07G · Mobile Appearance & Monet Seed`** | Slide left `220ms` |
| 79 | Mobile | `07E · Mobile Settings` | Vault row `默认莫奈种子色 · 熔岩赤陶 #C4532D ›` | `navigate-to` → **`07G · Mobile Appearance & Monet Seed`** | Slide left `220ms` |
| 80 | Mobile | `07G · Mobile Appearance & Monet Seed` | Top-left Back `←` | `navigate-to` → **`07E · Mobile Settings`** | Slide right `200ms` |

---

## 9. NSH Design Guides Motion Inventory, Sound & Accessibility

### 9.1 Motion Tokens (`src/ui/motion.rs`)
| Token | Duration | Easing / Physics | Typical Use |
| --- | --- | --- | --- |
| `instant` | `120ms` | `ease-out` | Hover wash (`8%`), hairline focus shift, spoiler hover tint |
| `fast` | `180ms` | `cubic-bezier(0.22, 1, 0.36, 1)` | Button press (`0.97` / `0.95`), checkbox/switch toggle, popup exit |
| `base` | `240ms` | `cubic-bezier(0.2, 0, 0, 1)` (M3 Standard) | Sliding selection pills, icon swaps, callout fold/unfold, sidebar glide |
| `slow` | `320ms` | `cubic-bezier(0.05, 0.7, 0.1, 1)` (M3 Emphasized Decel) | Dialog/Command Palette/Lightbox entrance, Mobile drawer open |
| `slower` | `450ms` | `ease-out` | First-entry search/palette result stagger (capped at 10 rows) |
| `spring-structural` | velocity-driven | Critically damped (`stiffness: 320, damping: 32`) | Mobile drawer swipe release, Lightbox zoom/pan settle, toast swipe return |
| `spring-tactile` | velocity-driven | Subtle overshoot (`stiffness: 240, damping: 18`) | Checkbox check pop, Copy-to-Clipboard confirmation checkmark |

### 9.2 Complete Motion Inventory (All 9 Required Change Kinds)
| # | Change Category | Surface & State Change | NSH Tool & Exact Motion Spec | Reduced Motion (`reduceMotion()`) |
| --- | --- | --- | --- | --- |
| 1 | **Press & Hover** | Buttons, IconButtons, FAB, Tree Rows, Menu Items, Tabs | `transition_*`: Hover `+8%` wash (`instant`); Press `+10%` wash + scale `0.97` / `0.95` (`fast`); rows deepen wash without scaling | Color washes instant; scale `1.0` |
| 2 | **Glyph / Label Swap** | Code `复制` → `已复制`; Audio Play ↔ Pause; Callout chevron `▸` ↔ `▾`; Theme `☀` ↔ `🌙` | Cross-scale glyph swap (`0.5 ↔ 1.0`, `base`); callout chevron rotates `90°` (`base`); label rises `4pt` + fades (`fast`) | Instant swap, zero rotation/rise |
| 3 | **Glyph / Label Swap** | Diverse Checkbox click-to-toggle (`[ ]` / `[x]` / `[/]` / ...) | Color morph (`fast`) + inner vector glyph `spring-tactile` (`0.82 → 1.0`) | Instant icon & color change |
| 4 | **Glyph / Label Swap** | `||黑幕||` Concealed ↔ Revealed | `inverseSurface` mask cross-fades to `surfaceContainerHigh` + outline (`fast`), text opacity `0 → 1` (`fast`) | Instant visibility toggle |
| 5 | **Selection Moving** | Segmented Mode Bar, Nav Rail pill, File Tree active row, Document Tabs, Settings categories | Single animated pill slides via `AnimatedValue::timing` (`base`, M3 Standard), bound to scroll offset in lists | Instant jump |
| 6 | **Selection Moving** | LSP Autocomplete active row (`↑`/`↓`) | **No motion (intentional)**: 0ms instant tracking for key-repeat speed | Instant |
| 7 | **Content Arriving / Leaving** | Switching active note (Reading / Edit / Split) | Content cross-fades (`instant`, `120ms`); preserves per-tab scroll position | Instant swap |
| 8 | **Content Arriving / Leaving** | Command Palette / Full-Text Search rows & Backlinks | Initial wave: `4pt` rise + fade, `35ms` stagger capped at 10 rows (`slow`); live filter keystrokes update instantaneously | Instant list render |
| 9 | **Content Arriving / Leaving** | Toasts (link-rewrite undo, media transcode complete/failed) | `motion().entering/exiting`: Desktop slides `16pt` bottom-right; Mobile rises `16pt` above bottom bar (`base` in, `fast` out) | Instant show/hide |
| 10 | **Content Arriving / Leaving** | Format-on-Save (`dprint` + CJK spacing) | **No motion (intentional)**: atomic in-place edit preserving caret, scroll, and single undo step | Instant |
| 11 | **Surface Open / Close** | Context Menu, `Submenu`, Select, LSP Autocomplete, Find & Replace Bar | `popupStartingStyle` / `popupEndingStyle`: scale `0.96 → 1.0` + `6pt` from trigger (`fast` in, `instant` out) | Instant show/hide |
| 12 | **Surface Open / Close** | Command Palette (`F1`), DiffView Modal, Settings Dialog | `motion()`: rises `10pt` + scale `0.97 → 1.0` (`slow` in, `fast` out) while scrim fades (`base`) | Instant show/hide |
| 13 | **Surface Open / Close** | Image Lightbox Viewer | Scrim fades (`base`), image scales `0.94 → 1.0` (`slow` in, `fast` out), toolbars fade `80ms` later | Instant show/hide |
| 14 | **Surface Open / Close** | Mobile Modal Navigation Drawer (`Sheet`) | Slides `-320dp → 0` (`slow`) while scrim fades; exits faster (`base`) | Instant open/close |
| 15 | **Layout Change** | Sidebar collapse, Backlinks toggle, Split toggle, Callout fold/unfold, Frontmatter expand | `LayoutAnimation` scoped to user toggle (`base`, M3 Standard); inner sidebar slides full width without squashing rows | Immediate snap |
| 16 | **Layout Change** | Mobile IME Keyboard appear/dismiss (`.pb_keyboard()`) | Bottom Markdown Quick Toolbar tracks OS IME inset synchronously frame-for-frame | Tracks OS inset directly |
| 17 | **Drag / Swipe / Throw** | Desktop Split Pane divider drag | `1:1` direct pointer tracking (zero lag), clamped to pane minima | `1:1` direct |
| 18 | **Drag / Swipe / Throw** | Mobile Drawer edge drag, Lightbox pinch-zoom / pan, Toast swipe | `1:1` finger tracking; release hands velocity to `spring-structural` / `decay`; interruptible mid-flight | Snaps to detent |
| 19 | **Loading & Progress** | Vault indexing bar, Maple Mono download bar, `assets-tmp` transcode bar, Mermaid async SVG | Determinate bar animates width (`fast`); skeleton gently pulses (`1400ms`) and cross-fades (`base`) into content | Static neutral skeleton; stepped width |
| 20 | **Live / Continuous** | Audio waveform progress, Editor caret | Audio waveform `Shader` / uniform (`paused = true` whenever paused, offscreen, or reduced motion) | Static progress bar; steady caret |

### 9.3 Sound Policy & Keyboard / Accessibility Contract
- **Sound**: Silent by default (NSH Design Guides §Sound). Audio plays strictly for user-triggered media notes.
- **Desktop Shortcuts** (aligned 100% with `docs/tech-design.md`): `F1` / `Ctrl+P` (Command Palette), **`Ctrl+Shift+F`** (Global Search), **`Shift+Alt+F`** (Format Document), `Ctrl+Alt+S` (CJK Spacing), `Ctrl+F` / `Ctrl+H` (In-Page Find/Replace), `Ctrl+E` (Reading ↔ Edit), `Ctrl+\` (Split), `Ctrl+B` (Sidebar), `Ctrl+Shift+B` (Backlinks), `Ctrl+,` (Settings), `Ctrl+W` / `Ctrl+Tab` (Tabs), `Alt+←/→` (History), `Ctrl+Click` (Jump to vault-root link), `Esc` (Dismiss topmost overlay & restore focus).
- **Accessibility**: `2px` outward `focus-visible:` ring outside rounded clips; `accessibilityLabel` on all icon-only controls; semantic `checked`/`expanded`/`selected` states; zero reliance on color alone; `≥ 48×48dp` Android touch targets.

---

## 10. Prior Review Resolutions Preserved (v2 58-Item + v3 29-Item)
All 58 items from `#25` and all 29 items from `#40` remain 100% resolved and enforced in v4.0.

---

## 11. v4 25-Item Final Polish Resolution Traceability Index (`#1–#25`)

| v4 Item | Resolution in `docs/ui-design.md` (v4.0) & Penpot v4 |
| --- | --- |
| `#1` Symmetric LaTeX typesetting | Upper limit `n` centered directly above `Σ` (matching `i = 1`), `sched` snug right next to `δ` (`02A`, `04A`, `04B`, `06B`, `07A`) (§1.2, §7) |
| `#2` `02B` Find highlights, caret & active match | Exact `原子` bounds on Line 24 (`// 原子`), clean caret between `子` and `写` on Line 13, active match `2 / 5` on Line 15 visually distinct (`primaryContainer` + `primary` border vs soft amber on other matches) (§5.1, §7) |
| `#3` `05C` Lightbox image fidelity | Raster AVIF diagram stays exact Light `#FFFBF8` card over dark scrim — no dark-mode inversion (§1.2, §7) |
| `#4` `07B` consistent mobile soft-wrap | ALL long lines (**38, 47, 49, AND 51**) soft-wrapped onto continuation visual rows with zero right-edge clip (§5.1, §7) |
| `#5`, `#6` `05B` standard Diff semantics & exact merged line numbers | Left strictly `-`/red, Right strictly `+`/green (adoption via toggle chips only); mathematically verified line numbers (`13–15` from Right Hunk #1, `29` from Left Hunk #2) (§2.4, §7) |
| `#7` Unified `assets-tmp` pending count | Consistent **`3 项待压缩`** across `02A`, `02B`, `04B`, `06A`, `06C-1`, `07C`, `07E` matching `04B`'s 3 queue items (§1.2, §7) |
| `#8` Verbatim identical `SEARCH_RESULTS` | Frozen §5.2 quoting real canonical text identically on `04A`, `06B`, `07D-1` |
| `#9` Verbatim identical `BACKLINKS` | Frozen §5.3 with clean primary-colored rendered links (zero raw `[...]` brackets) identically on `02A` & `07D-2` |
| `#10` `04B → 05D-5` coherent `ffmpeg` state | `05D-5` shows `未检测到系统 PATH 中的 ffmpeg` + empty field + primary `手动选择路径…` matching `04B`'s banner (§7) |
| `#11` `04A` & `06B` in-document match highlights | All 3 literal `原子写入` occurrences (Lines 13, 15, 24) highlighted in the opened right-hand note (§5.1, §5.2, §7) |
| `#12` Full 5×5 Settings sidebar mesh & clean close | All `5 × 4 = 20` cross-links wired across `05D-1..05D-5`; Close `×` on all 5 pages returns directly to `02A` (§8 `#24–#48`) |
| `#13` Dedicated Tablet Settings (`06C-1` & `06C-2`) | Android Tablet Settings split into 100%-wired `06C-1` (Device/Permissions/Wallpaper Monet) ↔ `06C-2` (Vault `.lava.json`), wired from `06A`/`06B` and closing to `06A`; `05B`/`05C` OS-agnostic via `previous-screen` (§6.2, §7, §8) |
| `#14` Clean `07C` Mobile Drawer navigation | Removed `搜索 / 反链` segmented tabs; dedicated Folder Tree + clean navigation rows `全文搜索 ›`, `反向链接 (3) ›`, `设置 ›` (§7, §8) |
| `#15` `06A` Tablet true folder hierarchy & multi-tab bar | Indented `notes/` → `architecture/`, `journal/`, `reading/` + root `assets/` & `assets-tmp/`; multi-tab bar added to `06A` & `06B` (§7) |
| `#16`, `#17` `05D-2` interactive typography & clean formatting options | Real M3 Steppers (`− 16 px +`, `− 14 px +`, `− 1.75 × +`) + M3 Slider (`720 px`); removed `"仅规范化文档结构"` switch in favor of `段落换行策略` segmented selector (`保持原样`/`自动折行`/`不折行`) (§7) |
| `#18` `05D-4` locked built-in ignore chips | Built-in `.stfolder/.stversions/.lava.json/.git/.obsidian` chips carry lock icon & NO `×`; custom `drafts/` & `node_modules` have `×` (§7) |
| `#19` `07B` pure vector Quick Toolbar + Undo/Redo | All 11 buttons drawn as crisp Material Symbols vector SVG icons (Undo, Redo, Heading, Bold, Code, Link, Checkbox, Quote, Formula, Attach Media, Indent) — zero text placeholders (§1.1, §7) |
| `#20` Zero space before `。` | Flush `NSH 渲染管线调研。` across `02A`, `04B`, `06B`, `07A` (§1.2, §5.1) |
| `#21` Clean search title truncation | Single-line `Rust 异步运行时与零拷贝 IO 笔…` on `04A`/`06B` — zero orphaned `记.md` (§1.2, §5.2) |
| `#22` `01` `- [-]` caption un-struck | Strikethrough strictly on `已取消任务`, keeping `"删除线仅作用于任务文本"` cleanly un-struck (§2.4, §7) |
| `#23` Exact official M3 font weights | `400` on Display/Headline/TitleLarge/Body/Mono, `500` on TitleMedium/Labels across `01` & Library Typographies (§4.1) |
| `#24` `07E` accurate Syncthing copy | `"直接读写共享目录，可与 Syncthing 等外部工具协作"` (§1.2, §7) |
| `#25` Live Penpot `typographyRefId` binding | All standard UI, Reading & Document Heading text layers retain live `applyTypography()` bindings without overriding size/weight/lineHeight (§4.1, §6.1) |

---

## 12. v4.1 9-Item Final Polish Resolution Traceability Index (`#1–#9`)

| v4.1 Item | Resolution in `docs/ui-design.md` (v4.1) & Penpot v4.1 |
| --- | --- |
| `#1` `04B` Context Menu target highlight & anchor | `"NSH 渲染管线调研.md"` row highlighted with explicit selected/context-target fill (`surfaceContainerHigh` + subtle border); right-click menu anchored cleanly below row (`y = rowBottom + 4px`, zero overlap over row text) (§7) |
| `#2` `04B` Media Queue popover clearance | `assets-tmp` pending queue popover positioned cleanly above `"临时媒体队列 /assets-tmp/"` sidebar footer header (`bottom <= footerHeaderTop - 8px`), zero half-clipped text peeking out below (§7) |
| `#3` `05D-2` typo fix | `"统一一中文语境下的全角逗号与句号"` → `"统一中文语境下的全角逗号与句号"` (§7) |
| `#4` Unified Vault `.lava.json` Appearance & Monet Seed ownership | `深浅外观模式 (跟随系统 / 浅色 / 深色)` & `默认莫奈种子色 (关闭壁纸取色时生效)` strictly Vault-level (`.lava.json`) across ALL 3 platforms: `05D-1` Desktop, new `06C-2` Tablet Vault tab, and `07E` Mobile Vault card; Android `06C-1` & `07E` Device section keep `跟随系统壁纸动态莫奈取色` override (§2.1, §7) |
| `#5` Tablet shell parity (`06C-1` & `06C-2`) | Identical top-left rail **Pencil (`edit`)** FAB (matching `06A`/`06B`, NOT `+`) and **Wi-Fi icon** beside battery in Android Tablet Status Bar across all 4 Tablet boards (§7) |
| `#6` Tablet `06A` folder tree parity | Removed `assets-tmp` folder row from `06A`'s directory tree (matching Desktop `02A` & Mobile `07C`; `assets-tmp` appears exclusively in bottom `3 项待压缩` badge) (§7) |
| `#7` Unified icon-less Tab policy (`06A`, `06B` ↔ `02A`) | Removed stray file icon on inactive tab `NSH 渲染管线调研.md` on Tablet `06A` & `06B` for 100% Desktop/Tablet tab parity (§7) |
| `#8` 100%-wired 2-board Tablet Settings (`06C-1` ↔ `06C-2`) | Split Tablet Settings into `06C-1 · Tablet — Settings (Android Device)` (`x: 2628, y: 6440`) & `06C-2 · Tablet — Settings (Vault .lava.json)` (`x: 3942, y: 6440`) with ONLY 2 live-clickable left-nav tabs (`本机设备与权限` ↔ `知识库共享设置 (.lava.json)`) and Close `× → 06A` — zero dead nav links (`27` boards, `77` wired click interactions) (§6.2, §7, §8) |
| `#9` Dedicated `Doc / H1` & `Doc / H2` Typography Styles (`13` total) | Added `Doc / H1` (`28/36`, weight `600`) & `Doc / H2` (`22/28`, weight `600`) to Penpot Library Typographies (`11 → 13`, still inside `{11,12,13,14,16,22,28,36}`) and live-bound to ALL Markdown H1/H2 headings in Reading/Preview views (`02A`, `02C`, `03`, `04A`, `04B`, `06A`, `06B`, `07A`, plus specimen on `01`); UI chrome titles stay strictly on official M3 weights (`400`/`500`) (§4.1, §6.1, §7) |

---

## 13. v4.2 4-Item Final Polish Resolution Traceability Index (`#1–#4`)

| v4.2 Item | Resolution in `docs/ui-design.md` (v4.2) & Penpot v4.2 |
| --- | --- |
| `#1` Unified `.lava.json` `深浅外观模式` value across all 3 platforms | Option order & active selection unified to **`跟随系统` [SELECTED] \| `浅色` \| `深色`** across `05D-1` (Desktop), `06C-2` (Tablet), `07E` (Mobile summary), and `07G` (Mobile sub-page) (§2.1, §7) |
| `#2` Unified 4 Monet Seed Presets + Custom HEX + `从图片提色…` across all 3 platforms | All 3 platforms (`05D-1`, `06C-2`, `07G`) support all 4 presets (`熔岩赤陶 #C4532D`, `松林苔青 #3D6A4E`, `群青墨蓝 #3F5AA9`, `暮紫靛青 #7B4B94`) + `#C4532D` Custom HEX input + `从图片提色…` (`QuantizerCelebi`) (§2.1, §7) |
| `#3` Mobile `07E` `≥ 48dp` touch targets + NEW `07G` Appearance & Monet sub-page | Replaced `07E`'s inline 28dp mode pills & 24dp color circles with two roomy `≥ 52dp`-tall M3 list rows (`深浅外观模式 · 跟随系统 ›` and `默认莫奈种子色 · 熔岩赤陶 #C4532D ›`), both wired to NEW `07G · Mobile — Appearance & Monet Seed (Vault .lava.json)` (`x: 3451, y: 7494, 393×852`, `←` back to `07E`) with `48dp` segmented mode bar, `≥ 60dp` 2×2 4-preset grid, `48dp` HEX input, and `48dp` `从图片提色…` button (`28` boards, `80` wired interactions) (§6.2, §7, §8) |
| `#4` `06C-1` Tablet Device Settings parity | Added `源码编辑器字体` (`Maple Mono NF CN · 已缓存至本机 (18 MB)`) card to `06C-1` matching `07E` & `05D-5` (§7) |

---

## 14. v4.3 4-Item Post-Hands-On Usability Polish (`#1–#4`)

| v4.3 Item | Resolution in `docs/ui-design.md` (v4.3) & Penpot v4.3 |
| --- | --- |
| `#1` Remove pre-vault appearance/color picker on first launch | First-launch onboarding (`04C` Card 1 & `07F`) contains **ZERO** theme/color picker before opening a vault, preventing theme jump when `.lava.json` loads (§7) |
| `#2` Single primary CTA on first launch | Removed non-functional secondary action next to open-vault on `04C` Card 1; centered single Filled Primary CTA **`打开知识库`** wired to `02A` (§7, §8 `#50`) |
| `#3` File tree icon-aligned indentation (`STEP = 20px`) | Unified `20px` indent step across `02A`, `02B`, `04B`, `06A`, `07C` so every folder's icon aligns pixel-for-pixel with its direct child files' icons (and direct child subfolders' chevrons) with zero half-indent; `journal` & `reading` consistently nested under `notes/` across all 5 boards (§7) |
| `#4` Document outline full-step indent & clear header separation | Updated `02A` right outline: added `16px` vector list icon + `TitleMedium` (`16px 500`) `文档大纲` + `1px` `outlineVariant` bottom divider, unified H1 (`14px 500` `Label Large`) and H2 (`14px 400` `Body Medium` `onSurfaceVariant`) with full **`+20px`** per-level indent; UI chrome `font-sans` stack MUST prefer proportional system CJK sans-serif (`Noto Sans SC, Noto Sans CJK SC, sans-serif`) ahead of any monospace Nerd-Font fallback |
