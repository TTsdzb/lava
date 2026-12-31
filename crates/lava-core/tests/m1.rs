use lava_core::{
    config::VaultConfig, links::*, markdown::*, mermaid::*, syntax::*, theme::RgbColor, vault::*,
};
use std::fs;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn p(s: &str) -> VaultPath {
    let Ok(path) = VaultPath::from_vault_root(s) else {
        panic!("invalid test path {s:?}");
    };
    path
}

#[test]
fn scan_prunes_ignored_entries_counts_assets_and_groups_conflicts() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let r = tmp.path();
    for f in [
        ".stfolder/x.md",
        ".lava.json",
        ".lava-tmp-y.md",
        "private/c.md",
        "notes/z.md",
        "notes/a.md",
        "notes/a.sync-conflict-20261229-213510-7K9P2QX.md",
        "assets-tmp/a.png",
        "assets-tmp/sub/z.mp4",
        "assets-tmp/.syncthing.tmp",
        "assets/b.jpg",
        "z.md",
    ] {
        atomic_write(&r.join(f), b"", None)?;
    }
    let rules = IgnoreRules::new(&["private".into()]);
    let t = scan_vault_tree(r, &rules, "name_asc")?;
    assert_eq!(
        (
            t.note_count,
            t.asset_count,
            t.pending_assets_tmp_count,
            t.conflicts.len()
        ),
        (3, 1, 2, 1)
    );
    assert_eq!(
        t.nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
        ["assets", "notes", "z.md"]
    );
    assert_eq!(t.nodes[0].asset_count, Some(1));
    assert!(t.nodes[1].children[0].has_conflict);
    assert_eq!(
        scan_vault_tree(r, &rules, "name_desc")?.nodes[0].children[0].name,
        "z.md"
    );
    Ok(())
}

#[test]
fn create_and_move_never_clobber_notes() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let r = tmp.path();
    let tracker = SelfWriteTracker::default();
    let d = create_folder(r, &p("/"), "子目录")?;
    assert!(create_folder(r, &d, "..").is_err());
    let mut cfg = VaultConfig::default();
    let n = create_note(r, &d, "a/b", &cfg, Some(&tracker))?;
    assert_eq!(n, p("子目录/a_b.md"));
    let s = fs::read_to_string(n.to_fs_path(r))?;
    assert!(s.ends_with("\n---\n\n# a/b\n"));
    assert!(tracker.is_self_write(&n.to_fs_path(r), s.as_bytes()));
    chrono::NaiveDateTime::parse_from_str(
        &parse_markdown(&s)
            .frontmatter
            .ok_or("missing frontmatter")?
            .date
            .ok_or("missing date")?,
        "%Y-%m-%dT%H:%M:%S",
    )?;
    cfg.frontmatter.auto_create_on_new_note = false;
    let target = create_note(r, &d, "新建", &cfg, None)?;
    assert!(create_note(r, &d, "新建", &cfg, None).is_err());
    assert!(rename_or_move_path(r, &n, &target, &IgnoreRules::default(), None).is_err());
    assert_eq!(fs::read_to_string(target.to_fs_path(r))?, "# 新建\n");
    Ok(())
}

#[test]
fn directory_move_fixes_incoming_self_relative_and_descendants() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let r = tmp.path();
    atomic_write(
        &r.join("a/sub/n.md"),
        b"[a](../z.md) [b](../../b.md#b) [c](#c)",
        None,
    )?;
    fs::write(r.join("b.md"), "[n](/a/sub/n.md#Hi) [x](/abc/n.md)")?;
    let report = rename_or_move_path(r, &p("a"), &p("new name"), &IgnoreRules::default(), None)?;
    assert_eq!((report.updated_notes, report.rewritten_links), (2, 3));
    assert_eq!(
        fs::read_to_string(r.join("new name/sub/n.md"))?,
        "[a](/new%20name/z.md) [b](/b.md#b) [c](#c)"
    );
    assert_eq!(
        fs::read_to_string(r.join("b.md"))?,
        "[n](/new%20name/sub/n.md#Hi) [x](/abc/n.md)"
    );
    fs::write(r.join("bad.md"), [255])?;
    assert!(rename_or_move_path(r, &p("b.md"), &p("y.md"), &IgnoreRules::default(), None).is_err());
    assert!(r.join("b.md").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_blocked() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    std::os::unix::fs::symlink(other.path(), tmp.path().join("escape"))?;
    assert!(create_note(tmp.path(), &p("escape"), "a", &VaultConfig::default(), None).is_err());
    assert!(checked_path(tmp.path(), &p("escape")).is_err());
    assert!(
        scan_vault_tree(tmp.path(), &IgnoreRules::default(), "")?
            .nodes
            .is_empty()
    );
    Ok(())
}

