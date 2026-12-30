//! File operations shared by notes, media, and settings.
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use regex::Regex;
use thiserror::Error;

#[derive(Debug, Error)]
#[error("无法访问 {path}: {source}")]
pub struct VaultIoError {
    pub path: PathBuf,
    #[source]
    pub source: io::Error,
}

struct SelfWriteEntry {
    hash: blake3::Hash,
    recorded: Instant,
}

pub struct SelfWriteTracker {
    entries: Mutex<HashMap<PathBuf, SelfWriteEntry>>,
    ttl: Duration,
}

impl Default for SelfWriteTracker {
    fn default() -> Self {
        Self::with_ttl(Duration::from_secs(3))
    }
}

// Canonicalize the parent because the target may not exist yet, or may be
// a symlink that persist replaces with a regular file.
fn tracker_key(path: &Path) -> PathBuf {
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        && let Ok(dir) = fs::canonicalize(if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        })
    {
        return dir.join(name);
    }
    path.to_owned()
}

impl SelfWriteTracker {
    pub fn with_ttl(ttl: Duration) -> Self {
        Self {
            entries: Mutex::default(),
            ttl,
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, SelfWriteEntry>> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        entries.retain(|_, entry| now.duration_since(entry.recorded) < self.ttl);
        entries
    }

    pub fn record(&self, path: &Path, hash: blake3::Hash) {
        let key = tracker_key(path);
        self.entries().insert(
            key,
            SelfWriteEntry {
                hash,
                recorded: Instant::now(),
            },
        );
    }

    pub fn is_self_write(&self, path: &Path, content: &[u8]) -> bool {
        let key = tracker_key(path);
        let expected = self.entries().get(&key).map(|entry| entry.hash);
        expected.is_some_and(|hash| hash == blake3::hash(content))
    }
}

pub fn atomic_write(
    target: &Path,
    bytes: &[u8],
    tracker: Option<&SelfWriteTracker>,
) -> Result<blake3::Hash, VaultIoError> {
    write_inner(target, bytes, tracker, false).map_err(|source| VaultIoError {
        path: target.to_owned(),
        source,
    })
}

/// Commit a new asset without replacing a concurrent external write.
pub fn atomic_write_new(
    target: &Path,
    bytes: &[u8],
    tracker: Option<&SelfWriteTracker>,
) -> Result<blake3::Hash, VaultIoError> {
    write_inner(target, bytes, tracker, true).map_err(|source| VaultIoError::new(target, source))
}

fn write_inner(
    target: &Path,
    bytes: &[u8],
    tracker: Option<&SelfWriteTracker>,
    create_only: bool,
) -> io::Result<blake3::Hash> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".lava-tmp-")
        .tempfile_in(parent)?;
    temp.write_all(bytes)?;
    temp.flush()?;
    temp.as_file().sync_all()?;

    let hash = blake3::hash(bytes);
    if let Some(tracker) = tracker {
        tracker.record(target, hash);
    }
    let mut delays = [25, 75, 150].into_iter();
    let persist = |file: tempfile::NamedTempFile| {
        if create_only {
            file.persist_noclobber(target)
        } else {
            file.persist(target)
        }
    };
    while let Err(err) = persist(temp) {
        let locked = err.error.kind() == io::ErrorKind::PermissionDenied
            || (cfg!(windows) && matches!(err.error.raw_os_error(), Some(32 | 33)));
        if locked && let Some(delay) = delays.next() {
            std::thread::sleep(Duration::from_millis(delay));
            temp = err.file;
            continue;
        }
        if let Some(tracker) = tracker {
            let key = tracker_key(target);
            let mut entries = tracker.entries();
            if entries.get(&key).is_some_and(|entry| entry.hash == hash) {
                entries.remove(&key);
            }
        }
        return Err(err.error);
    }
    Ok(hash)
}

const NAMES: &[&str] = &[
    ".stfolder",
    ".stversions",
    ".lava.json",
    ".git",
    ".obsidian",
];
const PREFIXES: &[&str] = &[".lava-tmp-", ".syncthing."];

#[derive(Clone, Default, Debug)]
pub struct IgnoreRules {
    custom: Vec<Regex>,
}

impl IgnoreRules {
    /// Match a bare glob at any depth, or a slash-separated glob from the
    /// vault root. '*' and '?' stay inside a component, '**' can cross '/'.
    pub fn new(patterns: &[String]) -> Self {
        let mut custom = Vec::new();
        for pattern in patterns {
            let pattern = pattern.replace('\\', "/");
            let pattern = pattern.trim_end_matches('/');
            if pattern.is_empty() || Self::is_locked_builtin(pattern) {
                continue;
            }
            let mut expr = String::from(if pattern.contains('/') {
                "^"
            } else {
                "(?:^|/)"
            });
            let mut chars = pattern.trim_start_matches('/').chars().peekable();
            while let Some(ch) = chars.next() {
                match ch {
                    '*' if chars.next_if_eq(&'*').is_some() => {
                        expr.push_str(if chars.next_if_eq(&'/').is_some() {
                            "(?:.*/)?"
                        } else {
                            ".*"
                        });
                    }
                    '*' => expr.push_str("[^/]*"),
                    '?' => expr.push_str("[^/]"),
                    _ => expr.push_str(&regex::escape(&ch.to_string())),
                }
            }
            expr.push_str("(?:/|$)");
            if let Ok(regex) = Regex::new(&expr) {
                custom.push(regex);
            }
        }
        Self { custom }
    }

    pub fn is_locked_builtin(pattern: &str) -> bool {
        NAMES.contains(&pattern) || PREFIXES.contains(&pattern.trim_end_matches('*'))
    }

