use super::*;
use media::{GraduationResult, MIN_TMP_AGE};
use std::sync::mpsc;

impl MediaStore {
    pub fn scan_assets_tmp(self) {
        self.scan_with_min_age(MIN_TMP_AGE)
    }
    pub fn scan_with_min_age(self, min_age: Duration) {
        if os() == nsh_core::platform::Os::Android
            || self.state.busy.get()
            || self.state.orphan_scanning.get()
        {
            return;
        }
        self.state.busy.set(true);
        self.task(async move |g| {
            if self.scan_pass(g, min_age, false).await && !min_age.is_zero() {
                // Revisit young files once, without retrying failures automatically.
                timer(min_age).await;
                if self.current(g) && !self.state.busy.get() && !self.state.orphan_scanning.get() {
                    self.state.busy.set(true);
                    self.scan_pass(g, min_age, true).await;
                }
            }
        });
    }

    async fn scan_pass(self, g: u64, min_age: Duration, only_new: bool) -> bool {
        let Some(root) = self.vault.root() else {
            self.state.busy.set(false);
            return false;
        };
        let result =
            blocking(move || media::list_graduatable_tmp_assets(&root, SystemTime::now(), min_age))
                .await;
        if !self.current(g) {
            return false;
        }
        let mut candidates = match result
            .map_err(|e| e.to_string())
            .and_then(|v| v.map_err(|e| e.to_string()))
        {
            Ok(items) => items,
            Err(e) => {
                self.state.busy.set(false);
                self.vault.workspace().toast(e);
                return false;
            }
        };
        let rules = self.vault.ignore();
        candidates.retain(|c| !rules.should_ignore(c.vault_path.as_str()));
        self.vault.refresh();
        let young = self.vault.pending_assets_tmp_count() > candidates.len();
        self.state.queue.update(|queue| {
            if !only_new {
                queue.clear()
            }
            for c in candidates {
                if only_new
                    && queue.iter().any(|item| {
                        item.vault_path == c.vault_path
                            && !matches!(item.status, MediaStatus::Done(_))
                    })
                {
                    continue;
                }
                queue.push(MediaQueueItem {
                    file_name: c.file_name,
                    vault_path: c.vault_path,
                    status: MediaStatus::Queued,
                });
            }
        });
        self.process_queue(g).await;
        young
    }
    pub fn retry(self, name: &str) {
        self.enqueue(|item| {
            item.file_name == name
                && matches!(
                    item.status,
                    MediaStatus::WaitingFfmpeg | MediaStatus::Failed(_)
                )
        })
    }
    fn enqueue(self, predicate: impl Fn(&MediaQueueItem) -> bool) {
        self.state.queue.update(|queue| {
            for item in queue.iter_mut().filter(|i| predicate(i)) {
                item.status = MediaStatus::Queued
            }
        });
        if !self.state.busy.get() {
            self.state.busy.set(true);
            self.task(async move |g| self.process_queue(g).await);
        }
    }

    pub fn select_ffmpeg(self) {
        self.task(async move |g| {
            let result = file_dialog()
                .title("选择 ffmpeg 可执行文件")
                .open_file()
                .await;
            if !self.current(g) {
                return;
            }
            let path = match result {
                Ok(Some(path)) if path.is_file() => path,
                Ok(None) => return,
                _ => {
                    self.vault.workspace().toast("无法访问 ffmpeg 路径。");
                    return;
                }
            };
            let candidate = path.clone();
            let valid = blocking(move || media::is_ffmpeg_executable(&candidate)).await;
            if !self.current(g) {
                return;
            }
            if !matches!(valid, Ok(true)) {
                self.vault
                    .workspace()
                    .toast("所选文件不是可用的 ffmpeg 可执行文件。");
                return;
            }
            if self.vault.set_ffmpeg_path(path) {
                self.state.missing_ffmpeg.set(false);
                self.enqueue(|i| i.status == MediaStatus::WaitingFfmpeg)
            }
        });
    }

    fn status(self, index: usize, status: MediaStatus) {
        self.state.queue.update(|items| {
            if let Some(item) = items.get_mut(index) {
                item.status = status
            }
        });
    }

    // A single writer per vault also prevents two rewrite passes racing.
    async fn process_queue(self, g: u64) {
        let vault = self.vault;
        let ws = vault.workspace();
        while self.current(g) {
            let Some((index, name)) = self.state.queue.with(|q| {
                q.iter()
                    .enumerate()
                    .find(|(_, i)| i.status == MediaStatus::Queued)
                    .map(|(n, i)| (n, i.file_name.clone()))
            }) else {
                break;
            };
            let Some(root) = vault.root() else { break };
            let cfg = vault.vault_config().media;
            let exe = vault.device_config().ffmpeg_path;
            let rules = vault.ignore();
            let tracker = vault.tracker();
            self.status(index, MediaStatus::Running(0.));
            let (tx, rx) = mpsc::channel();
            let poll = set_interval(Duration::from_millis(100), move || {
                if self.current(g)
                    && let Some(p) = rx.try_iter().last()
                {
                    self.status(index, MediaStatus::Running(p))
                }
            });
            let result = blocking(move || {
                media::graduate_tmp_asset(
                    &root,
                    &name,
                    &cfg,
                    &rules,
                    exe.as_deref(),
                    Some(&tracker),
                    &mut |n| {
                        let _ = tx.send(n);
                    },
                )
            })
            .await;
            poll.cancel();
            if !self.current(g) {
                return;
            }
            let status = match result {
                Ok(GraduationResult::Graduated {
                    old_path,
                    new_path,
                    rewritten_links,
                    ..
                }) => {
                    while self.current(g) && ws.is_composing() {
                        timer(Duration::from_millis(50)).await;
                    }
                    if !self.current(g) {
                        return;
                    }
                    ws.graduate_links(&old_path, &new_path);
                    ws.toast(format!("媒体处理完成，已更新 {rewritten_links} 处引用。"));
                    MediaStatus::Done(new_path)
                }
                Ok(GraduationResult::WaitingFfmpeg) => {
                    self.state.missing_ffmpeg.set(true);
                    MediaStatus::WaitingFfmpeg
                }
                Ok(
                    GraduationResult::Failed { error }
                    | GraduationResult::RewriteFailed { error, .. },
                ) => MediaStatus::Failed(error.to_string()),
                Err(e) => MediaStatus::Failed(e.to_string()),
            };
            if let MediaStatus::Failed(error) = &status {
                ws.toast(format!("媒体处理失败 · {error}"))
            }
            self.status(index, status);
            vault.refresh();
        }
        if self.current(g) {
            self.state.busy.set(false);
            if vault.pending_assets_tmp_count() == 0 {
                self.state.queue_open.set(false)
            }
        }
    }
}
