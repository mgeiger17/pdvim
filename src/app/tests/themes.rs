use super::*;
use crate::theme::Theme;

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn theme_switches_repaint_pdf_margins_without_rerendering_or_changing_the_document() {
    let dir = TestDir::new();
    let file = dir.pdf("themes.pdf");
    let bytes = std::fs::read(&file).unwrap();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(file.clone()),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| !app.loading && !app.sizes.is_empty());
    app.set_zoom(0.5);
    wait(&mut app, &ctx, |app| {
        !app.textures.is_empty() && app.requested.is_empty()
    });
    let position = app.position();
    let document = app.doc_id;
    let textures: HashMap<_, _> = app
        .textures
        .iter()
        .map(|(key, cached)| (*key, cached.texture.id()))
        .collect();
    for (action, theme, color) in [
        (Action::UseLightTheme, Theme::Light, Color32::WHITE),
        (Action::UseDarkTheme, Theme::Dark, Color32::from_gray(24)),
        (Action::UseLightTheme, Theme::Light, Color32::WHITE),
    ] {
        press(&mut app, &ctx, ":");
        press(&mut app, &ctx, action.title());
        special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
        assert!(app.picker.is_none());
        assert_eq!(app.config.appearance.theme, theme);
        let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        for x in [app.viewport.left() + 4.0, app.viewport.right() - 20.0] {
            let point = pos2(x, app.viewport.center().y);
            let painted = output
                .shapes
                .iter()
                .rev()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.rect.contains(point) && shape.clip_rect.contains(point) =>
                    {
                        Some(rect.fill)
                    }
                    _ => None,
                });
            assert_eq!(painted, Some(color), "PDF margin does not match the theme");
        }
        assert_eq!(app.position(), position);
        assert_eq!(app.doc_id, document);
        for (key, texture) in &textures {
            assert_eq!(app.textures[key].texture.id(), *texture);
        }
    }
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "T");
    assert_eq!(app.config.appearance.theme, Theme::Dark);
    app.config.appearance.background = "#223344".into();
    app.act(Action::UseCustomTheme, &ctx);
    assert_eq!(
        app.config.appearance.palette().background,
        config::color("#223344").unwrap()
    );
    app.act(Action::UseLightTheme, &ctx);
    app.act(Action::UseCustomTheme, &ctx);
    assert_eq!(app.config.appearance.background, "#223344");
    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, " T");
    assert_eq!(app.config.appearance.theme, Theme::Custom);
    assert_eq!(std::fs::read(file).unwrap(), bytes);
}
