use lava_core::{
    completion::*,
    config::EditorEnhancementsConfig,
    editor_ops::*,
    fonts::*,
    links::{LinkTarget, VaultPath, slugify_headings},
    syntax::SyntaxEngine,
};
use std::io::{Cursor, Write};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn path(p: &str) -> VaultPath {
    let Ok(path) = VaultPath::from_vault_root(p) else {
        panic!("invalid test path {p:?}");
    };
    path
}
fn complete(text: &str, cfg: &EditorEnhancementsConfig) -> Vec<CompletionCandidate> {
    let target = path("/notes/foo.md");
    let snapshot = CompletionSnapshot {
        note_paths: vec![target.clone()],
        asset_paths: vec![path("/assets/图 1.png")],
        headings_by_note: [(target, slugify_headings("# Hello world\n# Hello world"))].into(),
    };
    CompletionRegistry::default().provide(&CompletionContext {
        doc_text: text,
        cursor_byte: text.len(),
        trigger: CompletionTrigger::Invoked,
        trigger_char: None,
        current_note: &path("notes/start.md"),
        snapshot: &snapshot,
        enabled: cfg,
    })
}
#[test]
fn latex() {
    let s = "中文😀 $\\fr";
    let items = complete(s, &Default::default());
    assert_eq!(items[0].label, r"\frac");
    assert_eq!(items[0].kind, CompletionKind::Snippet);
    assert_eq!(items[0].insert_text, r"\frac{${1:a}}{${2:b}}");
    for c in [r"\mathfrak", r"\frown", r"\tfrac"] {
        assert!(items.iter().any(|i| i.label == c))
    }
    assert_eq!(&s[items[0].replace_utf8.clone()], r"\fr");
    assert!(complete("~~~\n\\fr", &Default::default()).is_empty());
}
#[test]
fn callouts() {
    let items = complete("> [!", &Default::default());
    assert!(items.len() >= 12 && items.iter().any(|c| c.label == "danger"));
    assert!(complete("hello [!", &Default::default()).is_empty());
}
#[test]
fn paths_and_anchors() {
    let items = |s| complete(s, &Default::default());
    assert_eq!(items("[](/notes/")[0].label, "/notes/foo.md");
    assert_eq!(items("![](")[0].insert_text, "/assets/图%201.png");
    assert_eq!(items("[a](/notes/foo.md#")[1].label, "#hello-world-1");
    assert_eq!(items("# 现在\n\n[](#")[0].label, "#现在");
}
#[test]
fn fence() {
    for s in ["```ru", "~~~ru"] {
        assert_eq!(complete(s, &Default::default())[0].label, "rust")
    }
    assert!(complete("```rust\nfoo\n```", &Default::default()).is_empty())
}
#[test]
fn disable_providers() {
    let config = EditorEnhancementsConfig {
        latex_completion: false,
        code_lang_completion: false,
        path_completion: false,
        callout_completion: false,
        ..Default::default()
    };
    for s in ["```", "[](", "> [!", r"\fr"] {
        assert!(complete(s, &config).is_empty())
    }
}
#[test]
fn paste() {
    let url = "https://example.org";
    let s = "中文😀";
    assert_eq!(
        url_paste_edit(s, 0..s.len(), &format!(" {url}\n"))
            .map(|edit| edit.replacement)
            .as_deref(),
        Some("[中文😀](https://example.org)")
    );
    for (s, paste) in [
        ("", url),
        ("a\nb", url),
        (url, url),
        ("x", "example.org"),
        ("x", "https://"),
        ("x", "http://a b"),
    ] {
        assert_eq!(url_paste_edit(s, 0..s.len(), paste), None)
    }
}
#[test]
fn definitions() -> TestResult {
    let s = "---\ntitle: '[a](x)'\n---\n\n`[b](y)` $[c](z)$ [中文](foo.md) ![pic](/assets/a.jpg) [jump](#go)";
    let get = |needle: &str| {
        let Some(offset) = s.find(needle) else {
            panic!("missing test link {needle:?}");
        };
        definition_link_at(&path("notes/start.md"), s, offset)
    };
    for skip in ["[a]", "[b]", "[c]"] {
        assert!(get(skip).is_none())
    }
    assert_eq!(
        get("中文").ok_or("missing vault link")?.target,
        LinkTarget::Vault {
            path: path("/notes/foo.md"),
            anchor: None
        }
    );
    assert!(get("a.jpg").is_some());
    assert_eq!(
        get("#go").ok_or("missing anchor link")?.target,
        LinkTarget::AnchorOnly("go".into())
    );
    Ok(())
}
fn apply(s: &str, a: TableAction) -> (String, usize) {
    let mut out = s.to_owned();
    let Some(e) = a.edit else {
        panic!("expected table edit for {s:?}");
    };
    out.replace_range(e.range, &e.replacement);
    (out, a.selection.start)
}
#[test]
fn table_navigation() -> TestResult {
    let s = "| a | b |\n| --- | --- |\n| 中\\|文 | 😀 |\n";
    let first = s.find('中').ok_or("missing first cell")?;
    let last = s.find('😀').ok_or("missing last cell")?;
    assert_eq!(
        &s[table_tab_edit(s, first, false)
            .ok_or("missing tab action")?
            .selection],
        "😀"
    );
    assert_eq!(
        &s[table_tab_edit(s, last, true)
            .ok_or("missing tab action")?
            .selection],
        "中\\|文"
    );
    assert_eq!(
        table_tab_edit(s, first, true)
            .ok_or("missing tab action")?
            .selection,
        6..7
    );
    let (new, at) = apply(
        s,
        table_tab_edit(s, last, false).ok_or("missing tab action")?,
    );
    let aligned = "| a      | b  |\n| ------ | -- |\n| 中\\|文 | 😀 |\n";
    assert_eq!(new, format!("{aligned}|        |    |\n"));
    assert_eq!(at, aligned.len() + 2);
    assert_eq!(
        apply(s, table_enter_edit(s, first).ok_or("missing enter action")?).0,
        format!("{s}|  |  |\n")
    );
    assert_eq!(
        apply(
            &new,
            table_enter_edit(&new, at).ok_or("missing enter action")?
        )
        .0,
        format!("{aligned}\n\n")
    );
    assert!(table_tab_edit("| a | b |", 2, false).is_none());
    assert!(table_tab_edit(&format!("~~~\n{s}~~~"), 6, false).is_none());
    Ok(())
}
#[test]
fn incremental() -> TestResult {
    let engine = SyntaxEngine::new();
    let s = format!(
        "# 标题\n\n**bold** [Link](https://example.org)\n\n```rust\n{}let x = 42;\n```\n",
        "// 😀\n".repeat(70)
    );
    let all = engine.highlight_markdown_range(&s, 0, 100, "catppuccin-latte");
    let line = engine.highlight_markdown_range(&s, 75, 75, "catppuccin-latte");
    let start = s.find("let x").ok_or("missing statement")?;
    let end = s.find(";\n").ok_or("missing terminator")? + 1;
    assert_eq!(
        line,
        all.iter()
            .filter(|v| v.range.start >= start && v.range.end <= end)
            .cloned()
            .collect::<Vec<_>>()
    );
    assert!(line.iter().any(|v| v.fg != line[0].fg), "{line:?}");
    for word in ["标题", "bold", "https"] {
        let at = s.find(word).ok_or(word)?;
        assert!(
            all.iter()
                .any(|v| v.range.contains(&at) && (v.bold || v.underline || v.fg != line[1].fg)),
            "{word}: {line:?}"
        )
    }
    Ok(())
}
#[test]
fn scroll() {
    let a = build_scroll_anchors("# A\n\none\n\ntwo\n\n## B\n\nthree\n");
    assert!(a.len() >= 5);
    for l in [0., 1.4, 4., 6.9, 9.] {
        let f = source_line_to_fraction(&a, l);
        assert!((0.0..=1.0).contains(&f));
        assert!((fraction_to_source_line(&a, f) - l).abs() < 0.001)
    }
}
fn archive(name: &str) -> zip::result::ZipResult<Vec<u8>> {
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    let opts = zip::write::SimpleFileOptions::default();
    w.start_file("regular.ttf", opts)?;
    w.write_all(b"font")?;
    if name == "alias" {
        w.add_symlink("alias.ttf", "../bad", opts)?
    } else {
        w.start_file(name, opts)?;
        w.write_all(b"font")?
    }
    Ok(w.finish()?.into_inner())
}
#[test]
fn install() -> TestResult {
    let dir = tempfile::tempdir()?;
    let fonts = dir.path().join(CACHE_SUBDIR);
    let paths = FontManager::extract_font_zip(&archive("sub/font.OTF")?, &fonts)?;
    assert_eq!(FontManager::read_font_files(&paths)?, [b"font", b"font"]);
    assert!(matches!(
        FontManager::detect_maple_mono(None, Some(dir.path())),
        FontStatus::CachedLocal(_)
    ));
    assert_eq!(
        FontManager::detect_maple_mono(Some(&paths[0]), Some(dir.path())),
        FontStatus::CustomPath(paths[0].clone())
    );
    Ok(())
}
#[test]
fn reject_unsafe_archives() -> TestResult {
    let dir = tempfile::tempdir()?;
    for s in [
        "../evil.ttf",
        "inner/../evil.ttf",
        "/bad.ttf",
        "C:\\bad.ttf",
        "alias",
    ] {
        assert!(
            FontManager::extract_font_zip(&archive(s)?, dir.path()).is_err(),
            "{s}"
        );
        assert!(!dir.path().join("regular.ttf").exists())
    }
    Ok(())
}

