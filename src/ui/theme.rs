//! Shared Material roles, typography and motion. Role reads belong in bindings.
use lava_core::theme::RgbColor;
use nsh_core::{Color, prelude::*};
use nsh_m3::theme::{MotionToken, Theme, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowClass {
    Compact,
    Medium,
    Expanded,
    Large,
}

impl WindowClass {
    pub fn from_width(width: f32) -> Self {
        if width < 600.0 {
            Self::Compact
        } else if width < 840.0 {
            Self::Medium
        } else if width < 1200.0 {
            Self::Expanded
        } else {
            Self::Large
        }
    }

    pub fn current() -> Self {
        Self::from_width(window().width.0)
    }

    pub fn wide(self) -> bool {
        matches!(self, Self::Expanded | Self::Large)
    }
}

pub fn m3_color_from_rgb(rgb: RgbColor) -> Color {
    Color(rgb.to_rgba_u32())
}

macro_rules! roles {
    ($($name:ident),+ $(,)?) => {
        $(pub fn $name() -> AdaptiveColor { theme().adaptive(|scheme| scheme.$name) })+
    };
}
roles!(
    surface,
    surface_container_low,
    surface_container,
    surface_container_high,
    primary,
    on_primary,
    primary_container,
    on_primary_container,
    on_surface,
    on_surface_variant,
    outline_variant,
    outline,
    inverse_surface,
    inverse_on_surface,
    tertiary_container,
    on_tertiary_container,
    scrim,
    error,
    error_container,
    on_error_container,
    secondary_container,
    on_secondary_container,
);

pub struct DocHeadingTokens;
impl DocHeadingTokens {
    pub const DOC_H1_SIZE: f32 = 28.0;
    pub const DOC_H1_LINE_HEIGHT: f32 = 36.0;
    pub const DOC_H2_SIZE: f32 = 22.0;
    pub const DOC_H2_LINE_HEIGHT: f32 = 28.0;
    pub const WEIGHT: FontWeight = FontWeight::SEMIBOLD;
}

pub fn effects() -> Spring {
    MotionToken::DefaultEffects.spring()
}
pub fn fast_effects() -> Spring {
    MotionToken::FastEffects.spring()
}
pub fn spatial() -> Spring {
    MotionToken::DefaultSpatial.spring()
}

pub fn sync_nsh_base_tokens(palette: &Theme, family: &str) {
    // Always layer over the defaults, never read back the tokens this effect writes.
    let mut tokens = palette.tokens().over(nsh_base::Theme::default().tokens());
    macro_rules! aliases {
        ($($name:literal => $role:ident),+ $(,)?) => {
            $(tokens.set_color($name, palette.adaptive(|c| c.$role));)+
        };
    }
    aliases!(
        "background" => surface, "foreground" => on_surface,
        "card" => surface_container_low, "card-foreground" => on_surface,
        "popover" => surface_container_high, "popover-foreground" => on_surface,
        "primary" => primary, "primary-foreground" => on_primary,
        "secondary-container" => secondary_container, "on-secondary-container" => on_secondary_container,
        "primary-container" => primary_container,
        "secondary" => secondary_container, "secondary-foreground" => on_secondary_container,
        "muted" => surface_container, "muted-foreground" => on_surface_variant,
        "accent" => primary_container, "accent-foreground" => on_primary_container,
        "destructive" => error, "border" => outline_variant, "input" => outline,
        "ring" => primary, "selection" => secondary_container,
        "sidebar" => surface_container_low, "sidebar-foreground" => on_surface,
        "sidebar-primary" => primary, "sidebar-primary-foreground" => on_primary,
        "sidebar-accent" => secondary_container, "sidebar-accent-foreground" => on_secondary_container,
        "sidebar-border" => outline_variant, "sidebar-ring" => primary,
        "chart-1" => primary, "chart-2" => secondary, "chart-3" => tertiary,
        "chart-4" => inverse_primary, "chart-5" => error,
    );
    set_font_tokens(&mut tokens, family);
    set_tokens(tokens);
}

fn set_font_tokens(tokens: &mut nsh_core::element::Tokens, family: &str) {
    const SANS: &str = "Noto Sans CJK SC, Noto Sans SC, sans-serif";
    if family == "monospace" {
        tokens.set_font("font-mono", "monospace");
        tokens.set_font("font-sans", SANS);
    } else {
        tokens.set_font("font-mono", format!("{family}, monospace"));
        tokens.set_font("font-sans", format!("{SANS}, {family}"));
    }
}

pub fn to_rgb(color: Color) -> RgbColor {
    let [r, g, b, _] = color.0.to_be_bytes();
    RgbColor { r, g, b }
}
pub fn target_size() -> Points {
    px(
        if WindowClass::current().wide() && os() != nsh_core::platform::Os::Android {
            36.
        } else {
            48.
        },
    )
}

pub fn diff_added_bg() -> Color {
    Color(if dark() { 0x192E22FF } else { 0xE6F4EAFF })
}
pub fn diff_added_fg() -> Color {
    Color(if dark() { 0x9EE2B3FF } else { 0x15572EFF })
}
pub fn diff_deleted_bg() -> Color {
    Color(if dark() { 0x391D1FFF } else { 0xFDECEBFF })
}
pub fn diff_deleted_fg() -> Color {
    Color(if dark() { 0xF9B0ACFF } else { 0x8C1D18FF })
}

#[cfg(test)]
mod tests {
    use super::WindowClass::*;

    #[test]
    fn proportional_ui_fonts_precede_the_editor_glyph_fallback() {
        let mut tokens = nsh_core::element::Tokens::default();
        for (family, sans, mono) in [
            (
                "Maple Mono NF CN",
                "Noto Sans CJK SC, Noto Sans SC, sans-serif, Maple Mono NF CN",
                "Maple Mono NF CN, monospace",
            ),
            (
                "monospace",
                "Noto Sans CJK SC, Noto Sans SC, sans-serif",
                "monospace",
            ),
        ] {
            super::set_font_tokens(&mut tokens, family);
            assert_eq!(tokens.font("font-sans").map(AsRef::as_ref), Some(sans));
            assert_eq!(tokens.font("font-mono").map(AsRef::as_ref), Some(mono));
        }
    }

    #[test]
    fn breakpoints_are_inclusive_at_lower_bound() {
        for (width, class) in [
            (599.9, Compact),
            (600., Medium),
            (839.9, Medium),
            (840., Expanded),
            (1199.9, Expanded),
            (1200., Large),
        ] {
            assert_eq!(super::WindowClass::from_width(width), class);
        }
    }
}
