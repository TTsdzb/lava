use super::*;
use syntect::highlighting::{StyleModifier, ThemeItem, ThemeSettings};
use two_face::theme::EmbeddedThemeName::*;

fn color(hex: u32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color { r, g, b, a: 255 }
}

fn chrome(colors: [u32; 8]) -> CodeChromePalette {
    let [
        base,
        mantle,
        crust,
        active_line,
        selection,
        line_number,
        cursor,
        text,
    ] = colors.map(|c| color(c).into());
    CodeChromePalette {
        base,
        mantle,
        crust,
        active_line,
        selection,
        line_number,
        cursor,
        text,
    }
}

fn structured(name: &str, ui: [u32; 8], tokens: [u32; 7]) -> Theme {
    let scopes = [
        "comment, punctuation.definition.comment",
        "keyword, storage.type, storage.modifier",
        "entity.name.function, support.function, variable.function, meta.function-call",
        "string, constant.other.symbol",
        "entity.name.type, support.type, support.class, entity.name.tag",
        "constant.numeric, constant.language, constant.character, variable.other.constant",
        "keyword.operator, punctuation.separator, punctuation.accessor",
    ];
    Theme {
        name: Some(name.into()),
        settings: ThemeSettings {
            background: Some(color(ui[0])),
            foreground: Some(color(ui[7])),
            caret: Some(color(ui[6])),
            selection: Some(color(ui[4])),
            line_highlight: Some(color(ui[3])),
            ..Default::default()
        },
        scopes: scopes
            .into_iter()
            .zip(tokens)
            .map(|(scope, c)| {
                (
                    scope,
                    c,
                    scope.starts_with("comment").then_some(FontStyle::ITALIC),
                )
            })
            .chain([
                (
                    "markup.heading, entity.name.section",
                    tokens[2],
                    Some(FontStyle::BOLD),
                ),
                ("markup.bold", ui[7], Some(FontStyle::BOLD)),
                ("markup.italic", ui[7], Some(FontStyle::ITALIC)),
                (
                    "markup.underline.link",
                    tokens[5],
                    Some(FontStyle::UNDERLINE),
                ),
                ("markup.raw.inline, string.other.link", tokens[3], None),
            ])
            .filter_map(|(scope, c, font_style)| {
                Some(ThemeItem {
                    scope: scope.parse().ok()?,
                    style: StyleModifier {
                        foreground: Some(color(c)),
                        font_style,
                        ..Default::default()
                    },
                })
            })
            .collect(),
        ..Default::default()
    }
}

