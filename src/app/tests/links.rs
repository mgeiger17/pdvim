use super::*;

fn pointer_button(point: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn clicking_internal_links_handles_zoom_density_and_both_page_rotations() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("click-links.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| {
        !app.loading && app.links.contains_key(&0)
    });
    let size = vec2(1100.0, 850.0);
    for density in [1.0, 2.0] {
        ctx.set_pixels_per_point(density);
        // egui applies a density change on the next pass; settle the viewport
        // before constructing pointer coordinates in logical pixels.
        frame(&mut app, &ctx, vec![], size);
        frame(&mut app, &ctx, vec![], size);
        for rotation in 0..4 {
            for source in [0, 2] {
                app.rotation = rotation;
                app.set_zoom(0.7);
                app.scroll = vec2(0.0, app.layout().pages[source].top());
                frame(&mut app, &ctx, vec![], size);
                wait(&mut app, &ctx, |app| app.links.contains_key(&source));
                let link = app.links[&source][0];
                let page = geometry::pixel_aligned_page(
                    app.layout().pages[source].translate(app.viewport.min.to_vec2() - app.scroll),
                    density,
                );
                let point = geometry::screen_rect(link.rect, page, rotation).center();
                assert!(app.viewport.contains(point));
                let output = frame(&mut app, &ctx, vec![Event::PointerMoved(point)], size);
                assert_eq!(
                    output.platform_output.cursor_icon,
                    egui::CursorIcon::PointingHand,
                    "density={density}, rotation={rotation}, source={source}, pointer={point:?}, scroll={:?}",
                    app.scroll
                );
                frame(&mut app, &ctx, vec![pointer_button(point, true)], size);
                frame(&mut app, &ctx, vec![pointer_button(point, false)], size);
                let target = geometry::rotate(link.position.unwrap(), rotation);
                assert!((app.scroll.y - app.layout().offset(link.page, target.y)).abs() < 0.01);
                assert_eq!(app.zoom, 0.7);
                assert_eq!(app.rotation, rotation);
                assert!(app.selection.is_none());
            }
        }
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn dragging_link_text_selects_without_navigation_and_modal_picker_blocks_links() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("select-link.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| {
        app.links.contains_key(&0) && app.text.contains_key(&0)
    });
    app.set_zoom(0.7);
    app.scroll = Vec2::ZERO;
    let size = vec2(1100.0, 850.0);
    frame(&mut app, &ctx, vec![], size);
    let page = geometry::pixel_aligned_page(
        app.layout().pages[0].translate(app.viewport.min.to_vec2()),
        ctx.pixels_per_point(),
    );
    let point = geometry::screen_rect(app.links[&0][0].rect, page, 0).center();
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(point), pointer_button(point, true)],
        size,
    );
    let end = point + vec2(40.0, 0.0);
    frame(&mut app, &ctx, vec![Event::PointerMoved(end)], size);
    frame(&mut app, &ctx, vec![pointer_button(end, false)], size);
    assert!(app.selection.is_some());
    assert_eq!(app.scroll.y, 0.0);
    app.act(Action::CommandPalette, &ctx);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(point), pointer_button(point, true)],
        size,
    );
    frame(&mut app, &ctx, vec![pointer_button(point, false)], size);
    assert_eq!(app.scroll.y, 0.0);
    assert!(app.link_at(pos2(0.0, -1.0), &[(0, page)]).is_none());
    app.clear_page_data();
    assert!(app.links.is_empty());
    assert!(app.links_requested.is_empty());
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn live_reload_discards_links_to_removed_pages() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("changing-links.pdf")),
        find: false,
        screenshot: None,
    };
    let mut config = Config::load(&launch.config).unwrap();
    config.live_reload.poll_interval_ms = 100;
    config.live_reload.debounce_ms = 100;
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| {
        app.links.get(&0).is_some_and(|links| links.len() == 2)
    });
    let before = app.doc_id;
    dir.pdf_version("changing-links.pdf", "Reloaded", 1);
    wait(&mut app, &ctx, |app| {
        app.doc_id != before && app.links.get(&0).is_some_and(Vec::is_empty)
    });
    assert_eq!(app.sizes.len(), 1);
    assert!(app.links.values().all(Vec::is_empty));
}