#[test]
fn markdown_heading_identity() {
    let h = slugify_headings(
        "# **Hello**, 世界 !\n\n## Hello 世界\n\n### Hello 世界-1\n\nRésumé + Ω\n---\n",
    );
    assert_eq!(
        h.iter().map(|e| e.anchor.as_str()).collect::<Vec<_>>(),
        ["hello-世界", "hello-世界-1", "hello-世界-1-1", "résumé-Ω"]
    );
    assert_eq!(h[1].line, 3);
}
#[test]
fn exact_destinations_avoid_literals_and_rewrite_definitions() {
    let prefix = "---\na: '[x](z.md)'\n---\n\n~~~\n[x](z.md)\n[id]: z.md\n~~~\n\n    [x](z.md)\n\n`[x](z.md)` $[x](z.md)$\n\n$$[x](z.md)$$\n\n";
    let md = format!(
        "{prefix}[标签](  z.md#中文  \"z.md\") ![图|400|center](<a b.png> 'x') [x](z(1).md)\n\n[ref]: z.md \"标题\"\n"
    );
    let n = p("/notes/n.md");
    let mut map = RewriteMap::new();
    map.insert_directory(p("notes"), p("库"));
    let links = extract_links(&n, &md);
    assert_eq!(links.len(), 4, "{links:?}");
    for l in links {
        assert_eq!(md[l.dest_byte_range], l.raw_dest);
    }
    assert_eq!(
        rewrite_markdown_links(&n, None, &md, &map).content,
        format!(
            "{prefix}[标签](  /库/z.md#中文  \"z.md\") ![图|400|center](</库/a%20b.png> 'x') [x](/库/z%281%29.md)\n\n[ref]: /库/z.md \"标题\"\n"
        )
    );
}

#[test]
fn nested_image_graduation_and_link_move() {
    let mut map = RewriteMap::default();
    map.insert_file(p("assets-tmp/a.jpg"), p("assets/b.avif"));
    map.insert_file(p("here.md"), p("there.md"));
    let result = rewrite_markdown_links(
        &p("a.md"),
        None,
        "[![|320|center](/assets-tmp/a.jpg)](here.md#abc) [web](https://example.org)",
        &map,
    );
    assert_eq!(
        result.content,
        "[![|320|center](/assets/b.avif)](/there.md#abc) [web](https://example.org)"
    );
}

#[test]
fn all_tasks_keep_byte_positions() -> TestResult {
    for state in CheckboxState::ALL {
        let s = format!("中文\r\n\r\n> - [{}] **你好**\r\n", state.to_char());
        let d = parse_markdown(&s);
        let LavaBlock::Blockquote(q) = &d.blocks[1] else {
            panic!("{d:?}")
        };
        let LavaBlock::List { items, .. } = &q[0] else {
            panic!("{q:?}")
        };
        let t = items[0].checkbox.ok_or("missing checkbox")?;
        assert_eq!(t.state, state);
        assert_eq!(Some(t.bracket_byte_offset), s.find('['));
        assert_eq!(
            toggle_checkbox_in_source(&s, t.bracket_byte_offset, state.next_primary_toggle())
                .ok_or("toggle failed")?,
            format!(
                "中文\r\n\r\n> - [{}] **你好**\r\n",
                if state == CheckboxState::Checked {
                    ' '
                } else {
                    'x'
                }
            )
        );
    }
    for at in [0, 1, 3, usize::MAX] {
        assert!(toggle_checkbox_in_source("中[z]", at, CheckboxState::Checked).is_none());
    }
    Ok(())
}