#[rustfmt::skip]
pub(super) fn themes()->Vec<CodeTheme>{
    let builtins=two_face::theme::extra();
    // Chrome arrays follow CodeChromePalette field order.
    let mut themes:Vec<_>=[
        ("catppuccin-latte","Catppuccin Latte",false,CatppuccinLatte,[0xeff1f5,0xe6e9ef,0xdce0e8,0xe6e9ef,0xbcc0cc,0x9ca0b0,0xdc8a78,0x4c4f69]),
        ("catppuccin-frappe","Catppuccin Frappé",true,CatppuccinFrappe,[0x303446,0x292c3c,0x232634,0x414559,0x51576d,0x737994,0xf2d5cf,0xc6d0f5]),
        ("catppuccin-macchiato","Catppuccin Macchiato",true,CatppuccinMacchiato,[0x24273a,0x1e2030,0x181926,0x363a4f,0x494d64,0x6e738d,0xf4dbd6,0xcad3f5]),
        ("catppuccin-mocha","Catppuccin Mocha",true,CatppuccinMocha,[0x1e1e2e,0x181825,0x11111b,0x313244,0x45475a,0x6c7086,0xf5e0dc,0xcdd6f4]),
        ("nord","Nord",true,Nord,[0x2e3440,0x272c36,0x242933,0x3b4252,0x434c5e,0x616e88,0xd8dee9,0xd8dee9]),
        ("gruvbox-light","Gruvbox Light",false,GruvboxLight,[0xfbf1c7,0xebdbb2,0xd5c4a1,0xebdbb2,0xd5c4a1,0x928374,0x504945,0x3c3836]),
        ("gruvbox-dark","Gruvbox Dark",true,GruvboxDark,[0x282828,0x1d2021,0x141617,0x3c3836,0x504945,0x928374,0xebdbb2,0xebdbb2]),
    ].into_iter().map(|(id,name,is_dark,key,ui)|CodeTheme{id:id.into(),display_name:name.into(),is_dark,chrome:chrome(ui),theme:builtins.get(key).clone()}).collect();

    // Token arrays: comment, keyword, function, string, type, constant, operator.
    for (id,name,is_dark,ui,tokens) in [
        ("github-light","GitHub Light",false,[0xffffff,0xf6f8fa,0xd0d7de,0xf6f8fa,0xb6e3ff,0x6e7781,0x24292f,0x24292f],[0x6e7781,0xcf222e,0x8250df,0x0a3069,0x953800,0x0550ae,0xcf222e]),
        ("github-dark","GitHub Dark",true,[0x0d1117,0x161b22,0x30363d,0x161b22,0x264f78,0x8b949e,0xc9d1d9,0xc9d1d9],[0x8b949e,0xff7b72,0xd2a8ff,0xa5d6ff,0xffa657,0x79c0ff,0xff7b72]),
        ("one-light","One Light",false,[0xfafafa,0xf0f0f0,0xe5e5e6,0xf0f0f0,0xe5e5e6,0x9d9d9f,0x526fff,0x383a42],[0xa0a1a7,0xa626a4,0x4078f2,0x50a14f,0xc18401,0x986801,0x0184bc]),
        ("one-dark","One Dark",true,[0x282c34,0x21252b,0x181a1f,0x2c313c,0x3e4451,0x636d83,0x528bff,0xabb2bf],[0x5c6370,0xc678dd,0x61afef,0x98c379,0xe5c07b,0xd19a66,0x56b6c2]),
        ("tokyo-night-day","Tokyo Night Day",false,[0xe1e2e7,0xd0d5e3,0xc4c8da,0xd5d6db,0xb6bfe2,0x848cb5,0x3760bf,0x3760bf],[0x848cb5,0x9854f1,0x2e7de9,0x587539,0x8c6c3e,0xb15c00,0x007197]),
        ("tokyo-night-night","Tokyo Night",true,[0x1a1b26,0x16161e,0x101014,0x292e42,0x283457,0x565f89,0xc0caf5,0xc0caf5],[0x565f89,0xbb9af7,0x7aa2f7,0x9ece6a,0xe0af68,0xff9e64,0x89ddff]),
        ("tokyo-night-storm","Tokyo Night Storm",true,[0x24283b,0x1f2335,0x1b1e2d,0x292e42,0x2e3c64,0x565f89,0xc0caf5,0xc0caf5],[0x565f89,0xbb9af7,0x7aa2f7,0x9ece6a,0xe0af68,0xff9e64,0x89ddff]),
        ("rose-pine-dawn","Rosé Pine Dawn",false,[0xfaf4ed,0xfffaf3,0xf2e9e1,0xf4ede8,0xdfdad9,0x9893a5,0x575279,0x575279],[0x9893a5,0x286983,0xd7827e,0xea9d34,0x907aa9,0xb4637a,0x56949f]),
        ("rose-pine-moon","Rosé Pine Moon",true,[0x232136,0x2a273f,0x393552,0x2a283e,0x44415a,0x6e6a86,0xe0def4,0xe0def4],[0x6e6a86,0x3e8fb0,0xea9a97,0xf6c177,0xc4a7e7,0xeb6f92,0x9ccfd8]),
        ("rose-pine-main","Rosé Pine",true,[0x191724,0x1f1d2e,0x26233a,0x21202e,0x403d52,0x6e6a86,0xe0def4,0xe0def4],[0x6e6a86,0x31748f,0xebbcba,0xf6c177,0xc4a7e7,0xeb6f92,0x9ccfd8]),
    ]{
        themes.push(CodeTheme{id:id.into(),display_name:name.into(),is_dark,chrome:chrome(ui),theme:structured(name,ui,tokens)});
    }
    themes
}