#[test]
fn table_padding_and_header_insertion_preserve_crlf() -> TestResult {
    let header = "| a | b |\r\n|:---|---:|\r\n";
    let s = format!("{header}|  甲 |  乙 |\r\n");
    let before_b = s.find('乙').ok_or("missing second cell")? - 2;
    assert_eq!(
        &s[table_tab_edit(&s, before_b, true)
            .ok_or("missing tab action")?
            .selection],
        "甲"
    );
    for tail in ["", "\r\nnext", "|  甲 |  乙 |\r\n"] {
        let text = format!("{header}{tail}");
        let (new, pos) = apply(
            &text,
            table_enter_edit(&text, 2).ok_or("missing enter action")?,
        );
        assert_eq!(new, format!("{header}|  |  |\r\n{tail}"));
        assert_eq!(pos, header.len() + 2);
    }
    Ok(())
}

#[test]
fn reference_link_usage_and_definition_are_navigable() -> TestResult {
    let text = "[🎨][id]\n\n[id]: /notes/a.md";
    for needle in ["🎨", "/notes"] {
        let link = definition_link_at(
            &path("/notes/start.md"),
            text,
            text.find(needle).ok_or(needle)?,
        )
        .ok_or("missing reference link")?;
        assert!(matches!(link.target, LinkTarget::Vault { .. }));
        assert!(text[link.underline_utf8_range].contains(needle));
    }
    Ok(())
}

#[test]
fn markdown_checkpoints_invalidate_on_edit_and_theme_change() {
    let engine = SyntaxEngine::new();
    let s = format!("~~~rust\n{}let x = 1;\n~~~\n", "// 中\n".repeat(130));
    let plain = s.replacen("~~~rust", "## 标题", 1);
    let fresh = SyntaxEngine::new();
    let fenced = engine.highlight_markdown_range(&s, 131, 131, "github-dark");
    let edited = engine.highlight_markdown_range(&plain, 131, 131, "github-dark");
    assert_eq!(
        edited,
        fresh.highlight_markdown_range(&plain, 131, 131, "github-dark")
    );
    assert_ne!(fenced, edited);
    let light = engine.highlight_markdown_range(&plain, 131, 131, "github-light");
    assert_ne!(light, edited);
    assert_eq!(
        light,
        fresh.highlight_markdown_range(&plain, 131, 131, "github-light")
    );
}
