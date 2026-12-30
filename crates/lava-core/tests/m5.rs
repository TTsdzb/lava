use lava_core::{
    index::*,
    links::VaultPath,
    syntax::{SyntaxEngine, SyntaxThemeProvider},
    theme::*,
    vault::{
        self, HunkChoice::*, IgnoreRules, LineOrigin, SelfWriteTracker, VaultWatcher,
        build_merged_preview, compute_conflict_hunks,
    },
};
use std::{
    fs,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn bilingual_search() -> Test {
    let mut index = VaultIndex::default();
    for n in 0..1000 {
        let dir = if n % 2 == 0 { "notes" } else { "notes-more" };
        index.upsert_note(
            VaultPath::from_vault_root(&format!("{dir}/{n}.md"))?,
            format!("# Rust {n}\n\n😀 原子写入 Rust 与 rust · École\n"),
            None,
        );
    }
    let mut q = SearchQuery {
        pattern: "原子写入 rust".into(),
        ..Default::default()
    };
    let start = Instant::now();
    let found = index.search(&q)?;
    let elapsed = start.elapsed();
    eprintln!("1,000 bilingual notes: {elapsed:?}");
    assert!(elapsed < Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 20 }));
    assert_eq!((found.total_notes, found.total_matches), (1000, 1000));
    for group in found.groups {
        let h = &group.hits[0];
        assert_eq!(h.line, 3);
        assert_eq!(&h.snippet[h.snippet_match_range.clone()], "原子写入 Rust");
        assert_eq!(
            &index.notes()[&group.path].content[h.byte_range.clone()],
            "原子写入 Rust"
        );
    }
    q.dir_prefix = Some(VaultPath::from_vault_root("/notes/")?);
    assert_eq!(index.search(&q)?.total_notes, 500);
    q.case_sensitive = true;
    assert_eq!(index.search(&q)?.total_matches, 0);
    q.pattern = "原子.*?Rust".into();
    q.use_regex = true;
    assert_eq!(index.search(&q)?.total_matches, 500);
    q.pattern = "[".into();
    assert!(matches!(
        index.search(&q),
        Err(SearchError::InvalidRegex(_))
    ));
    let q = SearchQuery {
        pattern: "école".into(),
        ..Default::default()
    };
    assert_eq!(index.search(&q)?.total_notes, 1000);
    assert_eq!(find_matches_in_text("École école", &q)?, vec![0..6, 7..13]);
    Ok(())
}
#[test]
fn disk_snapshot_and_resume() -> Test {
    let dir = tempfile::tempdir()?;
    let cache = tempfile::tempdir()?;
    let root = dir.path();
    let rules = IgnoreRules::default();
    let load = || VaultIndex::load_or_build(root, &rules, cache.path());
    fs::write(root.join("a.md"), "# 中文")?;
    fs::write(root.join("b.md"), "B")?;
    let index = load()?;
    let file = index_cache_path(root, cache.path());
    assert!(fs::read(&file)?.starts_with(b"LAVAIDX1\n"));
    let cached = load()?;
    assert_eq!(cached.notes().len(), 2);
    assert_eq!(
        reconcile_vault(root, &rules, &index)?,
        VaultReconcileDiff::default()
    );
    fs::write(root.join("a.md"), "# Changed")?;
    fs::remove_file(root.join("b.md"))?;
    fs::write(root.join("c.md"), "[A](a.md)")?;
    let diff = reconcile_vault(root, &rules, &cached)?;
    assert_eq!(diff.changed_notes.len(), 2);
    assert_eq!(diff.removed_notes, [VaultPath::from_vault_root("b.md")?]);
    let updated = load()?;
    let a = VaultPath::from_vault_root("a.md")?;
    assert_eq!(updated.notes().len(), 2);
    assert_eq!(updated.notes()[&a].headings[0].text, "Changed");
    assert_eq!(updated.backlinks_for(&a).len(), 1);
    fs::write(file, b"bad snapshot")?;
    assert_eq!(load()?.notes().len(), 2);
    Ok(())
}
#[test]
fn live_backlinks() -> Test {
    let mut index = VaultIndex::default();
    let target = VaultPath::from_vault_root("note.md")?;
    let source = VaultPath::from_vault_root("source.md")?;
    index.upsert_note(
        source.clone(),
        "\n参见 [**笔记**](note.md#top) 和 [链接](/note.md)。".into(),
        None,
    );
    let hits = index.backlinks_for(&target);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].line, 2);
    assert_eq!(hits[0].target_anchor.as_deref(), Some("top"));
    assert_eq!(hits[0].link_label, "笔记");
    assert_eq!(hits[0].snippet_before, "参见 ");
    assert_eq!(hits[0].snippet_after, " 和 链接。");
    index.upsert_note(source.clone(), "[Go](note.md)".into(), None);
    assert_eq!(index.backlinks_for(&target).len(), 1);
    index.remove_note(&source);
    assert!(index.backlinks_for(&target).is_empty());
    Ok(())
}
#[test]
fn coalesces_external_changes() -> Test {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let tracker = Arc::new(SelfWriteTracker::default());
    let (tx, rx) = mpsc::channel();
    let _watch = VaultWatcher::start(
        root,
        IgnoreRules::default(),
        tracker.clone(),
        move |batch| {
            let _ = tx.send(batch);
        },
    )?;
    let path = root.join("note.md");
    vault::atomic_write(&path, b"my write", Some(&tracker))?;
    fs::write(root.join(".syncthing.abc.tmp"), "ignore")?;
    assert!(rx.recv_timeout(Duration::from_millis(650)).is_err());
    fs::write(&path, "external")?;
    fs::write(
        root.join("note.sync-conflict-20261229-213510-7K9P2QX.md"),
        "copy",
    )?;
    let (mut external, mut conflict) = (false, false);
    while !external || !conflict {
        let batch = rx.recv_timeout(Duration::from_secs(7))?;
        external |= batch
            .changed_notes
            .contains(&VaultPath::from_vault_root("note.md")?);
        conflict |= batch.conflicts_changed;
    }
    Ok(())
}
#[test]
fn exact_05b_merge() {
    let start = format!("{}## 写盘与外部同步协作\n", "context\n".repeat(11));
    let mid = format!(
        "临时媒体统一暂存至 /assets-tmp/ 目录。\n{}## 媒体哈希去重策略\n",
        "context\n".repeat(11)
    );
    let end = "保留失败转码原文件并在队列中提供重试入口。";
    let first = "tmp.write_all(normalized.as_bytes())?;\ntmp.persist_with_retry(path, 3)?;\n// Windows 文件锁重试 3 次 (50ms)\n";
    let second = "使用 BLAKE3 前 16 位十六进制字符平铺存入 /assets/。\n";
    let a = format!("{start}tmp.write_all(data)?;\ntmp.persist(path)?;\n{mid}{second}{end}");
    let b = format!("{start}{first}{mid}使用 SHA-256 前 12 位存入 /assets/。\n{end}");
    let hunks = compute_conflict_hunks(&a, &b);
    assert_eq!(hunks.len(), 2);
    let result = build_merged_preview(&a, &b, &hunks, &[AcceptRemote, KeepLocal]);
    assert_eq!(result.text, format!("{start}{first}{mid}{second}{end}"));
    for (i, line) in result.line_origins.iter().enumerate() {
        assert_eq!(line.line, i + 1);
        assert_eq!(
            line.origin,
            match i + 1 {
                13..=15 => LineOrigin::Remote,
                29 => LineOrigin::Local,
                _ => LineOrigin::Context,
            }
        );
    }
    for (old, new) in [
        ("", "x\r\n"),
        ("a\nb\n", "a\n"),
        ("a", "a\n"),
        ("a\nb\n", "x\na\nb"),
    ] {
        let diff = compute_conflict_hunks(old, new);
        assert_eq!(build_merged_preview(old, new, &diff, &[]).text, old);
        assert_eq!(
            build_merged_preview(old, new, &diff, &vec![AcceptRemote; diff.len()]).text,
            new
        );
    }
}
#[test]
fn image_seeds() -> Test {
    for rgb in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
        let img = image::RgbImage::from_pixel(256, 160, image::Rgb(rgb));
        let mut buf = std::io::Cursor::new(vec![]);
        img.write_to(&mut buf, image::ImageFormat::Png)?;
        let seed = extract_monet_seeds_from_bytes(buf.get_ref())?[0];
        assert_eq!([seed.r, seed.g, seed.b], rgb);
    }
    assert!(extract_monet_seeds_from_bytes(b"bad").is_err());
    Ok(())
}
#[test]
fn syntax_isolation() {
    let engine = SyntaxEngine::shared();
    let palettes = || {
        engine
            .list_themes()
            .into_iter()
            .map(|t| {
                (
                    t.chrome,
                    engine.highlight_code(Some("rust"), "fn main() {}", &t.id),
                )
            })
            .collect::<Vec<_>>()
    };
    let baseline = palettes();
    assert_eq!(baseline.len(), 17);
    for preset in MonetSeedPreset::ALL {
        for dark in [false, true] {
            let _scheme = material_colors::scheme::variant::SchemeTonalSpot::new(
                material_colors::color::Rgb::from(preset.color()).into(),
                dark,
                None,
            );
            assert_eq!(palettes(), baseline);
        }
    }
}

