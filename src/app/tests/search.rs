use super::*;

fn reader() -> (TestDir, egui::Context, Pdvim) {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("search.pdf")),
        find: false,
        screenshot: None,
    };
    let mut config = Config::load(&launch.config).unwrap();
    config.live_reload.poll_interval_ms = 100;
    config.live_reload.debounce_ms = 100;
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| {
        !app.loading && app.text.contains_key(&0)
    });
    (dir, ctx, app)
}

fn search(app: &mut Pdvim, ctx: &egui::Context, prefix: &str, query: &str) {
    press(app, ctx, prefix);
    press(app, ctx, query);
    special(app, ctx, Key::Enter, egui::Modifiers::NONE);
    wait(app, ctx, |app| !app.searching);
}

fn shows(output: &egui::FullOutput, text: &str) -> bool {
    output.shapes.iter().any(
        |shape| matches!(&shape.shape, egui::Shape::Text(value) if value.galley.job.text == text),
    )
}

fn assert_cancelled(app: &Pdvim) {
    assert!(app.search_bar.is_none());
    assert!(app.search_query.is_empty());
    assert!(app.matches.is_empty());
    assert!(app.current_match.is_none());
    assert!(!app.searching);
    assert!(!app.search_jump_on_completion);
    assert_eq!(app.worker.search.load(Ordering::Relaxed), app.search_serial);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn active_query_stays_visible_without_owning_document_keys_in_both_directions() {
    let (_dir, ctx, mut app) = reader();
    app.config
        .keys
        .insert("previous_match".into(), vec!["N".into(), "p".into()]);
    app.bindings = Bindings::for_platform(&app.config.keys, cfg!(target_os = "macos")).unwrap();
    for prefix in ["/", "?"] {
        search(&mut app, &ctx, prefix, "Alpha");
        assert_eq!(app.matches.len(), 6);
        assert!(!app.input_open());
        assert!(!ctx.wants_keyboard_input());
        let viewport = app.viewport;
        let initial = app.current_match.unwrap();
        for (key, opposite) in [("n", false), ("N", true), ("n", false), ("p", true)] {
            let before = app.current_match.unwrap();
            press(&mut app, &ctx, key);
            let forward = (app.search_direction > 0) != opposite;
            assert_eq!(
                app.current_match,
                Some((before + if forward { 1 } else { 5 }) % 6)
            );
            let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            assert!(shows(&output, "Alpha"));
            assert!(shows(&output, prefix));
            assert!(
                output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text)
                    if text.galley.job.text == "Alpha" && text.pos.x < 80.0)
                }),
                "the confirmed query should stay beside the search prefix"
            );
            assert_eq!(app.viewport, viewport);
        }
        assert_eq!(app.current_match, Some(initial));
        app.scroll.y = 0.0;
        press(&mut app, &ctx, "j");
        assert!(app.scroll.y > 0.0);
        special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
        assert_cancelled(&app);
        let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        assert!(!shows(&output, "Alpha"));
        assert!(app.viewport.height() > viewport.height());
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn empty_results_and_edit_cancellation_preserve_saved_highlights_and_history() {
    let (_dir, ctx, mut app) = reader();
    app.selection = Some((
        TextPoint { page: 0, index: 0 },
        TextPoint { page: 0, index: 4 },
    ));
    app.highlight_selection();
    assert_eq!(app.highlights.len(), 1);
    let saved = app.highlights[0].id;
    search(&mut app, &ctx, "/", "not-in-this-document");
    assert!(app.matches.is_empty());
    let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    assert!(shows(&output, "not-in-this-document"));
    let history = app.store.input_history(HistoryKind::Search).unwrap();
    press(&mut app, &ctx, "/");
    press(&mut app, &ctx, "unfinished");
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_cancelled(&app);
    assert!(!ctx.wants_keyboard_input());
    assert_eq!(app.highlights[0].id, saved);
    assert!(!app.highlight_rects[&0].is_empty());
    assert_eq!(
        app.store.input_history(HistoryKind::Search).unwrap(),
        history
    );
    press(&mut app, &ctx, "/");
    special(&mut app, &ctx, Key::ArrowUp, egui::Modifiers::NONE);
    assert_eq!(
        app.search_bar.as_ref().unwrap().query,
        "not-in-this-document"
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn cancellation_discards_late_results_and_does_not_restart_after_live_reload() {
    let (dir, ctx, mut app) = reader();
    search(&mut app, &ctx, "/", "Alpha");
    let matches = app.matches.clone();
    app.start_search("Alpha".into(), 1);
    assert!(app.searching);
    let serial = app.search_serial;
    app.act(Action::Cancel, &ctx);
    assert!(app.search_serial > serial);
    assert_cancelled(&app);
    let position = app.position();
    // Inject a response already queued before cancellation, independent of worker timing.
    let (sender, receiver) = std::sync::mpsc::channel();
    let original = std::mem::replace(&mut app.worker.receiver, receiver);
    sender
        .send(Response::Matches {
            id: app.doc_id,
            serial,
            matches,
            done: true,
        })
        .unwrap();
    app.receive(&ctx);
    app.worker.receiver = original;
    assert_cancelled(&app);
    assert_eq!(app.position(), position);
    let document = app.doc_id;
    dir.pdf_version("search.pdf", "AlphaUpdated", 3);
    wait(&mut app, &ctx, |app| app.doc_id != document);
    assert_cancelled(&app);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn picker_escape_does_not_cancel_search_but_close_button_and_document_switch_do() {
    let (dir, ctx, mut app) = reader();
    search(&mut app, &ctx, "/", "Alpha");
    press(&mut app, &ctx, ":");
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert_eq!(app.search_query, "Alpha");
    assert_eq!(app.matches.len(), 6);
    let output = frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    let close = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == icons::X => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("search close button");
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(close),
                Event::PointerButton {
                    pos: close,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            vec2(1100.0, 850.0),
        );
    }
    assert_cancelled(&app);
    search(&mut app, &ctx, "?", "Alpha");
    app.open(dir.pdf("second.pdf"), None, &ctx);
    assert!(app.search_query.is_empty());
    assert!(app.search_bar.is_none());
    assert!(app.matches.is_empty());
}
