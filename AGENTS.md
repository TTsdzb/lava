# Lava Project Rules

These rules apply to all crates, modules, tests, and agents working in this repository.

## 1. Error Handling — Strictly No `unwrap` / `expect` Family

- **Forbidden everywhere (production code AND tests)**:
  - `Option::unwrap`, `Result::unwrap`, `Result::unwrap_err`
  - `Option::expect`, `Result::expect`, `Result::expect_err`
  - `Option::unwrap_unchecked`, `Result::unwrap_unchecked`, `Result::unwrap_err_unchecked`
- **Automated enforcement**:
  - Workspace lints in root `Cargo.toml` (`[workspace.lints.clippy]`: `unwrap_used = "deny"`, `expect_used = "deny"`) inherited by every crate via `[lints] workspace = true`.
  - `clippy.toml` sets `allow-unwrap-in-tests = false`, `allow-expect-in-tests = false`, and bans `*_unchecked` via `disallowed-methods`.
- **No bypasses**: Do NOT silence these rules with `#[allow(clippy::unwrap_used)]`, `#[allow(clippy::expect_used)]`, or `#[allow(clippy::disallowed_methods)]`.
- **Approved alternatives**:
  - Production code: propagate errors with `?`, branch with `let ... else` / `if let` / `match`, or use total non-panicking combinators (`unwrap_or`, `unwrap_or_else`, `unwrap_or_default`, `map_or`, `map_or_else`). For compile-time constant regexes or lookups, avoid panicking unwraps (e.g., return `Option` / graceful fallback and cover validity in unit tests).
  - Tests: return `Result<(), Box<dyn std::error::Error>>` with `?`, use `let Ok(v) = ... else { panic!(...) }`, or assert with `assert_eq!` / `assert!`.

## 2. `unsafe` Policy — Avoid & Document Fully

- **Avoid `unsafe` blocks** whenever safe Rust or a maintained safe crate can achieve the goal.
- **Automated enforcement**:
  - `[workspace.lints.rust]`: `unsafe_op_in_unsafe_fn = "deny"`
  - `[workspace.lints.clippy]`: `undocumented_unsafe_blocks = "deny"`, `multiple_unsafe_ops_per_block = "deny"`
- **Mandatory comment format**: Whenever an `unsafe` block is strictly unavoidable (for example, OS FFI or Android JNI), place a `// SAFETY:` comment immediately above the block covering all three items:
  1. **使用原因**：为什么安全 Rust 无法满足该需求。
  2. **原因参照（如有）**：相关的官方文档、平台 ABI/API 规范、上游 issue 或依赖源码链接/路径。
  3. **约束与契约**：所调用的 `unsafe` 接口要求满足的全部前置条件与不变量，以及当前代码如何逐条保证其成立。

## 3. Core Architecture & Product Invariants

- **Strict layer boundary**: `crates/lava-core` MUST have zero `nsh-*` dependencies.
- **Zero `onig` / `onig_sys`**: Host (Linux / Windows / macOS) and Android (`--target aarch64-linux-android`) MUST NOT pull in `onig` or `onig_sys`. Keep `nsh-base` with `default-features = false` (no `highlight`) and `syntect`/`two-face` on `fancy-regex`.
- **Platform media split**: Desktop-only media encoder crates (`ravif`, `webp-animation`, `gif`, `png`, `which`) MUST stay under `[target.'cfg(not(target_os = "android"))'.dependencies]`.
- **UTF-8 ↔ UTF-16 coordinates**: Every coordinate conversion for NSH `Editor` and `TextView` MUST go through `lava_core::text_coords::Utf16LineIndex`.
- **UI truthfulness & tokens**:
  - Never display internal library names (e.g., `(dprint)`), fabricated Syncthing sync status (`已同步`), or unmeasurable historical compression ratios (`已压缩 -84%`).
  - Never hardcode raw hex colors in UI views; read semantic tokens from `src/ui/theme.rs` (syntax themes remain strictly isolated via `CodeTheme`).
- **Verification gate**: Run `cargo fmt --all --check`, `cargo clippy --all-targets --workspace -- -D warnings`, `cargo test --workspace`, and zero-`onig` / zero-`nsh-in-core` checks before signing off any change.

## 4. Non-Discoverable Tooling & Runtime Gotchas

- **NSH silent prebuilt-runner fallback**: `nsh package` exits `0` with only a warning (`"did not build, so it has the prebuilt one"`) if Cargo fails to compile the Rust crate. Always invoke `nsh package -v` and fail CI/release scripts when that warning appears in output.
- **UI `font-sans` fallback order**: In `src/ui/theme.rs`, `Noto Sans CJK SC, Noto Sans SC, sans-serif` MUST precede `{family}` (`Maple Mono NF CN`). Putting `Maple Mono NF CN` before `sans-serif` causes Linux Pango to render all CJK UI chrome in monospace when `Noto Sans SC` is absent.
- **Zero synchronous signal writes inside `effect(...)`**: Always inspect uncaptured debug output (`cargo test --workspace -- --nocapture` and `nsh test --trace`) for zero `"a signal was written in an effect"` lines.
- **Android cross-compiling with shared-target Cargo (`huacnlee/cargo`)**: Pass `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER` pointing to the NDK `aarch64-linux-android26-clang` alongside `CC_aarch64_linux_android` so `cdylib` dependencies (`dprint-plugin-markdown`) link with NDK `clang` instead of host `cc`.
