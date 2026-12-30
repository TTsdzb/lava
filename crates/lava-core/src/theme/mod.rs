//! Shared sRGB seed data and perceptual callout accents.
use material_colors::{blend::harmonize, color::Rgb, hct::Hct};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub fn parse_hex(raw: &str) -> Option<Self> {
        let hex = raw.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Rgb::from_u32(u32::from_str_radix(hex, 16).ok()?).into())
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
    pub const fn to_rgba_u32(self) -> u32 {
        u32::from_be_bytes([self.r, self.g, self.b, 255])
    }
}

impl From<Rgb> for RgbColor {
    fn from(rgb: Rgb) -> Self {
        Self {
            r: rgb.red,
            g: rgb.green,
            b: rgb.blue,
        }
    }
}

impl From<RgbColor> for Rgb {
    fn from(rgb: RgbColor) -> Self {
        Self::new(rgb.r, rgb.g, rgb.b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonetSeedPreset {
    LavaTerracotta,
    ForestMoss,
    CobaltIndigo,
    PlumDusk,
}

impl MonetSeedPreset {
    pub const ALL: [Self; 4] = [
        Self::LavaTerracotta,
        Self::ForestMoss,
        Self::CobaltIndigo,
        Self::PlumDusk,
    ];

    pub fn color(self) -> RgbColor {
        Rgb::from_u32(match self {
            Self::LavaTerracotta => 0xC4532D,
            Self::ForestMoss => 0x3D6A4E,
            Self::CobaltIndigo => 0x3F5AA9,
            Self::PlumDusk => 0x7B4B94,
        })
        .into()
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::LavaTerracotta => "熔岩赤陶",
            Self::ForestMoss => "松林苔青",
            Self::CobaltIndigo => "群青墨蓝",
            Self::PlumDusk => "暮紫靛青",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Info,
    Tip,
    Important,
    Warning,
    Danger,
    Caution,
    Question,
    Cite,
    Summary,
    Quote,
    Attention,
}

impl CalloutKind {
    pub fn base_color(self) -> RgbColor {
        Rgb::from_u32(match self {
            Self::Note | Self::Info | Self::Summary => 0x1A4A8A,
            Self::Tip => 0x185E37,
            Self::Important => 0x5D2A8A,
            Self::Warning | Self::Caution | Self::Attention => 0x7B4A00,
            Self::Danger => 0x9A1B1B,
            Self::Question => 0x0C595E,
            Self::Cite | Self::Quote => 0x555D71,
        })
        .into()
    }
}

fn hue_delta(hue: f64, seed: f64) -> f64 {
    (hue - seed + 180.0).rem_euclid(360.0) - 180.0
}

pub fn harmonize_callout_accent(base: RgbColor, seed: RgbColor) -> RgbColor {
    let seed_hue = Hct::new(seed.into()).get_hue();
    let accent = harmonize(base.into(), seed.into());
    let hct = Hct::new(accent);
    let delta = hue_delta(hct.get_hue(), seed_hue);
    if delta.abs() >= 35.0 {
        return accent.into();
    }

    // Move green tips toward teal. Recheck the realized sRGB hue, since
    // gamut mapping and 8-bit quantization can undo a small rotation.
    let direction = if base == CalloutKind::Tip.base_color() || delta >= 0.0 {
        1.0
    } else {
        -1.0
    };
    for distance in [36.0, 42.0, 50.0] {
        let candidate = Hct::from(
            seed_hue + direction * distance,
            hct.get_chroma(),
            hct.get_tone(),
        );
        if hue_delta(candidate.get_hue(), seed_hue).abs() >= 35.0 {
            return Rgb::from(candidate).into();
        }
    }
    // Near black, white, or neutral there may be no hue at the original tone.
    Rgb::from(Hct::from(seed_hue + direction * 50.0, 32.0, 50.0)).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_hex_and_channel_order() {
        let Some(rgb) = RgbColor::parse_hex("#c4532d") else {
            panic!("valid RGB hex rejected");
        };
        assert_eq!(rgb.to_rgba_u32(), 0xC4532DFF);
        assert_eq!(rgb.to_hex(), "#C4532D");
        for bad in [
            "",
            "#abc",
            "123456",
            "#+00000",
            "#你好",
            "#00000z",
            "#12345678",
        ] {
            assert!(RgbColor::parse_hex(bad).is_none());
        }
    }

    #[test]
    fn canonical_presets() {
        for (p, (hex, label)) in MonetSeedPreset::ALL.into_iter().zip([
            ("#C4532D", "熔岩赤陶"),
            ("#3D6A4E", "松林苔青"),
            ("#3F5AA9", "群青墨蓝"),
            ("#7B4B94", "暮紫靛青"),
        ]) {
            assert_eq!(p.color().to_hex(), hex);
            assert_eq!(p.label(), label);
        }
    }

    #[test]
    fn tip_stays_distinct_under_forest_moss() {
        let seed = MonetSeedPreset::ForestMoss.color();
        let tip = harmonize_callout_accent(CalloutKind::Tip.base_color(), seed);
        let delta = hue_delta(
            Hct::new(tip.into()).get_hue(),
            Hct::new(seed.into()).get_hue(),
        );
        assert!(delta >= 35.0, "{delta}");
    }

    #[test]
    fn hue_floor_survives_srgb_conversion() {
        for seed in MonetSeedPreset::ALL.map(|p| p.color()) {
            for base in [
                seed,
                CalloutKind::Danger.base_color(),
                CalloutKind::Quote.base_color(),
                CalloutKind::Tip.base_color(),
            ] {
                let rgb = harmonize_callout_accent(base, seed);
                assert!(
                    hue_delta(
                        Hct::new(rgb.into()).get_hue(),
                        Hct::new(seed.into()).get_hue()
                    )
                    .abs()
                        >= 35.0
                );
            }
        }
    }
}

mod quantize;
pub use quantize::*;
