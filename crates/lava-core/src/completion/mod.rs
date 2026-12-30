//! Providers return replacements in the original UTF-8 snapshot, including any
//! trigger that belongs to the inserted text.
use crate::{
    config::EditorEnhancementsConfig,
    links::{HeadingEntry, VaultPath, parser, slugify_headings},
};
use nucleo_matcher::{
    Matcher, Utf32Str,
    pattern::{Atom, AtomKind, CaseMatching, Normalization},
};
use pulldown_cmark::{Event, Tag};
use std::{cmp::Reverse, collections::HashMap, ops::Range};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionTrigger {
    Invoked,
    TriggerCharacter,
    Incomplete,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Snippet,
    Keyword,
    File,
    Folder,
    Value,
    Text,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionCandidate {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub insert_text: String,
    pub filter_text: Option<String>,
    pub sort_text: Option<String>,
    pub replace_utf8: Range<usize>,
}
impl CompletionCandidate {
    fn new(label: &str, kind: CompletionKind, detail: &str, range: Range<usize>) -> Self {
        Self {
            label: label.into(),
            kind,
            detail: Some(detail.into()),
            documentation: None,
            insert_text: label.into(),
            filter_text: None,
            sort_text: None,
            replace_utf8: range,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct CompletionSnapshot {
    pub note_paths: Vec<VaultPath>,
    pub asset_paths: Vec<VaultPath>,
    pub headings_by_note: HashMap<VaultPath, Vec<HeadingEntry>>,
}
pub struct CompletionContext<'a> {
    pub doc_text: &'a str,
    pub cursor_byte: usize,
    pub trigger: CompletionTrigger,
    pub trigger_char: Option<&'a str>,
    pub current_note: &'a VaultPath,
    pub snapshot: &'a CompletionSnapshot,
    pub enabled: &'a EditorEnhancementsConfig,
}
impl CompletionContext<'_> {
    fn line(&self) -> Option<&str> {
        self.doc_text.get(..self.cursor_byte)?.rsplit('\n').next()
    }
    fn in_code(&self) -> bool {
        parser(self.doc_text)
            .into_offset_iter()
            .take_while(|(_, r)| r.start < self.cursor_byte)
            .any(|(event, r)| {
                matches!(
                    event,
                    Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) | Event::Code(_)
                ) && r.end >= self.cursor_byte
            })
    }
}
pub trait CompletionProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn trigger_chars(&self) -> &'static [&'static str];
    fn provide(&self, ctx: &CompletionContext<'_>) -> Option<Vec<CompletionCandidate>>;
}
pub struct CompletionRegistry {
    providers: Vec<Box<dyn CompletionProvider>>,
}
impl Default for CompletionRegistry {
    fn default() -> Self {
        let mut registry = Self { providers: vec![] };
        registry.register(Latex);
        registry.register(Callout);
        registry.register(VaultPaths);
        registry.register(CodeLanguage);
        registry
    }
}
impl CompletionRegistry {
    pub fn register(&mut self, provider: impl CompletionProvider + 'static) {
        self.providers.retain(|p| p.id() != provider.id());
        self.providers.push(Box::new(provider));
    }
    pub fn trigger_chars(&self) -> Vec<&'static str> {
        self.providers
            .iter()
            .flat_map(|p| p.trigger_chars().iter().copied())
            .collect()
    }
    pub fn provide(&self, ctx: &CompletionContext<'_>) -> Vec<CompletionCandidate> {
        let mut scored = vec![];
        let mut matcher = None;
        let mut buf = vec![];
        let mut queries = HashMap::new();
        for item in self
            .providers
            .iter()
            .filter_map(|p| p.provide(ctx))
            .flatten()
        {
            let Some(raw) = ctx.doc_text.get(item.replace_utf8.start..ctx.cursor_byte) else {
                continue;
            };
            let query = raw
                .strip_prefix("[!")
                .unwrap_or(raw)
                .trim_start_matches(['\\', '#']);
            let target = item
                .filter_text
                .as_deref()
                .unwrap_or(&item.label)
                .trim_start_matches(['\\', '#']);
            let score = if query.is_empty() {
                0
            } else {
                let atom = queries.entry(query).or_insert_with(|| {
                    Atom::new(
                        query,
                        CaseMatching::Smart,
                        Normalization::Smart,
                        AtomKind::Fuzzy,
                        false,
                    )
                });
                let Some(score) = atom.score(
                    Utf32Str::new(target, &mut buf),
                    matcher.get_or_insert_with(|| Matcher::new(nucleo_matcher::Config::DEFAULT)),
                ) else {
                    continue;
                };
                score
            };
            scored.push((!target.starts_with(query), Reverse(score), item));
        }
        scored.sort_by(|a, b| (a.0, &a.2.sort_text, a.1).cmp(&(b.0, &b.2.sort_text, b.1)));
        scored.into_iter().map(|(_, _, item)| item).collect()
    }
}

