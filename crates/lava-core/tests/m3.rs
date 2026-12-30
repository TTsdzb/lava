use TextWrapMode::*;
use lava_core::{
    config::*,
    editor_ops::{TextEdit, table_tab_edit},
    format::*,
    frontmatter::*,
};
const NOOP: NoopEmbeddedCodeFormatter = NoopEmbeddedCodeFormatter;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn apply(src: &str, edit: Option<TextEdit>) -> String {
    let mut s = src.to_owned();
    if let Some(e) = edit {
        s.replace_range(e.range, &e.replacement)
    }
    s
}
fn formatted(src: &str, wrap: TextWrapMode) -> String {
    let mut cfg = FormattingConfig::default();
    cfg.dprint.text_wrap = wrap;
    cfg.dprint.line_width = 32;
    match format_document(src, &cfg, &NOOP) {
        Ok(result) => result.unwrap_or_else(|| src.into()),
        Err(err) => panic!("formatting {src:?} failed: {err}"),
    }
}
macro_rules! protected {
    ($name:ident,$input:expr,$expected:expr) => {
        mod $name {
            use super::*;
            fn run(w: TextWrapMode) {
                let output = formatted($input, w);
                for expected in $expected {
                    assert!(
                        output.contains(expected),
                        "{expected:?} missing from {output:?}"
                    )
                }
                assert_eq!(formatted(&output, w), output);
            }
            #[test]
            fn maintain() {
                run(Maintain)
            }
            #[test]
            fn always() {
                run(Always)
            }
            #[test]
            fn never() {
                run(Never)
            }
        }
    };
}
protected!(
    math,
    "A $\\frac{a_1}{b_2}$ formula\n\n$$\na_b + b_c \\\\\nx_1\n$$\n",
    ["$\\frac{a_1}{b_2}$", "$$\na_b + b_c \\\\\nx_1\n$$"]
);
protected!(
    quote_math,
    "> $$\n> a_b \\\\\n> $$\n",
    ["> $$\n> a_b \\\\\n> $$"]
);
protected!(
    list_math,
    "- $$\n  a_b + b_c\n  $$",
    ["$$\n  a_b + b_c\n  $$"]
);
protected!(
    callout,
    "> [!tip]+ 标题\n> 内容\n\n> > [!note]- Nested\n> > body",
    ["[!tip]+ 标题\n> 内容", "[!note]- Nested\n", "body"]
);
protected!(
    checks,
    "- [/] a\n- [-] b\n- [>] c\n- [<] d\n- [!] e\n- [?] f\n- [*] g\n- [n] h\n- [i] i",
    [
        "[/] a", "[-] b", "[>] c", "[<] d", "[!] e", "[?] f", "[*] g", "[n] h", "[i] i"
    ]
);
protected!(
    spoiler,
    "中文==高亮==文本。实测提示：||底层通过 and this long hidden phrase||。",
    [
        "中文==高亮==文本",
        "实测提示：||底层通过 and this long hidden phrase||。"
    ]
);
protected!(
    code,
    "`||foo||` and `$a_b$`\n\n```md\n> [!tip]\n- [/] $a_b$\n```",
    ["`||foo||`", "`$a_b$`", "> [!tip]\n- [/] $a_b$"]
);
protected!(
    currency,
    r"Cost $100 and $200 or \$10.",
    [r"$100 and $200", r"\$10"]
);
#[test]
fn canonical() -> TestResult {
    let doc = include_str!("../../../docs/ui-design.md");
    let note = doc
        .split_once("01  ---\n")
        .ok_or("missing example start")?
        .1
        .split_once("\n```\n")
        .ok_or("missing example end")?
        .0;
    let src = std::iter::once("---")
        .chain(note.lines().map(|l| l.get(4..).unwrap_or("")))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(src.lines().count(), 49);
    for wrap in [Maintain, Always, Never] {
        let result = formatted(&src, wrap);
        assert_eq!(formatted(&result, wrap), result);
        for s in [
            "调研.md)。",
            "==零拷贝缓冲区==",
            "||底层通过 io_uring 提交环避免多次 syscall||。",
            "[!tip]+ 性能优化建议\n>",
            "[!] 验证",
            "[/] 接入",
            "T_{\\text{total}}",
            "last-update: 2026-12-29T21:40:12",
        ] {
            assert!(result.contains(s), "{s} {result}")
        }
    }
    Ok(())
}
#[test]
fn collision() -> TestResult {
    let s = "LAVAM0Z LAVAQCHK1Z $x$ ||a||";
    let (masked, map) = SyntaxProtector::mask(s);
    assert_ne!(masked, s);
    assert_eq!(map.unmask(&masked)?, s);
    Ok(())
}
#[test]
fn no_currency_mask() {
    let s = r"$100 and $200 \$33";
    assert_eq!(SyntaxProtector::mask(s).0, s)
}
#[test]
fn missing() {
    let (_, map) = SyntaxProtector::mask("$x$");
    assert!(matches!(
        map.unmask(""),
        Err(FormatError::ProtectionInvariantFailed(_))
    ))
}
#[test]
fn duplicate() {
    let (s, map) = SyntaxProtector::mask("||test||");
    assert!(matches!(
        map.unmask(&s.repeat(2)),
        Err(FormatError::ProtectionInvariantFailed(_))
    ))
}
#[test]
fn hook() -> TestResult {
    struct Hook;
    impl EmbeddedCodeFormatter for Hook {
        fn format_code(
            &self,
            lang: &str,
            code: &str,
            width: u32,
        ) -> Result<Option<String>, String> {
            assert_eq!(lang, "rust");
            assert_eq!(code, "hello");
            assert!(width > 0);
            Ok(Some("changed".into()))
        }
    }
    assert_eq!(
        format_document("```rust\nhello\n```", &Default::default(), &Hook)?.as_deref(),
        Some("```rust\nchanged\n```")
    );
    Ok(())
}
macro_rules! golden{
    ($f:ident,$($name:ident: $s:expr => $out:expr),+ $(,)?)=>{$(#[test] fn $name(){assert_eq!($f($s),$out);})+}
}
golden!(format_cjk_spacing,
    plain:"中文ABC和123" => "中文 ABC 和 123",
    inline:"基于`tokio`中文**Bold**文本" => "基于 `tokio` 中文 **Bold** 文本",
    link:"详见[NSH](/中A.md)。" => "详见 [NSH](/中A.md)。",
    marks:"**Bold**，`x`！[NSH 渲染管线调研](/a.md)。" => "**Bold**，`x`！[NSH 渲染管线调研](/a.md)。",
    delimiters:"中文==高亮A==文本，||底层B||。" => "中文==高亮 A==文本，||底层 B||。",
    footnote:"文本[^中文A]正文A" => "文本[^中文A]正文 A",
    bare:"见 https://host/中文ABC?q=中1。正文A" => "见 https://host/中文ABC?q=中1。正文 A",
    html:"<span>中A</span> 中B" => "<span>中A</span> 中 B",
    literals:"`中A` $中A$\n\n    中A\n\n```\n中A\n```" => "`中A` $中A$\n\n    中A\n\n```\n中A\n```",
    yaml:"---\ntitle: 中A\n---\n中A" => "---\ntitle: 中A\n---\n中 A"
);
golden!(format_cjk_punctuation,
    chinese:"你好,世界!对吗?是;如:(中文)"=>"你好，世界！对吗？是；如：（中文）",
    numbers:"测试 3.14 10:30 2026-12-29T21:40:12 v1.2 ... localhost:8080 16:9"=>"测试 3.14 10:30 2026-12-29T21:40:12 v1.2 ... localhost:8080 16:9",
    english:"Hello, world! (note) 中文"=>"Hello, world! (note) 中文",
    url:"链接 https://a/中?x=1 [中!](/中?x) $中!$ `中,`"=>"链接 https://a/中?x=1 [中！](/中?x) $中!$ `中,`",
    punct_markers:"> [!tip]+ ||中!||==文?=="=>"> [!tip]+ ||中！||==文？=="
);
#[test]
fn selection() -> TestResult {
    let src = "a中A 中B 文C";
    let e = format_range(
        src,
        src.find("中B").ok_or("missing selection start")?
            ..src.find(" 文").ok_or("missing selection end")?,
        FormatMode::Full,
        &Default::default(),
        &NOOP,
    )?;
    assert_eq!(apply(src, e), "a中A 中 B 文C");
    Ok(())
}
#[test]
fn selection_indentation() -> TestResult {
    let src = "a\n  #    中A\n  ##    中B\nz";
    let e = format_range(
        src,
        2..src.len() - 1,
        FormatMode::Full,
        &Default::default(),
        &NOOP,
    )?;
    assert_eq!(apply(src, e), "a\n  # 中 A\n\n  ## 中 B\nz");
    Ok(())
}
#[test]
fn table() -> TestResult {
    for tail in ["", "\n", "\n\nAfter"] {
        let src = format!("Before\n\n|a|b|\n|-|-|\n|long|b|{tail}");
        let out = apply(&src, format_table_at(&src, 10, &Default::default())?);
        assert!(out.starts_with("Before\n\n| a    | b |"), "{out}");
        assert!(out.ends_with(&format!("| long | b |{tail}")));
        assert_eq!(format_table_at(&out, 10, &Default::default())?, None);
    }
    Ok(())
}
#[test]
fn no_table() -> TestResult {
    for s in ["---\n|a|\n|-|\n---", "~~~\n|a|\n|-|\n~~~"] {
        assert_eq!(format_table_at(s, 5, &Default::default())?, None)
    }
    Ok(())
}
#[test]
fn append() -> TestResult {
    let src = "|a|b|\n|-|-|\n|long|c|";
    let a = table_tab_edit(src, src.len(), false).ok_or("missing tab action")?;
    let out = apply(src, a.edit);
    assert_eq!(&out[a.selection.start..], "     |   |\n");
    assert_eq!(
        format_table_at(&out, a.selection.start, &Default::default())?,
        None
    );
    Ok(())
}
fn touch(s: &str) -> String {
    touch_last_update(s, &Default::default(), "NOW").unwrap_or_else(|| s.into())
}
golden!(touch,
    plain_untouched:"Hello"=>"Hello",
    horizontal_rule:"Hi\n---\ndate: hi\n---"=>"Hi\n---\ndate: hi\n---",
    unclosed:"---\ndate: hi"=>"---\ndate: hi",
    insert:"---\ndate: x\ntags: [a]\n---"=>"---\ndate: x\nlast-update: NOW\ntags: [a]\n---",
    nested:"---\nother:\n  last-update: test\n---"=>"---\nother:\n  last-update: test\nlast-update: NOW\n---",
    crlf:"\u{feff}---\r\n# a\r\n---  \r\nHello"=>"\u{feff}---\r\n# a\r\nlast-update: NOW\r\n---  \r\nHello",
    quoted:"---\naliases: ['X']\n\nlast-update:  'old'  # a\ncssclasses: abc\n---"=>"---\naliases: ['X']\n\nlast-update:  'NOW'  # a\ncssclasses: abc\n---",
    comment:"---\nlast-update: old # comment\n---"=>"---\nlast-update: NOW # comment\n---"
);
#[test]
fn force() {
    assert_eq!(
        force_touch_last_update("Hi\r\n", "NOW").as_deref(),
        Some("---\r\nlast-update: NOW\r\n---\r\n\r\nHi\r\n")
    )
}
#[test]
fn unchanged() {
    assert!(touch_last_update("---\nlast-update: NOW\n---", &Default::default(), "NOW").is_none())
}
#[test]
fn disabled() {
    assert!(
        touch_last_update(
            "---\n---",
            &FrontmatterConfig {
                auto_update_last_update_existing_only: false,
                ..Default::default()
            },
            "NOW"
        )
        .is_none()
    )
}
#[test]
fn live() {
    for (a, b, e) in [
        ("中", "中A", "中 A"),
        ("1", "1文", "1 文"),
        ("A", "中A", "中 A"),
    ] {
        assert_eq!(
            apply(
                b,
                live_cjk_space_edit(a, b, if a == "A" { 3 } else { b.len() })
            ),
            e
        )
    }
}
#[test]
fn small_only() {
    for (a, b) in [("中文", "中"), ("中", "中ABC"), ("中", "中A\n")] {
        assert!(live_cjk_space_edit(a, b, b.len()).is_none())
    }
}
#[test]
fn exempt() -> TestResult {
    for src in [
        "---\nx: 中A\n---",
        "    中A",
        "`中A`",
        "$中A$",
        "$$\n中A\n$$",
        "~~~\n中A\n~~~",
        "https://host/中A",
        "[hi](/中A)",
        "![x](/中A)",
        "> [!tip]+ 中A",
        "- [中A] ",
    ] {
        let at = src.find('A').ok_or(src)?;
        assert_eq!(
            live_cjk_space_edit(&src.replace('A', ""), src, at + 1),
            None,
            "{src}"
        )
    }
    Ok(())
}

#[test]
fn quoted_comment_contains_quote() {
    assert_eq!(
        touch("---\nlast-update: 'old' # 'prev'\n---"),
        "---\nlast-update: 'NOW' # 'prev'\n---"
    )
}
#[test]
fn crlf_protection() {
    let src = "\u{feff}---\r\nlabel: 中A\r\n---  \r\n\r\n> [!tip]+ 标题\r\n> 中A\r\n\r\n$$\r\na_b\r\n$$\r\n\r\n- [/] 文字\r\n";
    let s = formatted(src, Maintain);
    assert_eq!(s, src.replace("> 中A", "> 中 A"));
}
#[test]
fn independently_configured() -> TestResult {
    let mut cfg = FormattingConfig::default();
    cfg.dprint.emphasis_kind = "underscores".into();
    cfg.dprint.strong_kind = "underscores".into();
    cfg.cjk_spacing = false;
    cfg.cjk_punctuation = true;
    let s = "*test* **other** 中A中文!";
    assert_eq!(
        format_document(s, &cfg, &NOOP)?.as_deref(),
        Some("_test_ __other__ 中A中文！")
    );
    Ok(())
}
#[test]
fn safe_destinations() -> TestResult {
    let src = "中文 [见A](https://host/中文ABC)中A。";
    assert_eq!(
        format_cjk_spacing(src),
        "中文 [见 A](https://host/中文ABC) 中 A。"
    );
    let start = src.find("中文ABC").ok_or("missing link destination")?;
    assert_eq!(
        format_range(
            src,
            start..start + "中文ABC".len(),
            FormatMode::Full,
            &Default::default(),
            &NOOP
        )?,
        None
    );
    Ok(())
}
#[test]
fn live_incomplete() {
    for s in [
        "看 $中A",
        "看 `中A",
        "![x](/中A",
        "* [中A",
        "> [!中A",
        "$$\n中A",
    ] {
        assert_eq!(
            live_cjk_space_edit(&s.replace('A', ""), s, s.len()),
            None,
            "{s}"
        )
    }
}
#[test]
fn blocks_stay_blocks() {
    let src = "> > [!note] Title\n> > First body line\n> > next";
    for mode in [Maintain, Never, Always] {
        let s = formatted(src, mode);
        assert!(s.starts_with("> > [!note] Title\n> > First"), "{s}")
    }
}
#[test]
fn table_keeps_indent() -> TestResult {
    let src = "top\n\n  |a|b|\n  |-|-|\n  |long|b|\n\nend";
    let s = apply(src, format_table_at(src, 9, &Default::default())?);
    assert_eq!(
        s,
        "top\n\n  | a    | b |\n  | ---- | - |\n  | long | b |\n\nend"
    );
    Ok(())
}
#[test]
fn code_like_currency() {
    let src = "价格 $100 and $200 以及 \\$ a $x_1$";
    let (s, _) = SyntaxProtector::mask(src);
    assert!(s.contains("$100 and $200 以及 \\$"), "{s}")
}

#[test]
fn format_is_stable_after_spacing_changes_line_width() {
    let s = "中A中A中A中A中A中A中A中A中A 文B文B文B文B文B文B\n\n|a|b|\n|-|-|\n|中A|value|";
    let once = formatted(s, Always);
    assert_eq!(formatted(&once, Always), once);
}
#[test]
fn embedded_errors_are_reported() {
    struct Broken;
    impl EmbeddedCodeFormatter for Broken {
        fn format_code(&self, _: &str, _: &str, _: u32) -> Result<Option<String>, String> {
            Err("test".into())
        }
    }
    assert_eq!(
        format_document("```rust\nexample\n```", &Default::default(), &Broken),
        Err(FormatError::Dprint("test".into()))
    );
}
#[test]
fn command_metadata_and_ranking() {
    use lava_core::commands::*;
    for cmd in CommandRegistry.all() {
        assert!(!cmd.label.to_lowercase().contains("dprint"));
        assert!(cmd.keywords.iter().any(|k| !k.is_ascii()));
        assert!(cmd.keywords.iter().any(|k| k.is_ascii()));
    }
    assert_eq!(
        rank_commands("cjk space", true).first().map(|c| c.id),
        Some(CommandId::FormatCjkSpacing)
    );
    assert!(rank_commands("", false).iter().all(|c| !c.desktop_only));
}
#[test]
fn partial_table_selection_does_not_eat_adjacent_lines() -> TestResult {
    let s = "上文\n\n|a|b|\n|-|-|\n|test|c|\n\n下文";
    let r =
        s.find("|a").ok_or("missing table start")?..s.rfind('|').ok_or("missing table end")? + 1;
    let out = apply(
        s,
        format_range(s, r, FormatMode::Full, &Default::default(), &NOOP)?,
    );
    assert_eq!(
        out,
        "上文\n\n| a    | b |\n| ---- | - |\n| test | c |\n\n下文"
    );
    Ok(())
}
#[test]
fn partial_math_selection() -> TestResult {
    let s = "$中文A$";
    let r = 1..s.len() - 1;
    for mode in [
        FormatMode::Full,
        FormatMode::DprintOnly,
        FormatMode::CjkSpacing,
        FormatMode::CjkPunctuation,
    ] {
        assert_eq!(
            format_range(s, r.clone(), mode, &Default::default(), &NOOP)?,
            None
        )
    }
    Ok(())
}
