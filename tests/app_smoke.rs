use nsh_app_lava::{App, ui::controls::TITLE_BAR_HEIGHT};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{ColorScheme, EngineConfig, Points, Root, Size};
use nsh_testing::Headless;

const OPEN: &str = "role:button[打开知识库]";

fn launch(width: f32, height: f32) -> Result<Headless, String> {
    let mut environment = nsh_engine::Environment::default();
    if width >= 840.0 {
        environment.os = Os::Linux;
        environment.idiom = Idiom::Desktop;
    } else {
        environment.os = Os::Android;
    }
    let mut app = Headless::start(EngineConfig {
        environment,
        viewport: Size::new(Points(width), Points(height)),
        ..EngineConfig::new(Root::of::<App>())
    })
    .map_err(|e| e.to_string())?;
    app.wait_for("欢迎使用 Lava")?;
    app.wait_for("text:Lava")?;
    Ok(app)
}

fn primary_fill(app: &Headless) -> Result<u32, String> {
    app.screen()
        .view_style(OPEN)?
        .ok_or("missing open vault button")?
        .background_color
        .ok_or_else(|| "missing open vault button fill".into())
}

fn check_welcome(app: &Headless, width: f32, height: f32) -> Result<(), String> {
    let screen = app.screen();
    assert_eq!(screen.count("id:welcome >> role:button")?, 1);
    for removed in ["id:appearance", "role:button[新建笔记]", "role:radio"] {
        assert!(!screen.matches(removed)?, "{removed}");
    }
    let intro = screen
        .layout("id:welcome")?
        .ok_or("missing welcome")?
        .bounds;
    assert!(
        (intro.size.width.0 - (width - 32.).min(500.)).abs() <= 1.,
        "{intro:?}"
    );
    assert!(
        (intro.origin.x.0 + intro.size.width.0 / 2. - width / 2.).abs() <= 1.,
        "{intro:?}"
    );
    let center_y = (height + TITLE_BAR_HEIGHT) / 2.;
    assert!(
        (intro.origin.y.0 + intro.size.height.0 / 2. - center_y).abs() <= 1.,
        "{intro:?}"
    );
    let button = screen.layout(OPEN)?.ok_or(OPEN)?;
    assert!(!button.hidden && !button.clipped);
    let b = button.bounds;
    assert!(b.size.height.0 >= 48. && b.size.width.0 >= 48., "{b:?}");
    assert!(
        (b.origin.x.0 + b.size.width.0 / 2. - width / 2.).abs() <= 1.,
        "{b:?}"
    );
    Ok(())
}

#[test]
fn desktop_welcome_stays_centered_across_window_classes() -> Result<(), String> {
    let mut app = launch(1280., 820.)?;
    check_welcome(&app, 1280., 820.)?;
    for (width, height) in [(1440., 900.), (1024., 768.), (720., 900.), (393., 852.)] {
        app.set_viewport(Size::new(Points(width), Points(height)))?;
        check_welcome(&app, width, height)?;
    }
    Ok(())
}

#[test]
fn mobile_welcome_reports_folder_picker_errors_inline() -> Result<(), String> {
    let mut app = launch(393., 852.)?;
    check_welcome(&app, 393., 852.)?;
    app.press(OPEN)?;
    app.wait_for("暂时无法打开知识库。")?;
    Ok(())
}

#[test]
fn keyboard_navigation_with_reduced_motion() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = launch(1024., 768.)?;
    app.set_environment("reduced motion", |e| e.reduce_motion = true)?;
    let vault = tempfile::tempdir()?;
    app.on_open_dialog(vec![vault.path().to_owned()])?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:file-tree")?;
    assert!(!app.screen().matches("id:welcome")?);
    Ok(())
}

#[test]
fn android_wallpaper_and_base_tokens_follow_the_palette() -> Result<(), String> {
    use lava_core::theme::MonetSeedPreset;
    use nsh_app_lava::ui::theme::m3_color_from_rgb;
    use nsh_m3::theme::{SchemeVariant, Theme};

    let mut app = launch(393., 852.)?;
    let background = |app: &Headless| -> Result<_, String> {
        Ok(app
            .screen()
            .view_style("id:title-bar")?
            .ok_or("missing title bar")?
            .background_color)
    };
    let original = (primary_fill(&app)?, background(&app)?);
    let moss = m3_color_from_rgb(MonetSeedPreset::ForestMoss.color());
    let palette = Theme::from_seed(moss, SchemeVariant::TonalSpot, 0.);
    app.set_environment("wallpaper accent", |env| {
        env.accent_color = Some(moss.into())
    })?;
    assert_ne!(primary_fill(&app)?, original.0);
    assert_eq!(primary_fill(&app)?, palette.light.primary.0);
    assert_eq!(background(&app)?, Some(palette.light.surface.0));
    app.set_environment("dark system theme", |env| {
        env.color_scheme = ColorScheme::Dark
    })?;
    assert_eq!(background(&app)?, Some(palette.dark.surface.0));
    assert_eq!(primary_fill(&app)?, palette.dark.primary.0);
    app.set_environment("restore system defaults", |env| {
        env.color_scheme = ColorScheme::Light;
        env.accent_color = None;
    })?;
    assert_eq!((primary_fill(&app)?, background(&app)?), original);
    Ok(())
}

#[test]
fn open_vault_hover_changes_fill_without_moving() -> Result<(), String> {
    let mut app = launch(1280., 820.)?;
    let before = app.screen().layout(OPEN)?.ok_or(OPEN)?.bounds;
    let fill = primary_fill(&app)?;
    app.hover(OPEN)?;
    assert_ne!(primary_fill(&app)?, fill);
    assert_eq!(app.screen().layout(OPEN)?.ok_or(OPEN)?.bounds, before);
    Ok(())
}