struct Latex;
impl CompletionProvider for Latex {
    fn id(&self) -> &'static str {
        "latex"
    }
    fn trigger_chars(&self) -> &'static [&'static str] {
        &["\\"]
    }
    fn provide(&self, ctx: &CompletionContext<'_>) -> Option<Vec<CompletionCandidate>> {
        let (before, word) = ctx.line()?.rsplit_once('\\')?;
        if !ctx.enabled.latex_completion
            || !word.bytes().all(|b| b.is_ascii_alphabetic())
            || before.ends_with('\\')
            || ctx.in_code()
        {
            return None;
        }
        let range = ctx.cursor_byte - word.len() - 1..ctx.cursor_byte;
        let mut items = vec![];
        for (name, snippet, description) in [
            ("frac", r"\frac{${1:a}}{${2:b}}", "分数"),
            ("sum", r"\sum_{${1:i=1}}^{${2:n}}", "求和 ∑"),
            ("int", r"\int_{${1:a}}^{${2:b}}", "积分 ∫"),
            ("sqrt", r"\sqrt{${1:x}}", "平方根 √"),
            ("lim", r"\lim_{${1:x \to \infty}}", "极限"),
            (
                "begin{aligned}",
                "\\begin{aligned}\n  ${1}\n\\end{aligned}",
                "对齐公式",
            ),
            (
                "begin{pmatrix}",
                "\\begin{pmatrix}\n  ${1}\n\\end{pmatrix}",
                "圆括号矩阵",
            ),
            ("mathfrak", r"\mathfrak{${1:g}}", "哥特体"),
            ("mathbb", r"\mathbb{${1:R}}", "黑板粗体"),
            ("mathcal", r"\mathcal{${1:L}}", "花体"),
            ("tfrac", r"\tfrac{${1:a}}{${2:b}}", "行内分数"),
            ("text", r"\text{${1}}", "文本"),
            ("vec", r"\vec{${1:v}}", "向量"),
            ("prod", r"\prod_{${1:i=1}}^{${2:n}}", "连乘 ∏"),
        ] {
            let mut c = CompletionCandidate::new(
                &format!("\\{name}"),
                CompletionKind::Snippet,
                description,
                range.clone(),
            );
            c.insert_text = snippet.into();
            c.documentation = Some(snippet.into());
            items.push(c);
        }
        for (name, symbol) in [
            ("frown", "⌢"),
            ("alpha", "α"),
            ("beta", "β"),
            ("gamma", "γ"),
            ("delta", "δ"),
            ("epsilon", "ε"),
            ("zeta", "ζ"),
            ("eta", "η"),
            ("theta", "θ"),
            ("iota", "ι"),
            ("kappa", "κ"),
            ("lambda", "λ"),
            ("mu", "μ"),
            ("nu", "ν"),
            ("xi", "ξ"),
            ("omicron", "ο"),
            ("pi", "π"),
            ("rho", "ρ"),
            ("sigma", "σ"),
            ("tau", "τ"),
            ("upsilon", "υ"),
            ("phi", "φ"),
            ("chi", "χ"),
            ("psi", "ψ"),
            ("omega", "ω"),
            ("Delta", "Δ"),
            ("Gamma", "Γ"),
            ("Sigma", "Σ"),
            ("Omega", "Ω"),
            ("Pi", "Π"),
            ("Theta", "Θ"),
            ("Lambda", "Λ"),
            ("Phi", "Φ"),
            ("approx", "≈"),
            ("neq", "≠"),
            ("le", "≤"),
            ("ge", "≥"),
            ("to", "→"),
            ("Rightarrow", "⇒"),
            ("cdot", "⋅"),
            ("times", "×"),
            ("infty", "∞"),
            ("pm", "±"),
            ("div", "÷"),
            ("in", "∈"),
            ("subset", "⊂"),
            ("partial", "∂"),
            ("nabla", "∇"),
            ("forall", "∀"),
            ("exists", "∃"),
        ] {
            items.push(CompletionCandidate::new(
                &format!("\\{name}"),
                CompletionKind::Value,
                symbol,
                range.clone(),
            ));
        }
        Some(items)
    }
}

