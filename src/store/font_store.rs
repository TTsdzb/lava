use lava_core::fonts::{CACHE_SUBDIR, FAMILY, FontManager, FontStatus, MAPLE_MONO_DOWNLOAD_URL};
use nsh_core::prelude::*;
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub struct FontStore {
    status: Signal<FontStatus>,
    downloading: Signal<bool>,
    progress: Signal<Option<SharedString>>,
    registered_family: Signal<SharedString>,
    dismissed: Signal<bool>,
    checking: Signal<bool>,
    owner: Stored<Owner>,
}
impl FontStore {
    pub fn new(custom: Option<PathBuf>) -> Self {
        let store = Self {
            status: signal(FontStatus::Missing),
            downloading: signal(false),
            checking: signal(true),
            progress: signal(None),
            registered_family: signal("monospace".into()),
            dismissed: signal(false),
            owner: stored(Owner::current()),
        };
        let cache = nsh_core::cache_dir();
        spawn(async move {
            let result = blocking(move || {
                FontManager::detect_maple_mono(custom.as_deref(), cache.as_deref())
            })
            .await;
            let result = match result {
                Ok(status) => store.install(status).await,
                Err(e) => Err(e.to_string()),
            };
            store.finish(result);
            store.checking.try_set(false);
        });
        store
    }
    pub fn status(self) -> FontStatus {
        self.status.get()
    }
    pub fn downloading(self) -> bool {
        self.downloading.get()
    }
    pub fn progress(self) -> Option<SharedString> {
        self.progress.get()
    }
    pub fn show_banner(self) -> bool {
        !self.dismissed.get() && self.status() == FontStatus::Missing && !self.checking.get()
    }
    pub fn dismiss(self) {
        self.dismissed.set(true)
    }
    pub fn editor_font_family(self) -> SharedString {
        self.registered_family.get()
    }
    pub fn family(self, configured: String) -> SharedString {
        if configured.eq_ignore_ascii_case(FAMILY) {
            self.editor_font_family()
        } else {
            configured.into()
        }
    }
    fn finish(self, result: Result<(), String>) {
        self.progress.try_set(
            result
                .err()
                .map(|msg| format!("字体加载失败 · {msg}").into()),
        );
        self.downloading.try_set(false);
    }
    async fn install(self, status: FontStatus) -> Result<(), String> {
        let paths = match &status {
            FontStatus::Missing => return Ok(()),
            FontStatus::SystemInstalled(name) => {
                self.registered_family.try_set(name.clone().into());
                vec![]
            }
            FontStatus::CustomPath(p) => vec![p.clone()],
            FontStatus::CachedLocal(files) => files.clone(),
        };
        if !paths.is_empty() {
            let files = blocking(move || FontManager::read_font_files(&paths))
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            let mut first = None;
            for bytes in files {
                let name = register_font(bytes).await?;
                first.get_or_insert(name);
            }
            if let Some(name) = first {
                self.registered_family.try_set(name.into());
            }
        }
        self.status.try_set(status);
        Ok(())
    }
    pub fn download_maple_mono(self, cache_dir: Option<PathBuf>) {
        if self.downloading() {
            return;
        }
        let Some(dir) = cache_dir else {
            self.progress.set(Some("无法访问字体缓存目录。".into()));
            return;
        };
        self.downloading.set(true);
        self.progress.set(Some("正在下载 Maple Mono NF CN…".into()));
        self.owner.get().run(|| {
            spawn(async move {
                let result = self.download(dir).await;
                self.finish(result)
            })
        });
    }
    async fn download(self, dir: PathBuf) -> Result<(), String> {
        let response = fetch(MAPLE_MONO_DOWNLOAD_URL)
            .await
            .map_err(|_| "请检查网络连接后重试。".to_owned())?;
        if !response.ok() {
            return Err(format!("HTTP {}", response.status()));
        }
        self.progress.try_set(Some("正在安装字体…".into()));
        let paths = blocking(move || {
            FontManager::extract_font_zip(&response.body, &dir.join(CACHE_SUBDIR))
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        self.install(FontStatus::CachedLocal(paths)).await
    }
}

impl FontStore {
    pub(crate) fn pick(self, vault: super::VaultStore) {
        self.owner.get().run(|| {
            spawn(async move {
                let path = match pick_font_path().await {
                    Ok(Some(p)) => p,
                    Ok(None) => return,
                    Err(e) => {
                        self.finish(Err(e));
                        return;
                    }
                };
                let result = self.install(FontStatus::CustomPath(path.clone())).await;
                if result.is_ok() {
                    let mut cfg = vault.device_config();
                    cfg.custom_editor_font_path = Some(path);
                    vault.save_device(cfg);
                }
                self.finish(result);
            })
        });
    }
}

async fn pick_font_path() -> Result<Option<PathBuf>, String> {
    if os() != nsh_core::platform::Os::Android {
        return file_dialog().title("选择字体文件").open_file().await;
    }
    use nsh_core::picker::{FilePickRequest, PickedStatus};
    let Some(file) = pick_files(FilePickRequest::new(false, 1))
        .await
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    if file.status != PickedStatus::Read {
        return Err("无法读取字体".into());
    }
    let dir = data_dir().ok_or("无法访问本机目录")?.join("fonts");
    blocking(move || {
        FontManager::persist_custom_font(&dir, &file.data)
            .map(Some)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
