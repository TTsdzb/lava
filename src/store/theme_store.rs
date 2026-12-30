use crate::ui::theme::m3_color_from_rgb;
use lava_core::{
    config::{AppearanceMode, ThemeConfig},
    theme::RgbColor,
};
use nsh_core::{Color, platform::Os, prelude::*};

/// Active vault appearance with an optional Android wallpaper override.
#[derive(Clone, Copy)]
pub struct ThemeStore {
    appearance: Signal<AppearanceMode>,
    seed_hex: Signal<String>,
    follow_system_wallpaper: Signal<bool>,
}

impl ThemeStore {
    pub fn new(theme: &ThemeConfig, follow_wallpaper: bool) -> Self {
        Self {
            appearance: signal(theme.appearance),
            seed_hex: signal(theme.monet_seed.clone()),
            follow_system_wallpaper: signal(follow_wallpaper),
        }
    }

    pub fn appearance(self) -> AppearanceMode {
        self.appearance.get()
    }
    pub fn set_appearance(self, mode: AppearanceMode) {
        self.appearance.set(mode);
    }
    pub fn cycle_appearance(self) {
        use AppearanceMode::*;
        self.set_appearance(match self.appearance() {
            System => Light,
            Light => Dark,
            Dark => System,
        });
    }

    pub fn set_follow_system_wallpaper(self, follow: bool) {
        self.follow_system_wallpaper.set(follow);
    }

    pub fn active_seed_color(self) -> Option<Color> {
        if os() == Os::Android
            && self.follow_system_wallpaper.get()
            && let Some(accent) = accent_color()
        {
            return Some(color(accent).into());
        }
        self.seed_hex
            .with(|hex| RgbColor::parse_hex(hex).map(m3_color_from_rgb))
    }
}
impl ThemeStore {
    pub fn apply(self, cfg: &ThemeConfig) {
        self.set_appearance(cfg.appearance);
        self.seed_hex.set(cfg.monet_seed.clone());
    }
}
