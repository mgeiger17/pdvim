use super::*;
use crate::test_support::TestDir;

fn frame(app: &mut Pdvim, ctx: &egui::Context, events: Vec<Event>, size: Vec2) -> egui::FullOutput {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        time: Some(app.frame as f64 / 60.0),
        ..Default::default()
    };
    ctx.run(raw, |ctx| {
        app.frame += 1;
        app.receive(ctx);
        app.keyboard(ctx);
        app.toolbar(ctx);
        app.status(ctx);
        app.search_ui(ctx);
        app.document_ui(ctx);
        app.picker_ui(ctx);
    })
}
fn wait(app: &mut Pdvim, ctx: &egui::Context, predicate: impl Fn(&Pdvim) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !predicate(app) {
        frame(app, ctx, vec![], vec2(1100.0, 850.0));
        assert!(
            Instant::now() < until,
            "timed out: {:?}",
            app.message.as_ref().map(|(s, _)| s)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn press(app: &mut Pdvim, ctx: &egui::Context, text: &str) {
    frame(
        app,
        ctx,
        vec![Event::Text(text.into())],
        vec2(1100.0, 850.0),
    );
    frame(app, ctx, vec![], vec2(1100.0, 850.0));
}
fn key_event(key: Key, pressed: bool, modifiers: egui::Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    }
}
fn special(app: &mut Pdvim, ctx: &egui::Context, key: Key, modifiers: egui::Modifiers) {
    frame(
        app,
        ctx,
        vec![key_event(key, true, modifiers)],
        vec2(1100.0, 850.0),
    );
    frame(
        app,
        ctx,
        vec![key_event(key, false, modifiers)],
        vec2(1100.0, 850.0),
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn document_keyboard_picker_search_bookmarks_and_history_workflow() {
    let dir = TestDir::new();
    let file = dir.pdf("one.pdf");
    let second = dir.pdf("two.pdf");
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(file.clone()),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let store = Store::open(&dir.0).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, store, launch);
    wait(&mut app, &ctx, |a| {
        a.sizes.len() == 3 && a.text.contains_key(&0)
    });
    assert!((app.zoom - 1100.0 / 600.0).abs() < 0.01);
    press(&mut app, &ctx, "j");
    assert_eq!(app.scroll.y, 48.0);
    press(&mut app, &ctx, "k");
    assert_eq!(app.scroll.y, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![
            key_event(Key::J, true, egui::Modifiers::NONE),
            Event::Text("j".into()),
        ],
        vec2(1100.0, 850.0),
    );
    for _ in 0..24 {
        frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    }
    assert!(app.scroll.y > 100.0, "held navigation did not scroll");
    frame(
        &mut app,
        &ctx,
        vec![key_event(Key::J, false, egui::Modifiers::NONE)],
        vec2(1100.0, 850.0),
    );
    let stopped = app.scroll.y;
    for _ in 0..12 {
        frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    }
    assert_eq!(
        app.scroll.y, stopped,
        "scrolling continued after key release"
    );
    app.scroll.y = 0.0;
    let page = app.layout().pages[0].translate(app.viewport.min.to_vec2());
    let start = geometry::screen_rect(app.text[&0][0].rect, page, 0).center();
    let end = geometry::screen_rect(app.text[&0][4].rect, page, 0).center();
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(start),
            Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        vec2(1100.0, 850.0),
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(end)],
        vec2(1100.0, 850.0),
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        vec2(1100.0, 850.0),
    );
    assert_eq!(
        app.selection,
        Some((
            TextPoint { page: 0, index: 0 },
            TextPoint { page: 0, index: 4 }
        ))
    );
    let copied = frame(
        &mut app,
        &ctx,
        vec![Event::Text("y".into())],
        vec2(1100.0, 850.0),
    );
    assert!(
        copied
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c,egui::OutputCommand::CopyText(s) if s=="Alpha"))
    );
    app.scroll.y = app.layout().pages[0].height() * 0.25;
    special(&mut app, &ctx, Key::D, egui::Modifiers::CTRL);
    assert_eq!(app.position().page, 1);
    assert!((app.position().fraction - 0.25).abs() < 0.001);
    special(&mut app, &ctx, Key::U, egui::Modifiers::CTRL);
    assert_eq!(app.position().page, 0);
    press(&mut app, &ctx, "g");
    press(&mut app, &ctx, "g");
    assert_eq!(app.scroll.y, 0.0);
    press(&mut app, &ctx, "G");
    assert!((app.scroll.y - (app.layout().height - app.viewport.height())).abs() < 1.0);
    press(&mut app, &ctx, "g");
    press(&mut app, &ctx, "g");
    press(&mut app, &ctx, "+");
    let zoom = app.zoom;
    press(&mut app, &ctx, "-");
    assert!(app.zoom < zoom);
    press(&mut app, &ctx, "_");
    frame(&mut app, &ctx, vec![], vec2(420.0, 600.0));
    assert!((app.layout().pages[0].width() - 420.0).abs() < 1.0);
    press(&mut app, &ctx, "|");
    assert!((app.layout().pages[0].height() - app.viewport.height()).abs() < 1.0);
    press(&mut app, &ctx, "r");
    assert_eq!(app.rotation, 1);
    press(&mut app, &ctx, "R");
    assert_eq!(app.rotation, 0);
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "t");
    assert_eq!(app.picker.as_ref().unwrap().rows.len(), 3);
    special(&mut app, &ctx, Key::ArrowDown, egui::Modifiers::NONE);
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert_eq!(app.position().page, 1);
    assert!((app.position().fraction - 0.3).abs() < 0.001);
    press(&mut app, &ctx, "m");
    press(&mut app, &ctx, "a");
    assert_eq!(app.store.bookmarks().unwrap().len(), 1);
    app.open(second.clone(), None, &ctx);
    wait(&mut app, &ctx, |a| !a.loading);
    press(&mut app, &ctx, "`");
    press(&mut app, &ctx, "a");
    wait(&mut app, &ctx, |a| !a.loading);
    assert_eq!(
        app.path.as_ref(),
        Some(&std::fs::canonicalize(&file).unwrap())
    );
    assert_eq!(app.position().page, 1);
    press(&mut app, &ctx, " ");
    special(&mut app, &ctx, Key::Tab, egui::Modifiers::NONE);
    wait(&mut app, &ctx, |a| !a.loading);
    assert_eq!(
        app.path.as_ref(),
        Some(&std::fs::canonicalize(second).unwrap())
    );
    press(&mut app, &ctx, "d");
    press(&mut app, &ctx, "b");
    assert!(app.picker.is_some());
    press(&mut app, &ctx, "a");
    assert!(app.store.bookmarks().unwrap().is_empty());
    press(&mut app, &ctx, "g");
    press(&mut app, &ctx, "g");
    press(&mut app, &ctx, "/");
    press(&mut app, &ctx, "alpha");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    wait(&mut app, &ctx, |a| !a.searching);
    assert_eq!(app.matches.len(), 6);
    let first = app.current_match.unwrap();
    press(&mut app, &ctx, "n");
    assert_eq!(app.current_match, Some((first + 1) % 6));
    press(&mut app, &ctx, "N");
    assert_eq!(app.current_match, Some(first));
    press(&mut app, &ctx, "?");
    press(&mut app, &ctx, "alpha");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    wait(&mut app, &ctx, |a| !a.searching);
    let first = app.current_match.unwrap();
    press(&mut app, &ctx, "n");
    assert_eq!(app.current_match, Some((first + 5) % 6));
    press(&mut app, &ctx, ":");
    assert!(app.picker.is_some());
    press(&mut app, &ctx, "rotate clockwise");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.rotation, 1);
    app.scroll.y = 0.0;
    wait(&mut app, &ctx, |a| a.text.contains_key(&0));
    app.selection = Some((
        TextPoint { page: 0, index: 0 },
        TextPoint { page: 0, index: 4 },
    ));
    let output = frame(
        &mut app,
        &ctx,
        vec![Event::Text("y".into())],
        vec2(1100.0, 850.0),
    );
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd,egui::OutputCommand::CopyText(s) if s=="Alpha"))
    );
    app.save();
    assert_eq!(
        app.store
            .position(app.path.as_ref().unwrap())
            .unwrap()
            .unwrap()
            .rotation,
        1
    );
}
