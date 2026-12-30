//! Vault preferences travel with the notes. Device state stays in the app data directory.
use crate::{
    commands::CommandRegistry,
    theme::MonetSeedPreset,
    vault::{SelfWriteTracker, VaultIoError, atomic_write},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
use thiserror::Error;

// Every section supports sparse input and retains unknown keys at its own depth.
macro_rules! section {
    ($name:ident { $($field:ident: $ty:ty = $value:expr,)* }) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name {
            $(pub $field: $ty,)*
            #[serde(flatten)]
            pub extra: BTreeMap<String, Value>,
        }
        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $value,)* extra: BTreeMap::new() }
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextWrapMode {
    Maintain,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StaticImageFormat {
    Avif,
    Webp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimatedImageFormat {
    Webp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    M4a,
    Opus,
}

section!(VaultConfig {
    schema_version: u32 = 1,
    theme: ThemeConfig = ThemeConfig::default(),
    typography: TypographyConfig = TypographyConfig::default(),
    editor: EditorConfig = EditorConfig::default(),
    formatting: FormattingConfig = FormattingConfig::default(),
    media: MediaConfig = MediaConfig::default(),
    frontmatter: FrontmatterConfig = FrontmatterConfig::default(),
    vault: VaultSettings = VaultSettings::default(),
});

section!(ThemeConfig {
    appearance: AppearanceMode = AppearanceMode::System,
    monet_seed: String = MonetSeedPreset::LavaTerracotta.color().to_hex(),
    syntax_light: String = "catppuccin-latte".into(),
    syntax_dark: String = "catppuccin-frappe".into(),
});

section!(TypographyConfig {
    editor_font_family: String = "Maple Mono NF CN".into(),
    reading_font_size: u32 = 16,
    editor_font_size: u32 = 14,
    line_height: f32 = 1.75,
    reading_max_width: u32 = 720,
});

section!(EditorConfig {
    soft_wrap: bool = true,
    line_numbers: bool = true,
    auto_save_delay_ms: u64 = 1200,
    enhancements: EditorEnhancementsConfig = EditorEnhancementsConfig::default(),
});

section!(EditorEnhancementsConfig {
    latex_completion: bool = true,
    callout_completion: bool = true,
    path_completion: bool = true,
    code_lang_completion: bool = true,
    url_paste_link: bool = true,
    cjk_auto_space_on_edit: bool = false,
    table_navigation: bool = true,
});

section!(FormattingConfig {
    format_on_save: bool = true,
    dprint: DprintConfig = DprintConfig::default(),
    cjk_spacing: bool = true,
    cjk_punctuation: bool = false,
});

section!(DprintConfig {
    line_width: u32 = 80,
    text_wrap: TextWrapMode = TextWrapMode::Maintain,
    emphasis_kind: String = "asterisks".into(),
    strong_kind: String = "asterisks".into(),
});

section!(MediaConfig {
    static_image_format: StaticImageFormat = StaticImageFormat::Avif,
    image_quality: u8 = 82,
    max_long_edge: u32 = 2560,
    animated_image_format: AnimatedImageFormat = AnimatedImageFormat::Webp,
    video_preset: String = "h264-aac-crf23".into(),
    audio_format: AudioFormat = AudioFormat::M4a,
    auto_transcode_tmp_on_desktop: bool = true,
});

section!(FrontmatterConfig {
    auto_create_on_new_note: bool = true,
    auto_update_last_update_existing_only: bool = true,
    add_frontmatter_to_plain_notes_on_save: bool = false,
});

section!(VaultSettings {
    ignore_patterns: Vec<String> = [".stfolder", ".stversions", ".obsidian", ".git", ".lava.json", ".lava-tmp-*"].map(String::from).into(),
    sort_order: String = "name_asc".into(),
    use_trash_on_desktop: bool = true,
    confirm_before_delete: bool = true,
});

section!(DeviceConfig {
    schema_version: u32 = 1,
    last_vault_path: Option<PathBuf> = None,
    recent_vaults: Vec<PathBuf> = Vec::new(),
    window: WindowState = WindowState::default(),
    session_by_vault: BTreeMap<String, VaultSessionState> = BTreeMap::new(),
    ffmpeg_path: Option<PathBuf> = None,
    custom_editor_font_path: Option<PathBuf> = None,
    android_follow_wallpaper_color: bool = true,
    shortcuts: BTreeMap<String, String> = CommandRegistry.all().iter().filter_map(|cmd|
        Some((cmd.shortcut_key?.into(), cmd.default_shortcut?.into()))
    ).collect(),
});

section!(WindowState {
    width: u32 = 1280,
    height: u32 = 820,
    maximized: bool = false,
    sidebar_width: u32 = 256,
    split_ratio: f32 = 0.5,
});

section!(VaultSessionState {
    open_tabs: Vec<String> = Vec::new(),
    active_tab: Option<String> = None,
    nav_history: Vec<String> = Vec::new(),
    backlinks_panel_open: bool = false,
    expanded_folders: Vec<String> = Vec::new(),
});

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Write(#[from] VaultIoError),
}

fn load<T: Default + DeserializeOwned>(path: &Path) -> Result<T, ConfigError> {
    match fs::read(path) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(source) => Err(ConfigError::Read {
            path: path.into(),
            source,
        }),
    }
}

fn save(
    path: &Path,
    config: &impl Serialize,
    tracker: Option<&SelfWriteTracker>,
) -> Result<(), ConfigError> {
    let mut value = serde_json::to_value(config)?;
    value.sort_all_objects();
    let mut bytes = serde_json::to_vec_pretty(&value)?;
    bytes.push(b'\n');
    atomic_write(path, &bytes, tracker)?;
    Ok(())
}

impl VaultConfig {
    pub fn load_from_vault(vault_root: &Path) -> Result<Self, ConfigError> {
        load(&vault_root.join(".lava.json"))
    }
    pub fn save_to_vault(
        &self,
        vault_root: &Path,
        tracker: Option<&SelfWriteTracker>,
    ) -> Result<(), ConfigError> {
        save(&vault_root.join(".lava.json"), self, tracker)
    }
}

impl DeviceConfig {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        load(path)
    }
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        save(path, self, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_match_wire_format() -> Result<(), Box<dyn std::error::Error>> {
        let vault = VaultConfig::default();
        let value = serde_json::to_value(&vault)?;
        assert_eq!(value["theme"]["monetSeed"], "#C4532D");
        assert_eq!(value["typography"]["readingMaxWidth"], 720);
        assert_eq!(value["media"]["imageQuality"], 82);
        assert_eq!(value["formatting"]["dprint"]["textWrap"], "maintain");
        assert_eq!(serde_json::from_value::<VaultConfig>(value)?, vault);
        let device = DeviceConfig::default();
        let value = serde_json::to_value(&device)?;
        assert_eq!(
            value["shortcuts"],
            json!({
                "quickSwitcher":"mod+p", "commandPalette":"f1", "globalSearch":"mod+shift+f",
                "toggleMode":"mod+e", "toggleSplit":"mod+\\", "formatDocument":"shift+alt+f"
            })
        );
        assert_eq!(serde_json::from_value::<DeviceConfig>(value)?, device);
        Ok(())
    }

    #[test]
    fn missing_files_default_but_invalid_json_fails() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("device.json");
        assert_eq!(
            VaultConfig::load_from_vault(dir.path())?,
            VaultConfig::default()
        );
        assert_eq!(DeviceConfig::load(&path)?, DeviceConfig::default());
        assert!(!path.exists());
        fs::write(&path, "{")?;
        assert!(matches!(
            DeviceConfig::load(&path),
            Err(ConfigError::Json(_))
        ));
        Ok(())
    }

    #[test]
    fn tracked_save_retains_unknown_fields_and_is_deterministic()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(".lava.json");
        let tracker = SelfWriteTracker::default();
        let config: VaultConfig = serde_json::from_value(json!({
            "schemaVersion":3, "future":{"a":[true, null]}, "theme":{"newColors":[1,2]}
        }))?;
        config.save_to_vault(dir.path(), Some(&tracker))?;
        let bytes = fs::read(&file)?;
        assert!(tracker.is_self_write(&file, &bytes));
        let loaded = VaultConfig::load_from_vault(dir.path())?;
        assert_eq!(loaded.extra["future"], json!({"a":[true, null]}));
        assert_eq!(loaded.theme.extra["newColors"], json!([1, 2]));
        assert_eq!(loaded, config);
        loaded.save_to_vault(dir.path(), None)?;
        assert_eq!(fs::read(file)?, bytes);
        Ok(())
    }

    #[test]
    fn device_state_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("data/device.json");
        let data = json!({"future":7, "sessionByVault":{
            "abc":{"activeTab":"/中文.md","split":true,"expandedFolders":["/notes","/notes/中文"]},
            "legacy":{"openTabs":["/old.md"]}
        }});
        let device: DeviceConfig = serde_json::from_value(data)?;
        device.save(&path)?;
        let saved: Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(
            saved["sessionByVault"]["abc"]["expandedFolders"],
            json!(["/notes", "/notes/中文"])
        );
        assert_eq!(
            saved["sessionByVault"]["legacy"]["expandedFolders"],
            json!([])
        );
        let loaded = DeviceConfig::load(&path)?;
        assert_eq!(loaded, device);
        assert_eq!(
            loaded.session_by_vault["abc"].expanded_folders,
            ["/notes", "/notes/中文"]
        );
        assert_eq!(loaded.extra["future"], 7);
        assert_eq!(loaded.session_by_vault["abc"].extra["split"], true);
        Ok(())
    }
}
