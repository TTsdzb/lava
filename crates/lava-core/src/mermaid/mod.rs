use crate::{theme::RgbColor, vault::atomic_write};
use mermaid_rs_renderer::{RenderOptions, render_strict};
use std::{fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramTheme {
    pub is_dark: bool,
    pub bg: RgbColor,
    pub surface: RgbColor,
    pub primary: RgbColor,
    pub text: RgbColor,
    pub border: RgbColor,
    pub font_family: String,
}

#[derive(Debug, thiserror::Error)]
#[error("无法渲染图表 · {0}")]
pub struct DiagramError(pub String);

pub trait DiagramRenderer: Send + Sync {
    fn language(&self) -> &'static str;
    fn render_svg(&self, source: &str, theme: &DiagramTheme) -> Result<String, DiagramError>;
}

pub struct MermaidRsRenderer;
impl DiagramRenderer for MermaidRsRenderer {
    fn language(&self) -> &'static str {
        "mermaid"
    }
    fn render_svg(&self, source: &str, theme: &DiagramTheme) -> Result<String, DiagramError> {
        let mut options = RenderOptions::default();
        if theme.is_dark {
            options.theme = mermaid_rs_renderer::Theme::dark();
        }
        let t = &mut options.theme;
        let mut fonts: Vec<&str> = Vec::new();
        for family in theme.font_family.split(',').chain([
            "Noto Sans CJK SC",
            "Noto Sans SC",
            "PingFang SC",
            "Microsoft YaHei",
            "sans-serif",
        ]) {
            let family = family.trim();
            if !family.is_empty() && !fonts.iter().any(|f| f.eq_ignore_ascii_case(family)) {
                fonts.push(family);
            }
        }
        t.font_family = fonts.join(", ");
        t.background = theme.bg.to_hex();
        t.primary_color = theme.surface.to_hex();
        t.primary_border_color = theme.primary.to_hex();
        t.primary_text_color = theme.text.to_hex();
        t.text_color = theme.text.to_hex();
        t.line_color = theme.primary.to_hex();
        t.edge_label_background = theme.bg.to_hex();
        t.cluster_border = theme.border.to_hex();
        t.cluster_background = theme.bg.to_hex();
        t.sequence_actor_fill = theme.surface.to_hex();
        t.sequence_actor_border = theme.primary.to_hex();
        t.sequence_actor_line = theme.border.to_hex();
        t.sequence_note_fill = theme.surface.to_hex();
        t.sequence_note_border = theme.border.to_hex();
        let svg = std::panic::catch_unwind(|| render_strict(source, options))
            .map_err(|_| DiagramError("图表格式异常".into()))?
            .map_err(|e| DiagramError(e.to_string()))?;
        if !svg.contains("<svg") || svg.contains("<foreignObject") {
            return Err(DiagramError("图表含不支持的元素".into()));
        }
        Ok(svg)
    }
}
impl MermaidRsRenderer {
    pub fn render_cached(
        &self,
        dir: &Path,
        source: &str,
        theme: &DiagramTheme,
    ) -> Result<String, DiagramError> {
        let key = blake3::hash(format!("v2:{theme:?}:{source}").as_bytes());
        let path = dir.join(format!("{key}.svg"));
        if let Ok(svg) = fs::read_to_string(&path)
            && svg.contains("<svg")
            && svg.contains("</svg>")
            && !svg.contains("<foreignObject>")
        {
            return Ok(svg);
        }
        let svg = self.render_svg(source, theme)?;
        // Cache permissions and disk pressure must not prevent reading.
        let _ = atomic_write(&path, svg.as_bytes(), None);
        Ok(svg)
    }
}

pub fn svg_data_uri(svg: &str) -> String {
    format!(
        "data:image/svg+xml,{}",
        percent_encoding::utf8_percent_encode(svg, percent_encoding::NON_ALPHANUMERIC)
    )
}