    pub fn should_ignore(&self, rel_path: &str) -> bool {
        let path = rel_path.replace('\\', "/");
        let path = path.trim_start_matches('/');
        path.split('/').any(|part| {
            NAMES.contains(&part) || PREFIXES.iter().any(|prefix| part.starts_with(prefix))
        }) || self.custom.iter().any(|regex| regex.is_match(path))
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ConflictInfo {
    pub base_path: String,
    pub date: String,
    pub time: String,
    pub device_id: String,
    pub conflict_path: String,
}

static CONFLICT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^(.+)\.sync-conflict-([0-9]{8})-([0-9]{6})-([A-Z0-9]{7})(\.[^.]+)?$").ok()
});

pub fn parse_syncthing_conflict(rel_path: &str) -> Option<ConflictInfo> {
    let start = rel_path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let captures = CONFLICT.as_ref()?.captures(&rel_path[start..])?;
    // The legacy platform label also happens to be seven uppercase letters.
    if &captures[4] == "ANDROID" {
        return None;
    }
    chrono::NaiveDate::parse_from_str(&captures[2], "%Y%m%d").ok()?;
    chrono::NaiveTime::parse_from_str(&captures[3], "%H%M%S").ok()?;
    Some(ConflictInfo {
        base_path: format!(
            "{}{}{}",
            &rel_path[..start],
            &captures[1],
            captures.get(5).map_or("", |m| m.as_str())
        ),
        date: captures[2].into(),
        time: captures[3].into(),
        device_id: captures[4].into(),
        conflict_path: rel_path.into(),
    })
}

pub mod ops;
pub mod tree;
pub use ops::*;
pub use tree::*;

impl VaultIoError {
    pub(crate) fn new(path: &Path, source: io::Error) -> Self {
        Self {
            path: path.into(),
            source,
        }
    }
    pub(crate) fn invalid(path: &Path, reason: &str) -> Self {
        Self::new(
            path,
            io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_replaces_without_temp_files() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("nested/a.md");
        let tracker = SelfWriteTracker::default();
        for content in ["first", "更新"] {
            let bytes = content.as_bytes();
            assert_eq!(
                atomic_write(&path, bytes, Some(&tracker))?,
                blake3::hash(bytes)
            );
            assert_eq!(fs::read(&path)?, bytes);
            assert_eq!(
                fs::read_dir(path.parent().ok_or("missing parent directory")?)?.count(),
                1
            );
            assert!(tracker.is_self_write(&path, bytes));
            assert!(!tracker.is_self_write(&path, b"external"));
        }
        assert!(!tracker.is_self_write(&path, b"first"));
        Ok(())
    }

    #[test]
    fn failed_persist_cleans_up() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("folder");
        fs::create_dir(&path)?;
        let tracker = SelfWriteTracker::default();
        assert!(atomic_write(&path, b"a", Some(&tracker)).is_err());
        assert!(!tracker.is_self_write(&path, b"a"));
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn prunes_expired_writes() {
        let tracker = SelfWriteTracker::with_ttl(Duration::ZERO);
        let path = Path::new("note");
        tracker.record(path, blake3::hash(b"x"));
        assert!(!tracker.is_self_write(path, b"x"));
        assert!(
            tracker
                .entries
                .lock()
                .is_ok_and(|entries| entries.is_empty())
        );
    }

    #[test]
    fn locked_and_custom_patterns() {
        let rules =
            IgnoreRules::new(&["cache".into(), "*.bak".into(), "notes/**/draft?.md".into()]);
        for p in NAMES.iter().chain(PREFIXES.iter()) {
            assert!(IgnoreRules::is_locked_builtin(p));
            assert!(rules.should_ignore(&format!("sub/{p}/file")));
        }
        for p in [
            ".lava-tmp-01",
            "a/.syncthing.tmp",
            r"a\cache\file",
            "notes/a.bak",
            "notes/draft2.md",
            "notes/a/b/draft3.md",
        ] {
            assert!(rules.should_ignore(p), "{p}");
        }
        for p in [
            ".gitignore",
            "cache2",
            "a.bak.md",
            "a/draft1.md",
            "notes/draft.md",
        ] {
            assert!(!rules.should_ignore(p), "{p}");
        }
    }

    #[test]
    fn recognizes_only_conflict_filenames() -> Result<(), Box<dyn std::error::Error>> {
        let path = "notes/同步.v1.sync-conflict-20261229-213510-7K9P2QX.md";
        let info = parse_syncthing_conflict(path).ok_or("expected a conflict")?;
        assert_eq!(info.base_path, "notes/同步.v1.md");
        assert_eq!(info.conflict_path, path);
        assert_eq!(info.date, "20261229");
        assert_eq!(info.time, "213510");
        assert_eq!(info.device_id, "7K9P2QX");
        assert_eq!(
            parse_syncthing_conflict("a.sync-conflict-20261229-213510-ABCDEFG")
                .ok_or("expected a conflict without extension")?
                .base_path,
            "a"
        );
        for path in [
            "foo.sync-conflict-20261229-213510-ANDROID.md",
            "dir/.sync-conflict-20261229-213510-7K9P2QX.md",
            ".sync-conflict-20261229-213510-7K9P2QX.md",
            "a.sync-conflict-20261229-213510-abcdefg.md",
            "a.sync-conflict-20261229-213510-ABCDE.md",
            "a.sync-conflict-20261229-213510-7K9P2QX.md/file",
        ] {
            assert!(parse_syncthing_conflict(path).is_none());
        }
        Ok(())
    }

    #[test]
    fn conflict_regex_compiles() {
        assert!(CONFLICT.is_some());
    }
}

pub mod conflict;
pub mod watcher;
pub use conflict::*;
pub use watcher::*;
