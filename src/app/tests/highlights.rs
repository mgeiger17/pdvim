use super::*;

fn app(dir: &TestDir, file: PathBuf) -> (egui::Context, Pdvim) {
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(file),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| app.text.contains_key(&0));
    (ctx, app)
}

fn select_alpha(app: &mut Pdvim) {
    app.selection = Some((
        TextPoint { page: 0, index: 4 },
        TextPoint { page: 0, index: 0 },
    ));
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn delete_highlight_group_lists_ids_and_deletes_only_the_current_document_target() {
    let dir = TestDir::new();
    let (ctx, mut app) = app(&dir, dir.pdf("delete.pdf"));
    select_alpha(&mut app);
    press(&mut app, &ctx, "H");
    let first = app.highlights[0].clone();
    let other = dir.pdf("other.pdf");
    let other_id = app.store.add_highlight(&other, &first.spans).unwrap();
    app.selection = Some((
        TextPoint { page: 0, index: 1 },
        TextPoint { page: 0, index: 4 },
    ));
    press(&mut app, &ctx, "H");
    let id = app.highlights[1].id;
    press(&mut app, &ctx, "d");
    press(&mut app, &ctx, "h");
    let picker = app.picker.as_ref().unwrap();
    assert!(picker.kind == Kind::DeleteHighlight);
    assert_eq!(picker.rows.len(), 2);
    assert!(picker.rows[1].label.starts_with(&format!("{id}  ")));
    press(&mut app, &ctx, &other_id.to_string());
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_some());
    assert_eq!(app.highlights.len(), 2);
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_eq!(app.highlights.len(), 2);
    press(&mut app, &ctx, "d");
    press(&mut app, &ctx, "h");
    press(&mut app, &ctx, &id.to_string());
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert_eq!(app.highlights, [first]);
    assert_eq!(app.store.highlights(&other).unwrap()[0].id, other_id);
    press(&mut app, &ctx, "d");
    press(&mut app, &ctx, "h");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.highlights.is_empty());
    press(&mut app, &ctx, "d");
    press(&mut app, &ctx, "h");
    assert!(app.picker.as_ref().unwrap().rows.is_empty());
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_some());
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn highlight_commands_search_switch_restart_and_delete_leave_pdf_unchanged() {
    let dir = TestDir::new();
    let file = dir.pdf("one.pdf");
    let bytes = std::fs::read(&file).unwrap();
    let other = dir.pdf("two.pdf");
    let (ctx, mut app) = app(&dir, file.clone());
    select_alpha(&mut app);
    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "Highlight Selected Text");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.highlights.len(), 1);
    assert_eq!(app.highlights[0].text(), "Alpha");
    assert!(app.selection.is_none());
    assert_eq!(app.highlight_rects[&0].len(), 5);
    select_alpha(&mut app);
    app.act(Action::HighlightSelection, &ctx);
    assert_eq!(app.highlights.len(), 1);
    let id = app.highlights[0].id;
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "h");
    assert!(
        app.picker
            .as_ref()
            .is_some_and(|picker| picker.kind == Kind::Highlights)
    );
    press(&mut app, &ctx, "aLP");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    app.open(other, None, &ctx);
    assert!(app.highlights.is_empty());
    assert!(app.highlight_rects.is_empty());
    app.act(Action::ListHighlights, &ctx);
    assert!(app.picker.as_ref().unwrap().rows.is_empty());
    drop(app);
    let (ctx, mut reopened) = self::app(&dir, file.clone());
    assert_eq!(reopened.highlights[0].id, id);
    assert_eq!(reopened.highlight_rects[&0].len(), 5);
    reopened.act(Action::DeleteHighlight, &ctx);
    frame(&mut reopened, &ctx, vec![], vec2(1100.0, 850.0));
    special(&mut reopened, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_eq!(reopened.highlights.len(), 1);
    reopened.act(Action::DeleteHighlight, &ctx);
    special(&mut reopened, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(reopened.highlights.is_empty());
    assert!(reopened.highlight_rects[&0].is_empty());
    assert_eq!(std::fs::read(file).unwrap(), bytes);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn multi_page_highlights_wait_for_all_text_and_survive_live_reload_safely() {
    let dir = TestDir::new();
    let file = dir.pdf("live-highlights.pdf");
    let (ctx, mut app) = app(&dir, file);
    app.selection = Some((
        TextPoint { page: 0, index: 0 },
        TextPoint { page: 1, index: 4 },
    ));
    app.text.remove(&1);
    app.act(Action::HighlightSelection, &ctx);
    assert!(app.highlights.is_empty());
    assert_eq!(
        app.message.as_ref().unwrap().0,
        "Selected text is still loading"
    );
    wait(&mut app, &ctx, |app| app.text.contains_key(&1));
    app.act(Action::HighlightSelection, &ctx);
    assert_eq!(app.highlights[0].spans.len(), 2);
    assert!(!app.highlight_rects[&0].is_empty());
    let id = app.doc_id;
    dir.pdf_version("live-highlights.pdf", "Omega", 1);
    wait(&mut app, &ctx, |app| {
        app.doc_id != id && app.text.contains_key(&0)
    });
    assert_eq!(app.highlights.len(), 1);
    assert!(app.highlight_rects[&0].is_empty());
    assert!(!app.highlight_rects.contains_key(&1));
    assert!(
        app.store
            .highlights(app.path.as_ref().unwrap())
            .unwrap()
            .len()
            == 1
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn highlights_follow_page_geometry_at_every_zoom_and_rotation() {
    let dir = TestDir::new();
    let (ctx, mut app) = app(&dir, dir.pdf("geometry.pdf"));
    select_alpha(&mut app);
    press(&mut app, &ctx, "H");
    let saved = app.highlights.clone();
    let fill = Color32::from_rgba_unmultiplied(229, 199, 91, 85);
    for rotation in 0..4 {
        for zoom in [0.6, 1.5] {
            app.rotation = rotation;
            app.zoom = zoom;
            app.fit_mode = None;
            app.select_highlight(saved[0].id, false);
            app.scroll.y += 0.173;
            let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            let page = geometry::pixel_aligned_page(
                app.layout().pages[0].translate(app.viewport.min.to_vec2() - app.scroll),
                ctx.pixels_per_point(),
            );
            let expected: Vec<_> = app.highlight_rects[&0]
                .iter()
                .map(|bounds| geometry::screen_rect(*bounds, page, rotation))
                .collect();
            let actual: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
                    _ => None,
                })
                .collect();
            assert_eq!(actual, expected);
            let id = app.highlights[0].id;
            app.select_highlight(id, false);
            let target =
                geometry::screen_rect(saved[0].spans[0].anchor, app.layout().pages[0], rotation);
            assert!(
                (app.scroll.y - (target.top() - app.viewport.height() * 0.25).max(0.0)).abs()
                    < 0.01
            );
            assert_eq!(app.zoom, zoom);
            assert_eq!(app.rotation, rotation);
        }
    }
    assert_eq!(app.highlights, saved);
}