#[test]
fn callouts_aliases_and_nested_content() {
    use CalloutKind::*;
    for (name, expected) in [
        ("note", Note),
        ("Todo", Note),
        ("Info", Info),
        ("tip", Tip),
        ("success", Tip),
        ("check", Tip),
        ("important", Important),
        ("example", Important),
        ("warning", Warning),
        ("danger", Danger),
        ("fail", Danger),
        ("bug", Danger),
        ("error", Danger),
        ("caution", Caution),
        ("question", Question),
        ("faq", Question),
        ("help", Question),
        ("cite", Cite),
        ("summary", Summary),
        ("abstract", Summary),
        ("Quote", Quote),
        ("attention", Attention),
    ] {
        let d = parse_markdown(&format!(
            "> [!{name}]+ 标题\n> 消息\n>\n> > [!warning]-\n> > $$x$$\n>\n> ~~~rust\n> fn f() {{}}\n> ~~~"
        ));
        let LavaBlock::Callout {
            kind,
            fold: CalloutFold::Expanded,
            title,
            children,
            ..
        } = &d.blocks[0]
        else {
            panic!("{d:?}")
        };
        assert_eq!((*kind, title.as_str()), (expected, "标题"));
        assert!(
            matches!(
                &children[..],
                [
                    LavaBlock::Paragraph(_),
                    LavaBlock::Callout {
                        fold: CalloutFold::Collapsed,
                        ..
                    },
                    LavaBlock::CodeBlock { .. }
                ]
            ),
            "{children:?}"
        );
    }
}

#[test]
fn rich_inline_exclusions_and_offsets() {
    use LavaInline::*;
    let s =
        "==高亮== ||黑**幕**|| $x$ `||code||` [==link==](a.md) <span class=\"hidden\">old</span>";
    let doc = parse_markdown(s);
    let LavaBlock::Paragraph(items) = &doc.blocks[0] else {
        panic!()
    };
    assert!(matches!(items[0], Highlight(_)));
    assert!(
        matches!(&items[2],Spoiler{byte_offset,content} if Some(*byte_offset) == s.find("||") && matches!(content[1],Strong(_))),
        "{items:?}"
    );
    assert!(matches!(items[4], Math(_)));
    assert!(matches!(items[6], Code(_)));
    assert!(matches!(&items[8],Link{content,..} if matches!(content[0],Text(_))));
    assert_eq!(
        items.iter().filter(|i| matches!(i, Spoiler { .. })).count(),
        1
    );
}
#[test]
fn block_promotion_and_frontmatter() -> TestResult {
    use LavaBlock::*;
    let doc = parse_note(
        &p("notes/a.md"),
        "---\ntags: [Rust, 中文]\nlast-update: yesterday\ncount: 2\n---\n\n![alt|400|center](a.png)\n\n![视频](../v.mp4)\n\n[音频](a.opus)\n\n$$y$$\n\n~~~mermaid\ngraph LR\n A-->B\n~~~\n\n|a|b|\n|-|-|\n|z|x|\n\nabc[^n]\n\n[^n]: hi",
    );
    let f = doc.frontmatter.ok_or("missing frontmatter")?;
    assert_eq!(f.tags, ["Rust", "中文"]);
    assert_eq!(f.last_update.as_deref(), Some("yesterday"));
    assert_eq!(doc.footnotes.len(), 1);
    assert!(
        matches!(&doc.blocks[0],Paragraph(i) if matches!(&i[0],LavaInline::Image(img) if img.centered&&img.width_px==Some(400.)&&img.alt=="alt"))
    );
    assert!(matches!(&doc.blocks[1],Video{resolved_path:Some(v),..} if v==&p("/v.mp4")));
    assert!(matches!(&doc.blocks[2],Audio{resolved_path:Some(v),..} if v==&p("/notes/a.opus")));
    assert!(matches!(
        &doc.blocks[3..],
        [Math { .. }, Mermaid { .. }, Table { .. }, Paragraph(_)]
    ));
    assert_eq!(
        LavaImage::parse("x", "|center|320", None).width_px,
        Some(320.)
    );
    Ok(())
}