#[test]
fn draft_overlay_never_leaks_into_snapshot() -> Test {
    let root = tempfile::tempdir()?;
    let cache = tempfile::tempdir()?;
    let rules = IgnoreRules::default();
    let source = VaultPath::from_vault_root("source.md")?;
    let target = VaultPath::from_vault_root("target.md")?;
    fs::write(source.to_fs_path(root.path()), "saved")?;
    let load = || VaultIndex::load_or_build(root.path(), &rules, cache.path());
    let mut index = load()?;
    let q = SearchQuery {
        pattern: "draft".into(),
        ..Default::default()
    };
    index.set_draft(source.clone(), Some("[draft](target.md)".into()));
    assert_eq!(index.search(&q)?.total_matches, 1);
    assert_eq!(index.backlinks_for(&target).len(), 1);
    index.save_cache(root.path(), cache.path())?;
    assert_eq!(load()?.search(&q)?.total_matches, 0);
    fs::write(source.to_fs_path(root.path()), "external change")?;
    index.refresh(root.path(), &rules)?;
    assert_eq!(index.search(&q)?.total_matches, 1);
    index.set_draft(source.clone(), None);
    assert!(index.backlinks_for(&target).is_empty());
    assert_eq!(index.notes()[&source].content, "external change");
    Ok(())
}

#[test]
fn backlink_references_point_to_each_use() -> Test {
    let mut index = VaultIndex::default();
    let target = VaultPath::from_vault_root("note.md")?;
    let source = VaultPath::from_vault_root("source.md")?;
    let text = "首处 [别名][ref]。\n\n另见 [ref]。\n\n[ref]: note.md#section\n[unused]: note.md";
    index.upsert_note(source, text.into(), None);
    let hits = index.backlinks_for(&target);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].link_label, "别名");
    assert_eq!(hits[1].link_label, "ref");
    assert_eq!(hits[1].line, 3);
    assert_eq!(&text[hits[0].byte_range.clone()], "[别名][ref]");
    Ok(())
}
