//! Native services stay on the engine thread. Only local paths cross into the core.
use nsh_core::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn open_vault_dialog(on_picked: impl FnOnce(Result<Option<PathBuf>, String>) + 'static) {
    spawn(async move {
        let picked = file_dialog().title("选择知识库目录").open_folder().await;
        on_picked(picked);
    });
}

pub async fn trash_or_delete_path(path: PathBuf, use_trash: bool) -> Result<(), String> {
    if use_trash && os() != nsh_core::platform::Os::Android {
        return move_to_trash(path).await.map(|_| ());
    }
    blocking(move || {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

pub async fn copy_to_clipboard(text: String) -> bool {
    !matches!(
        set_clipboard_text(text).await,
        nsh_core::element::ClipboardWrite::Failed
    )
}

pub fn open_external_url(url: &str) {
    let scheme = url.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    if matches!(scheme.as_deref(), Some("https" | "http" | "mailto")) {
        drop(open_url(url.to_owned()));
    }
}
pub fn reveal_in_file_manager(path: PathBuf) {
    spawn(async move {
        if reveal_path(path.clone()).await.is_err() {
            drop(open_path(path));
        }
    });
}
pub fn file_url(path: &Path) -> String {
    nsh_core::platform::clipboard::file_url(&path.to_string_lossy())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoragePermissionStatus {
    Granted,
    NeedsAllFilesAccess,
    NeedsLegacyStorage,
}

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::{request_storage_permission, storage_permission_status};

#[cfg(not(target_os = "android"))]
pub fn storage_permission_status() -> StoragePermissionStatus {
    StoragePermissionStatus::Granted
}

#[cfg(not(target_os = "android"))]
pub async fn request_storage_permission() {}

pub fn private_vault_path() -> PathBuf {
    data_dir().map_or_else(
        || std::env::temp_dir().join("lava-local-vault"),
        |dir| dir.join("vaults/local"),
    )
}

pub(crate) fn shared_storage_root() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        Some(android::shared_storage_root().unwrap_or_else(|| "/storage/emulated/0".into()))
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}