#[test]
fn all_presets_have_rust_tokens() {
    let engine = SyntaxEngine::new();
    let themes = engine.list_themes();
    assert_eq!(themes.len(), 17);
    assert_eq!(themes.iter().filter(|t| t.is_dark).count(), 11);
    for t in themes {
        assert_eq!(
            engine.resolve(&t.id).map(|theme| theme.chrome),
            Some(t.chrome)
        );
        let h = engine.highlight_code(Some("rust"), "fn main() { let n = 42; }\n", &t.id);
        assert!(h.lines[0].iter().any(|s| s.fg != h.chrome.text), "{}", t.id);
        assert_ne!(h.chrome.base, h.chrome.text);
    }
}

#[test]
fn strict_svg_with_cache() -> TestResult {
    let c = RgbColor::parse_hex("#abcdef").ok_or("invalid diagram color")?;
    let theme = DiagramTheme {
        is_dark: false,
        bg: c,
        surface: c,
        text: c,
        border: c,
        primary: c,
        font_family: "Noto Sans CJK SC".into(),
    };
    let source = "flowchart LR\n A[开始] --> B[结束]";
    let svg = MermaidRsRenderer.render_svg(source, &theme)?;
    assert!(svg.contains(
        r#"font-family="Noto Sans CJK SC,Noto Sans SC,PingFang SC,Microsoft YaHei,sans-serif""#
    ));
    let custom = DiagramTheme {
        font_family: "  Custom, , noto sans sc , CUSTOM  ".into(),
        ..theme.clone()
    };
    assert!(MermaidRsRenderer.render_svg(source, &custom)?.contains(
        r#"font-family="Custom,noto sans sc,Noto Sans CJK SC,PingFang SC,Microsoft YaHei,sans-serif""#
    ));
    let dir = tempfile::tempdir()?;
    let old_key = blake3::hash(format!("v1:{theme:?}:{source}").as_bytes());
    fs::write(dir.path().join(format!("{old_key}.svg")), "<svg></svg>")?;
    assert_eq!(
        MermaidRsRenderer.render_cached(dir.path(), source, &theme)?,
        svg
    );
    assert!(svg.contains("<svg") && !svg.contains("<foreignObject"));
    assert!(
        MermaidRsRenderer
            .render_svg("not a diagram", &theme)
            .is_err()
    );
    Ok(())
}

#[test]
fn moved_links_preserve_email_examples_titles_and_exact_fragments() {
    let from = p("a/note.md");
    let to = p("b/moved.md");
    let source = concat!(
        "<name@example.com> <https://example.com/> [page](#abc)\n\n",
        "![封面|center|200](<./海 报.jpg#原始%20锚点>  \"caption )\")\n\n",
        "[跳转](../notes/foo(bar(baz)).md#章节)\n\n",
        "[a]:\n  <../文件 夹/a.md> '保留标题'\n\n",
        "$$\n[公式](./x.md)\n$$\n\n",
        "~~~md\n[code]: a.md\n~~~\n"
    );
    let result = rewrite_markdown_links(&to, Some(&from), source, &RewriteMap::new());
    assert_eq!(result.rewrites, 3, "{}", result.content);
    assert_eq!(
        result.content,
        source
            .replace("./海 报.jpg", "/a/海%20报.jpg")
            .replace(
                "../notes/foo(bar(baz)).md",
                "/notes/foo%28bar%28baz%29%29.md"
            )
            .replace("../文件 夹/a.md", "/文件%20夹/a.md")
    );
}