struct Callout;
impl CompletionProvider for Callout {
    fn id(&self) -> &'static str {
        "callout"
    }
    fn trigger_chars(&self) -> &'static [&'static str] {
        &["[", "!"]
    }
    fn provide(&self, ctx: &CompletionContext<'_>) -> Option<Vec<CompletionCandidate>> {
        let line = ctx.line()?.trim_start();
        let word = line
            .strip_prefix('>')?
            .trim_start_matches(['>', ' ', '\t'])
            .strip_prefix("[!")?;
        if !ctx.enabled.callout_completion
            || !word.bytes().all(|c| c.is_ascii_alphabetic())
            || ctx.in_code()
        {
            return None;
        }
        let mut range = ctx.cursor_byte - word.len() - 2..ctx.cursor_byte;
        if ctx.doc_text[range.end..].starts_with(']') {
            range.end += 1
        }
        let mut items = vec![];
        for (name, detail) in [
            ("note", "笔记"),
            ("info", "信息"),
            ("tip", "提示"),
            ("important", "重要"),
            ("warning", "警告"),
            ("danger", "危险"),
            ("caution", "谨慎"),
            ("question", "问题"),
            ("cite", "引文"),
            ("summary", "摘要"),
            ("quote", "引用"),
            ("attention", "注意"),
        ] {
            let mut c =
                CompletionCandidate::new(name, CompletionKind::Keyword, detail, range.clone());
            c.insert_text = format!("[!{name}]");
            items.push(c);
        }
        let mut fold =
            CompletionCandidate::new("tip +", CompletionKind::Snippet, "可折叠提示", range);
        fold.insert_text = "[!tip]+ ${1:标题}".into();
        items.push(fold);
        Some(items)
    }
}

struct VaultPaths;
impl CompletionProvider for VaultPaths {
    fn id(&self) -> &'static str {
        "vault_path"
    }
    fn trigger_chars(&self) -> &'static [&'static str] {
        &["(", "/", "#"]
    }
    fn provide(&self, ctx: &CompletionContext<'_>) -> Option<Vec<CompletionCandidate>> {
        let (label, dest) = ctx.line()?.rsplit_once("](")?;
        let (prefix, _) = label.rsplit_once('[')?;
        if !ctx.enabled.path_completion || dest.contains([')', ' ', '\t']) || ctx.in_code() {
            return None;
        }
        if let Some((path, fragment)) = dest.split_once('#') {
            let target = VaultPath::resolve_from(ctx.current_note, path).ok()?;
            let current;
            let headings = if &target == ctx.current_note {
                current = slugify_headings(ctx.doc_text);
                &current
            } else {
                ctx.snapshot.headings_by_note.get(&target)?
            };
            return Some(
                headings
                    .iter()
                    .map(|h| {
                        CompletionCandidate::new(
                            &format!("#{}", h.anchor),
                            CompletionKind::Value,
                            &h.text,
                            ctx.cursor_byte - fragment.len() - 1..ctx.cursor_byte,
                        )
                    })
                    .collect(),
            );
        }
        let image = prefix.ends_with('!');
        let mut items = vec![];
        for (paths, asset) in [
            (&ctx.snapshot.note_paths, false),
            (&ctx.snapshot.asset_paths, true),
        ] {
            for path in paths {
                let mut c = CompletionCandidate::new(
                    path.as_str(),
                    CompletionKind::File,
                    if asset { "媒体" } else { "笔记" },
                    ctx.cursor_byte - dest.len()..ctx.cursor_byte,
                );
                c.insert_text = path.to_markdown_link();
                c.sort_text = Some(if asset == image { "0" } else { "1" }.into());
                items.push(c);
            }
        }
        Some(items)
    }
}

struct CodeLanguage;
impl CompletionProvider for CodeLanguage {
    fn id(&self) -> &'static str {
        "code_lang"
    }
    fn trigger_chars(&self) -> &'static [&'static str] {
        &["`", "~"]
    }
    fn provide(&self, ctx: &CompletionContext<'_>) -> Option<Vec<CompletionCandidate>> {
        let line = ctx.line()?;
        let trimmed = line.trim_start_matches(' ');
        let marker = trimmed.chars().next()?;
        if !ctx.enabled.code_lang_completion
            || line.len() - trimmed.len() > 3
            || !matches!(marker, '`' | '~')
        {
            return None;
        }
        let word = trimmed.trim_start_matches(marker);
        if trimmed.len() - word.len() < 3 || word.contains(char::is_whitespace) {
            return None;
        }
        let start = ctx.cursor_byte - trimmed.len();
        if !parser(ctx.doc_text)
            .into_offset_iter()
            .take_while(|(_, r)| r.start <= start)
            .any(|(e, r)| r.start == start && matches!(e, Event::Start(Tag::CodeBlock(_))))
        {
            return None;
        }
        // Auto-close may have paired the third backtick. Consume just its
        // solitary mate so the accepted language is a valid fence info string.
        let tail = ctx.doc_text[ctx.cursor_byte..].lines().next();
        let paired = marker == '`' && tail == Some("`");
        let range = ctx.cursor_byte - word.len()..ctx.cursor_byte + usize::from(paired);
        const LANGUAGES: &str = concat!(
            "rust typescript javascript python bash json toml yaml sql html css cpp c go ",
            "java markdown mermaid latex diff dockerfile nix glsl wgsl kotlin swift ruby ",
            "lua xml sh zsh powershell csharp php dart scala zig tsx jsx vue scss r haskell text",
        );
        Some(
            LANGUAGES
                .split_whitespace()
                .map(|lang| {
                    CompletionCandidate::new(
                        lang,
                        CompletionKind::Keyword,
                        "代码块语言",
                        range.clone(),
                    )
                })
                .collect(),
        )
    }
}
