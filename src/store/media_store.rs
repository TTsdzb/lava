use super::{VaultStore, WorkspaceMode};
use crate::platform;
use lava_core::{
    links::VaultPath,
    media::{self, IngestTarget, OrphanAsset},
};
use nsh_core::{
    picker::{FilePickRequest, PickRequest, PickedFile, PickedStatus},
    prelude::*,
};
use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

mod cleanup;
#[cfg(not(target_os = "android"))]
mod queue;

#[derive(Debug, Clone, PartialEq)]
pub enum MediaStatus {
    Pending,
    Queued,
    Running(f32),
    Done(VaultPath),
    WaitingFfmpeg,
    Failed(String),
}
#[derive(Debug, Clone, PartialEq)]
pub struct MediaQueueItem {
    pub file_name: String,
    pub vault_path: VaultPath,
    pub status: MediaStatus,
}
#[derive(Clone)]
pub struct OrphanSelection {
    pub asset: OrphanAsset,
    pub selected: bool,
}
#[derive(Clone, Copy)]
pub(crate) struct MediaState {
    owner: Stored<Owner>,
    generation: Stored<u64>,
    pub queue: Signal<Vec<MediaQueueItem>>,
    pub busy: Signal<bool>,
    pub queue_open: Signal<bool>,
    pub missing_ffmpeg: Signal<bool>,
    pub orphan_open: Signal<bool>,
    pub orphan_scanning: Signal<bool>,
    pub orphans: Signal<Vec<OrphanSelection>>,
    pub picker_open: Signal<bool>,
}
impl MediaState {
    pub(super) fn new() -> Self {
        Self {
            owner: stored(Owner::current()),
            generation: stored(0),
            queue: signal(Vec::new()),
            busy: signal(false),
            queue_open: signal(false),
            missing_ffmpeg: signal(false),
            orphan_open: signal(false),
            orphan_scanning: signal(false),
            orphans: signal_with(vec![], SignalEquals::Never),
            picker_open: signal(false),
        }
    }
}
#[derive(Clone, Copy)]
pub struct MediaStore {
    pub(super) vault: VaultStore,
    pub(crate) state: MediaState,
}
enum Input {
    Path(PathBuf),
    Bytes(String, Vec<u8>),
}

