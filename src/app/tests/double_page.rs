use super::*;

fn app(dir: &TestDir) -> (egui::Context, Pdvim) {
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("double.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| app.text.contains_key(&0));
    (ctx, app)
}

fn toggle(app: &mut Pdvim, ctx: &egui::Context) {
    press(app, ctx, " ");
    press(app, ctx, "d");
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn double_page_toggle_fits_spreads_and_locks_rotation_through_all_command_paths() {
    let dir = TestDir::new();
    let (ctx, mut app) = app(&dir);
    let bytes = std::fs::read(app.path.as_ref().unwrap()).unwrap();
    app.rotation = 1;
    toggle(&mut app, &ctx);
    assert!(app.config.appearance.double_page);
    assert_eq!(app.rotation, 0);
    let layout = app.layout();
    assert!((layout.spreads[0].width() - app.viewport.width()).abs() < 0.01);
    assert_eq!(layout.pages[0].top(), layout.pages[1].top());
    assert!(
        layout
            .pages
            .iter()
            .all(|page| page.height() >= page.width())
    );
    app.scroll.y = layout.spreads[0].height() * 0.25;
    special(&mut app, &ctx, Key::D, egui::Modifiers::CTRL);
    assert_eq!(app.position().page, 2);
    assert!((app.position().fraction - 0.25).abs() < 0.01);
    special(&mut app, &ctx, Key::U, egui::Modifiers::CTRL);
    assert_eq!(app.position().page, 0);
    for key in ["r", "R"] {
        press(&mut app, &ctx, key);
        assert_eq!(app.rotation, 0);
    }
    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "Rotate Document Clockwise");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.rotation, 0);
    app.jump_page(2, 0.0);
    for key in ["w", "h", "z"] {
        press(&mut app, &ctx, "z");
        press(&mut app, &ctx, key);
        assert!((app.scroll.y - app.layout().pages[2].top()).abs() < 0.01);
    }
    toggle(&mut app, &ctx);
    assert!(!app.config.appearance.double_page);
    assert_eq!(app.position().page, 2);
    assert_eq!(app.rotation, 0);
    press(&mut app, &ctx, "r");
    assert_eq!(app.rotation, 1);
    assert_eq!(std::fs::read(app.path.as_ref().unwrap()).unwrap(), bytes);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn double_page_mouse_geometry_highlights_and_rasters_follow_both_pages_and_portrait_rotation() {
    let dir = TestDir::new();
    let (ctx, mut app) = app(&dir);
    toggle(&mut app, &ctx);
    for index in 0..3 {
        app.jump_page(index, 0.0);
        wait(&mut app, &ctx, |app| {
            app.text.contains_key(&index) && app.links.contains_key(&index)
        });
        for density in [1.0, 2.0] {
            ctx.set_pixels_per_point(density);
            frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            app.set_zoom(1.2);
            app.jump_page(index, 0.0);
            frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            let rect = geometry::pixel_aligned_page(
                app.layout().pages[index].translate(app.viewport.min.to_vec2() - app.scroll),
                density,
            );
            let rotation = app.page_rotation(index);
            let glyph = app.text[&index]
                .iter()
                .find(|glyph| glyph.rect.is_positive() && !glyph.text.trim().is_empty())
                .unwrap();
            let point = geometry::screen_rect(glyph.rect, rect, rotation).center();
            assert!(
                app.viewport.contains(point),
                "page={index}, density={density}, rotation={rotation}, point={point:?}, viewport={:?}, rect={rect:?}, scroll={:?}",
                app.viewport,
                app.scroll
            );
            assert_eq!(app.text_point(point, &[(index, rect)]).unwrap().page, index);
            for link in &app.links[&index] {
                let point = geometry::screen_rect(link.rect, rect, rotation).center();
                if app.viewport.contains(point) {
                    assert_eq!(
                        app.link_at(point, &[(index, rect)]).unwrap().page,
                        link.page
                    );
                }
            }
            app.selection = Some((
                TextPoint {
                    page: index,
                    index: 0,
                },
                TextPoint {
                    page: index,
                    index: 4,
                },
            ));
            app.highlight_selection();
            assert!(!app.highlight_rects[&index].is_empty());
            let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            let expected: Vec<_> = app.highlight_rects[&index]
                .iter()
                .map(|bounds| geometry::screen_rect(*bounds, rect, rotation))
                .collect();
            let fill = Color32::from_rgba_unmultiplied(229, 199, 91, 85);
            for expected in expected {
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(actual) if actual.fill == fill && actual.rect == expected)));
            }
            let [width, height] = geometry::page_raster_size(
                rect,
                rotation,
                density,
                app.config.rendering.max_page_pixels,
                ctx.input(|input| input.max_texture_side),
            );
            let key = RenderKey {
                document: app.doc_id,
                page: index,
                width,
                height,
            };
            wait(&mut app, &ctx, |app| app.textures.contains_key(&key));
        }
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn double_page_restore_reload_and_right_page_navigation_preserve_rotation_lock() {
    let dir = TestDir::new();
    let (ctx, mut app) = app(&dir);
    toggle(&mut app, &ctx);
    app.restore = Some(Position {
        page: 1,
        fraction: 0.2,
        rotation: 2,
        zoom: 1.2,
        horizontal: 0.0,
    });
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    assert_eq!(app.rotation, 0);
    special(&mut app, &ctx, Key::G, egui::Modifiers::CTRL);
    press(&mut app, &ctx, "2");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.scroll.y, app.layout().pages[1].top());
    assert!(app.scroll.x > 0.0);
    assert_eq!(app.position().page, 1);
    toggle(&mut app, &ctx);
    assert_eq!(app.position().page, 1);
    toggle(&mut app, &ctx);
    app.set_zoom(1.2);
    app.scroll = Vec2::ZERO;
    app.act(Action::TableOfContents, &ctx);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    special(&mut app, &ctx, Key::ArrowDown, egui::Modifiers::NONE);
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!((app.scroll.y - app.layout().offset(1, 0.3)).abs() < 0.01);
    assert!(app.scroll.x > 0.0);
    app.start_search("Alpha".into(), 1);
    wait(&mut app, &ctx, |app| !app.searching);
    for _ in 0..app.matches.len() {
        app.act(Action::NextMatch, &ctx);
        let found = &app.matches[app.current_match.unwrap()];
        let target = geometry::screen_rect(
            found.rects[0],
            app.layout().pages[found.page],
            app.page_rotation(found.page),
        );
        assert!(
            (app.scroll.y - (target.top() - app.viewport.height() * 0.25).max(0.0)).abs() < 0.01
        );
    }
    app.open(
        app.path.clone().unwrap(),
        Some(Position {
            rotation: 3,
            ..Position::default()
        }),
        &ctx,
    );
    wait(&mut app, &ctx, |app| !app.loading && app.restore.is_none());
    assert!(app.config.appearance.double_page);
    assert_eq!(app.rotation, 0);
    let id = app.doc_id;
    dir.pdf_version("double.pdf", "Omega", 1);
    wait(&mut app, &ctx, |app| {
        app.doc_id != id && app.text.contains_key(&0)
    });
    assert!(app.config.appearance.double_page);
    assert_eq!(app.rotation, 0);
    assert_eq!(app.layout().pages.len(), 1);
    assert!(app.scroll.y < app.layout().height);
    assert_eq!(app.scroll.x, 0.0);
}