#[test]
fn standalone_media_lines_split_from_list_items_and_paragraphs() {
    use LavaBlock as B;
    use LavaInline as I;

    let doc = parse_markdown(
        "- `char`: 存放着所有的搭档（包括觉醒）的立绘，其中也包含奇点异象的贴图
- `Default`: 存放着当客户端无法读取立绘、曲包封面等信息时使用的默认图片
- `Fonts`: 存放着客户端使用字体，可以自行变动
  ![Fonts 文件内的字体文件](/assets/ac19774d7bfc9721.avif)
- `img`: 存放着各类的客户端读取的图片文件，如各种样式的背景、note、长条图片
- `layouts`: 存放着一些零散的小贴图，也包含一些未使用、旧版本的贴图",
    );
    let [B::List { items, .. }] = doc.blocks.as_slice() else {
        panic!("expected one list: {:?}", doc.blocks);
    };
    assert_eq!(
        items.iter().map(|i| i.content.len()).collect::<Vec<_>>(),
        [1, 1, 2, 1, 1]
    );
    let [B::Paragraph(text), B::Paragraph(image)] = items[2].content.as_slice() else {
        panic!("expected separate text and image: {:?}", items[2]);
    };
    assert_eq!(
        I::plain_text(text),
        "Fonts: 存放着客户端使用字体，可以自行变动"
    );
    assert!(
        matches!(image.as_slice(), [I::Image(img)] if img.src == "/assets/ac19774d7bfc9721.avif")
    );

    let doc =
        parse_markdown("- 前文\n  ![图](/assets/a.png)\n  后文\n- 视频\n  [播放](/assets/a.mp4)");
    let [B::List { items, .. }] = doc.blocks.as_slice() else {
        panic!("expected one tight list: {:?}", doc.blocks);
    };
    let [
        B::Paragraph(before),
        B::Paragraph(image),
        B::Paragraph(after),
    ] = items[0].content.as_slice()
    else {
        panic!("expected text, image, text: {:?}", items[0]);
    };
    assert_eq!(I::plain_text(before), "前文");
    assert!(matches!(image.as_slice(), [I::Image(_)]));
    assert_eq!(I::plain_text(after), "后文");
    assert!(matches!(
        items[1].content.as_slice(),
        [B::Paragraph(_), B::Video { .. }]
    ));

    let doc = parse_markdown(
        "首行\n换行  \n末行\n[![图](a.png)](a.md) ![图](b.png)\n点击 ![icon](/assets/icon.png) 继续",
    );
    let [
        B::Paragraph(wrapped),
        B::Paragraph(images),
        B::Paragraph(inline),
    ] = doc.blocks.as_slice()
    else {
        panic!("expected three paragraphs: {:?}", doc.blocks);
    };
    assert!(matches!(
        wrapped.as_slice(),
        [
            I::Text(_),
            I::SoftBreak,
            I::Text(_),
            I::HardBreak,
            I::Text(_)
        ]
    ));
    assert!(matches!(images.as_slice(), [I::Link { .. }, I::Image(_)]));
    assert!(matches!(
        inline.as_slice(),
        [I::Text(_), I::Image(_), I::Text(_)]
    ));
}

#[test]
fn media_extensions_and_custom_document_pass() {
    struct AppendRule;
    impl MarkdownExtensionPlugin for AppendRule {
        fn id(&self) -> &'static str {
            "append-rule"
        }
        fn transform_document(&self, doc: &mut LavaDocument, _: &str) {
            doc.blocks.push(LavaBlock::Rule);
        }
    }
    let mut engine = MarkdownEngine::default();
    engine.register(AppendRule);
    engine.register(AppendRule);
    for ext in [
        "MP4", "mov", "mkv", "webm", "m4a", "mp3", "wav", "flac", "ogg", "opus",
    ] {
        let doc = engine.parse(&p("a/n.md"), &format!("![file](./file.{ext})"));
        assert!(matches!(
            doc.blocks.as_slice(),
            [
                LavaBlock::Video { .. } | LavaBlock::Audio { .. },
                LavaBlock::Rule
            ]
        ));
    }
    let code = engine.parse(&p("a/n.md"), "~~~rust linenos\nabc\n~~~");
    assert!(
        matches!(&code.blocks[0],LavaBlock::CodeBlock{language:Some(l),meta,..} if l=="rust" && meta=="linenos")
    );
}