impl MediaStore {
    fn current(self, g: u64) -> bool {
        self.state.generation.try_with(|v| *v) == Some(g)
    }
    fn task(self, job: impl AsyncFnOnce(u64) + 'static) {
        let g = self.state.generation.get();
        self.state.owner.get().run(|| {
            spawn(async move {
                if self.current(g) {
                    job(g).await
                }
            })
        });
    }
    pub(super) fn vault_opened(self) {
        let state = self.state;
        state.generation.with(|g| *g += 1);
        for flag in [
            state.queue_open,
            state.busy,
            state.missing_ffmpeg,
            state.orphan_open,
            state.orphan_scanning,
            state.picker_open,
        ] {
            flag.set(false)
        }
        state.queue.set(vec![]);
        state.orphans.set(vec![]);
        #[cfg(not(target_os = "android"))]
        if os() != nsh_core::platform::Os::Android
            && self
                .vault
                .vault_config()
                .media
                .auto_transcode_tmp_on_desktop
            && self.vault.pending_assets_tmp_count() > 0
        {
            self.scan_assets_tmp()
        }
    }
    pub(crate) fn pending_items(self) -> Vec<MediaQueueItem> {
        let tree = self.vault.tree();
        self.state.queue.with(|queue| {
            let by_path: std::collections::HashMap<_, _> =
                queue.iter().map(|i| (&i.vault_path, i)).collect();
            tree.pending_asset_paths
                .iter()
                .map(|path| {
                    by_path
                        .get(path)
                        .map(|i| (*i).clone())
                        .unwrap_or_else(|| MediaQueueItem {
                            vault_path: path.clone(),
                            file_name: path.as_str().trim_start_matches("/assets-tmp/").to_owned(),
                            status: MediaStatus::Pending,
                        })
                })
                .collect()
        })
    }
    pub fn missing_ffmpeg(self) -> bool {
        self.state.missing_ffmpeg.get()
    }
    pub fn decode_avif_fallback(self, disk_path: PathBuf, on_ready: impl FnOnce(String) + 'static) {
        let cache =
            nsh_core::cache_dir().unwrap_or_else(|| std::env::temp_dir().join("lava-cache"));
        self.task(async move |g| {
            let result =
                blocking(move || media::decode_avif_to_cached_png(&disk_path, &cache)).await;
            if self.current(g)
                && let Ok(Ok(path)) = result
            {
                on_ready(platform::file_url(&path))
            }
        });
    }
    pub fn insert_paths(self, uris: &[String]) {
        let paths = uris
            .iter()
            .filter_map(|uri| {
                nsh_core::access::file_url_path(uri).or_else(|| {
                    let path = PathBuf::from(uri);
                    path.is_absolute().then_some(path)
                })
            })
            .collect();
        self.insert_files(paths);
    }
    pub fn insert_files(self, paths: Vec<PathBuf>) {
        self.insert(paths.into_iter().map(Input::Path).collect())
    }
    pub fn insert_bytes(self, name: String, bytes: Vec<u8>) {
        self.insert(vec![Input::Bytes(name, bytes)])
    }
    pub(crate) fn insert_picked(self, files: &[PickedFile]) {
        let mut inputs = vec![];
        for file in files {
            if file.status == PickedStatus::Read {
                inputs.push(Input::Bytes(file.name.clone(), file.data.to_vec()))
            } else {
                self.vault
                    .workspace()
                    .toast(format!("无法读取 {}", file.name))
            }
        }
        self.insert(inputs)
    }
    pub(crate) fn paste(self, e: &PasteEvent) {
        if !e.files.is_empty() {
            self.insert(
                e.files
                    .iter()
                    .map(|f| Input::Bytes(f.name.clone(), f.data.clone()))
                    .collect(),
            );
        } else if !e.uris.is_empty() {
            self.insert_paths(&e.uris)
        } else if !e.too_large.is_empty() {
            self.vault
                .workspace()
                .toast("剪贴板文件过大，请从文件选择器插入。")
        } else {
            self.task(async move |g| {
                let files = clipboard_files().await;
                if !self.current(g) {
                    return;
                }
                if !files.is_empty() {
                    self.insert_paths(&files)
                } else if let Some(image) = clipboard_image().await
                    && self.current(g)
                {
                    match fetch(image.url).await {
                        Ok(response) if self.current(g) && response.ok() => {
                            self.insert_bytes("剪贴板.png".into(), response.body)
                        }
                        _ if self.current(g) => {
                            self.vault.workspace().toast("无法读取剪贴板图片。")
                        }
                        _ => {}
                    }
                }
            })
        }
    }
    pub fn pick(self) {
        let ws = self.vault.workspace();
        if ws.active_tab().is_none() {
            return;
        }
        if ws.mode() == WorkspaceMode::Reading {
            ws.set_mode(WorkspaceMode::Edit)
        }
        if os() == nsh_core::platform::Os::Android {
            self.state.picker_open.set(true);
            return;
        }
        self.task(async move |g| {
            let result = file_dialog().title("插入媒体文件").open_files().await;
            if self.current(g) {
                match result {
                    Ok(files) => self.insert_files(files),
                    Err(e) => ws.toast(e),
                }
            }
        });
    }
    pub(crate) fn mobile_pick(self, images: bool) {
        self.state.picker_open.set(false);
        self.task(async move |g| {
            let files = if images {
                let mut request = PickRequest::new(true, 0);
                request.format = nsh_core::picker::PickFormat::Current;
                pick_images(request).await
            } else {
                pick_files(FilePickRequest::new(true, 0)).await
            };
            if self.current(g) {
                self.insert_picked(&files)
            }
        });
    }
    fn insert(self, inputs: Vec<Input>) {
        let vault = self.vault;
        let ws = vault.workspace();
        let (Some(root), Some(note)) = (vault.root(), ws.active_tab()) else {
            return;
        };
        if inputs.is_empty() {
            return;
        }
        let cfg = vault.vault_config().media;
        let ffmpeg = vault.device_config().ffmpeg_path;
        let tracker = vault.tracker();
        let target = if os() == nsh_core::platform::Os::Android {
            IngestTarget::MobileTmp
        } else {
            IngestTarget::platform_default()
        };
        self.task(async move |g| {
            let result = blocking(move || {
                inputs
                    .into_iter()
                    .map(|input| match input {
                        Input::Path(path) => media::ingest_media_file(
                            &root,
                            &path,
                            target,
                            &cfg,
                            ffmpeg.as_deref(),
                            Some(&tracker),
                        ),
                        Input::Bytes(name, data) => media::ingest_media_bytes(
                            &root,
                            &data,
                            &name,
                            target,
                            &cfg,
                            ffmpeg.as_deref(),
                            Some(&tracker),
                        ),
                    })
                    .collect::<Vec<_>>()
            })
            .await;
            if !self.current(g) {
                return;
            }
            let Ok(items) = result else {
                ws.toast("无法处理媒体。");
                return;
            };
            let mut embeds = vec![];
            for item in items {
                match item {
                    Ok(saved) => {
                        if saved.missing_ffmpeg {
                            self.state.missing_ffmpeg.set(true)
                        }
                        embeds.push(saved.markdown_embed)
                    }
                    Err(e) => ws.toast(format!("插入失败 · {e}")),
                }
            }
            if !embeds.is_empty() {
                vault.refresh();
                while self.current(g) && ws.is_composing() {
                    timer(Duration::from_millis(50)).await;
                }
                if self.current(g) {
                    ws.insert_media(&note, embeds.join("\n"))
                }
            }
        })
    }
}
