use super::{IgnoreRules, SelfWriteTracker, checked_path, parse_syncthing_conflict};
pub use crate::index::{VaultReconcileDiff, reconcile_vault};
use crate::links::VaultPath;
use notify::{Config, PollWatcher, RecursiveMode};
use notify_debouncer_full::{
    DebounceEventResult, RecommendedCache, new_debouncer, new_debouncer_opt,
};
use std::{collections::BTreeSet, fs, path::Path, sync::Arc, time::Duration};

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct VaultFsBatch {
    pub changed_notes: Vec<VaultPath>,
    pub removed_notes: Vec<VaultPath>,
    pub config_changed: bool,
    pub conflicts_changed: bool,
    pub assets_tmp_changed: bool,
    pub tree_changed: bool,
}
impl VaultFsBatch {
    fn collect(
        root: &Path,
        ignore: &IgnoreRules,
        tracker: &SelfWriteTracker,
        events: DebounceEventResult,
    ) -> Self {
        let mut batch = Self::default();
        let Ok(events) = events else {
            // Overflow or a missed rename requires a fresh metadata walk.
            batch.tree_changed = true;
            batch.config_changed = true;
            return batch;
        };
        let mut paths = BTreeSet::new();
        for event in events {
            if event.need_rescan() {
                batch.tree_changed = true;
                batch.config_changed = true
            }
            if event.kind.is_access() {
                continue;
            }
            for path in &event.paths {
                if let Ok(p) = VaultPath::from_fs_path(root, path) {
                    paths.insert(p);
                }
            }
        }
        for path in paths {
            let name = path.as_str();
            let config = name == "/.lava.json";
            if !config && ignore.should_ignore(name) {
                continue;
            }
            let disk = path.to_fs_path(root);
            if name == "/assets-tmp" || name.starts_with("/assets-tmp/") {
                batch.assets_tmp_changed = true;
            } else if parse_syncthing_conflict(name).is_some() {
                batch.conflicts_changed = true;
            } else if config || (path.is_note() && !name.starts_with("/assets/") && !disk.is_dir())
            {
                let exists = checked_path(root, &path).is_ok();
                if exists && fs::read(&disk).is_ok_and(|b| tracker.is_self_write(&disk, &b)) {
                    continue;
                }
                if config {
                    batch.config_changed = true;
                    continue;
                }
                if exists {
                    batch.changed_notes.push(path);
                    continue;
                } else {
                    batch.removed_notes.push(path)
                }
            }
            batch.tree_changed = true;
        }
        batch
    }
}

/// Dropping the handle stops both the watcher and its debounce thread.
pub struct VaultWatcher {
    _guard: Box<dyn Send>,
    pub polling: bool,
}
impl VaultWatcher {
    pub fn start(
        root: &Path,
        ignore: IgnoreRules,
        tracker: Arc<SelfWriteTracker>,
        emit: impl Fn(VaultFsBatch) + Send + Sync + 'static,
    ) -> notify::Result<Self> {
        let root = root.canonicalize()?;
        let watched = root.clone();
        let emit = Arc::new(emit);
        let handler = move |events| {
            let batch = VaultFsBatch::collect(&watched, &ignore, &tracker, events);
            if batch != VaultFsBatch::default() {
                emit(batch)
            }
        };
        let delay = Duration::from_millis(300);
        if let Ok(mut native) = new_debouncer(delay, None, handler.clone())
            && native.watch(&root, RecursiveMode::Recursive).is_ok()
        {
            return Ok(Self {
                _guard: Box::new(native),
                polling: false,
            });
        }
        let mut poll = new_debouncer_opt::<_, PollWatcher, _>(
            delay,
            None,
            handler,
            RecommendedCache::new(),
            Config::default()
                .with_poll_interval(Duration::from_secs(5))
                .with_compare_contents(true),
        )?;
        poll.watch(root, RecursiveMode::Recursive)?;
        Ok(Self {
            _guard: Box::new(poll),
            polling: true,
        })
    }
}
