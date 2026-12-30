//! Code colors are deliberately independent of the application seed.
mod presets;
use crate::theme::RgbColor;
use std::{
    cell::Cell,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};
use syntect::{
    easy::HighlightLines,
    highlighting::{Color, FontStyle, Theme},
    parsing::SyntaxSet,
    util::LinesWithEndings,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeChromePalette {
    pub base: RgbColor,
    pub mantle: RgbColor,
    pub crust: RgbColor,
    pub active_line: RgbColor,
    pub selection: RgbColor,
    pub line_number: RgbColor,
    pub cursor: RgbColor,
    pub text: RgbColor,
}
#[derive(Debug, Clone)]
pub struct CodeTheme {
    pub id: String,
    pub display_name: String,
    pub is_dark: bool,
    pub chrome: CodeChromePalette,
    pub theme: Theme,
}
pub trait SyntaxThemeProvider: Send + Sync {
    fn list_themes(&self) -> Vec<&CodeTheme>;
    fn resolve(&self, id: &str) -> Option<&CodeTheme>;
    fn register_custom(&mut self, theme: CodeTheme);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightedSpan {
    pub text: String,
    pub fg: RgbColor,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightedCode {
    pub chrome: CodeChromePalette,
    pub lines: Vec<Vec<HighlightedSpan>>,
}

static NEXT_PALETTE: AtomicUsize = AtomicUsize::new(1);

pub struct SyntaxEngine {
    palette: usize,
    themes: Vec<CodeTheme>,
}
impl SyntaxThemeProvider for SyntaxEngine {
    fn list_themes(&self) -> Vec<&CodeTheme> {
        self.themes.iter().collect()
    }
    fn resolve(&self, id: &str) -> Option<&CodeTheme> {
        self.themes.iter().find(|t| t.id == id)
    }
    fn register_custom(&mut self, theme: CodeTheme) {
        self.palette = NEXT_PALETTE.fetch_add(1, Ordering::Relaxed);
        if let Some(current) = self.themes.iter_mut().find(|t| t.id == theme.id) {
            *current = theme
        } else {
            self.themes.push(theme)
        }
    }
}
impl From<Color> for RgbColor {
    fn from(color: Color) -> Self {
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
        }
    }
}
impl Default for SyntaxEngine {
    fn default() -> Self {
        Self {
            themes: presets::themes(),
            palette: NEXT_PALETTE.fetch_add(1, Ordering::Relaxed),
        }
    }
}
impl SyntaxEngine {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn shared() -> &'static Self {
        static SHARED: LazyLock<SyntaxEngine> = LazyLock::new(SyntaxEngine::new);
        &SHARED
    }
    pub fn highlight_code(
        &self,
        lang: Option<&str>,
        code: &str,
        theme_id: &str,
    ) -> HighlightedCode {
        let theme = self.resolve(theme_id).unwrap_or(&self.themes[0]);
        let syntax = lang
            .and_then(|l| SYNTAX.find_syntax_by_token(l))
            .unwrap_or_else(|| SYNTAX.find_syntax_plain_text());
        let mut highlighter = HighlightLines::new(syntax, &theme.theme);
        let lines = LinesWithEndings::from(code)
            .map(|line| match highlighter.highlight_line(line, &SYNTAX) {
                Ok(spans) => spans
                    .into_iter()
                    .filter_map(|(style, s)| {
                        let text = s.trim_end_matches(['\r', '\n']);
                        (!text.is_empty()).then(|| HighlightedSpan {
                            text: text.into(),
                            fg: style.foreground.into(),
                            bold: style.font_style.contains(FontStyle::BOLD),
                            italic: style.font_style.contains(FontStyle::ITALIC),
                            underline: style.font_style.contains(FontStyle::UNDERLINE),
                        })
                    })
                    .collect(),
                Err(_) => vec![HighlightedSpan {
                    text: line.trim_end_matches(['\r', '\n']).into(),
                    fg: theme.chrome.text,
                    bold: false,
                    italic: false,
                    underline: false,
                }],
            })
            .collect();
        HighlightedCode {
            chrome: theme.chrome,
            lines,
        }
    }
}

static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHighlightSpan {
    pub range: std::ops::Range<usize>,
    pub fg: RgbColor,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Default)]
struct Checkpoints {
    palette: usize,
    theme: String,
    prefix: String,
    states: Vec<(
        usize,
        syntect::highlighting::HighlightState,
        syntect::parsing::ParseState,
    )>,
}

// The NSH test host can select a regex backend with thread-affine match
// state. Keep one prefix per worker and share only the immutable theme data.
thread_local! {
    static CHECKPOINTS: Cell<Checkpoints> = Cell::default();
}

impl SyntaxEngine {
    /// Resume at the last matching prefix checkpoint for this palette and theme.
    pub fn highlight_markdown_range(
        &self,
        text: &str,
        start_line: usize,
        end_line: usize,
        theme_id: &str,
    ) -> Vec<LineHighlightSpan> {
        const STEP: usize = 64;
        if start_line > end_line {
            return vec![];
        }
        let theme = self.resolve(theme_id).unwrap_or(&self.themes[0]);
        let mut cache = CHECKPOINTS.take();
        if cache.palette != self.palette || cache.theme != theme.id {
            cache = Checkpoints {
                palette: self.palette,
                theme: theme.id.clone(),
                ..Default::default()
            };
        }
        let shared = cache
            .prefix
            .bytes()
            .zip(text.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        cache
            .states
            .truncate(cache.states.partition_point(|s| s.0 <= shared));
        let chunk = (start_line / STEP).min(cache.states.len());
        let (mut offset, mut highlighter) = if chunk == 0 {
            let md = SYNTAX
                .find_syntax_by_extension("md")
                .unwrap_or_else(|| SYNTAX.find_syntax_plain_text());
            (0, HighlightLines::new(md, &theme.theme))
        } else {
            let (at, h, p) = cache.states[chunk - 1].clone();
            (at, HighlightLines::from_state(&theme.theme, h, p))
        };
        let mut out = vec![];
        for (n, line) in (chunk * STEP..=end_line).zip(LinesWithEndings::from(&text[offset..])) {
            if let Ok(spans) = highlighter.highlight_line(line, &SYNTAX)
                && n >= start_line
            {
                let mut at = offset;
                for (style, s) in spans {
                    let len = s.trim_end_matches(['\n', '\r']).len();
                    if len != 0 {
                        out.push(LineHighlightSpan {
                            range: at..at + len,
                            fg: style.foreground.into(),
                            bold: style.font_style.contains(FontStyle::BOLD),
                            italic: style.font_style.contains(FontStyle::ITALIC),
                            underline: style.font_style.contains(FontStyle::UNDERLINE),
                        })
                    }
                    at += s.len();
                }
            }
            offset += line.len();
            if (n + 1) % STEP == 0 && line.ends_with('\n') && cache.states.len() == n / STEP {
                let (h, p) = highlighter.state();
                cache.states.push((offset, h.clone(), p.clone()));
                highlighter = HighlightLines::from_state(&theme.theme, h, p);
            }
        }
        let bytes = cache.states.last().map_or(0, |s| s.0);
        cache.prefix.clear();
        cache.prefix.push_str(&text[..bytes]);
        CHECKPOINTS.set(cache);
        out
    }
}
