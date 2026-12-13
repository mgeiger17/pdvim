use super::*;
use crate::test_support::TestDir;
mod clipboard;
mod double_page;
mod file_requests;
mod highlights;
mod history;
mod initial_fit;
mod links;
mod live;
mod navigation;
mod rendering;
mod search;
mod themes;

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
        app.page_prompt_ui(ctx);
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
fn document_keyboard_picker_search_marks_and_history_workflow() {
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
    assert!((app.layout().pages[0].height() - app.viewport.height()).abs() < 0.01);
    press(&mut app, &ctx, "j");
    assert_eq!(app.scroll.y, 80.0);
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
    press(&mut app, &ctx, "z");
    assert_eq!(app.zoom, zoom / app.config.navigation.zoom_factor);
    press(&mut app, &ctx, "w");
    frame(&mut app, &ctx, vec![], vec2(420.0, 600.0));
    assert!((app.layout().pages[0].width() - 420.0).abs() < 1.0);
    press(&mut app, &ctx, "z");
    press(&mut app, &ctx, "h");
    assert!((app.layout().pages[0].height() - app.viewport.height()).abs() < 1.0);
    app.scroll.y = app.layout().pages[1].top() - 20.0;
    press(&mut app, &ctx, "z");
    press(&mut app, &ctx, "z");
    assert!((app.scroll.y - app.layout().pages[1].top()).abs() < 1.0);
    press(&mut app, &ctx, "r");
    assert_eq!(app.rotation, 1);
    press(&mut app, &ctx, "R");
    assert_eq!(app.rotation, 0);
    special(&mut app, &ctx, Key::Space, egui::Modifiers::NONE);
    press(&mut app, &ctx, "t");
    assert_eq!(app.picker.as_ref().unwrap().rows.len(), 3);
    special(&mut app, &ctx, Key::ArrowDown, egui::Modifiers::NONE);
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert_eq!(app.position().page, 1);
    assert!((app.position().fraction - 0.3).abs() < 0.001);
    press(&mut app, &ctx, "m");
    press(&mut app, &ctx, "a");
    assert_eq!(app.store.marks().unwrap().len(), 1);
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
    press(&mut app, &ctx, "m");
    assert!(
        app.picker
            .as_ref()
            .is_some_and(|picker| picker.kind == Kind::DeleteMark)
    );
    assert!(
        app.picker.as_ref().unwrap().rows[0]
            .label
            .starts_with("a  ")
    );
    press(&mut app, &ctx, "x");
    assert_eq!(app.store.marks().unwrap().len(), 1);
    assert!(app.picker.is_some());
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_eq!(app.store.marks().unwrap().len(), 1);
    press(&mut app, &ctx, "d");
    press(&mut app, &ctx, "m");
    press(&mut app, &ctx, "a");
    assert!(app.store.marks().unwrap().is_empty());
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

#[test]
fn startup_finder_toolbar_preferences_and_custom_navigation() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: None,
        find: false,
        screenshot: None,
    };
    std::fs::write(&launch.config, format!(
        "[appearance]\nshow_toolbar = true\n[navigation]\nstep = 120.0\n[files]\nsearch_root = {:?}\ninclude_paths = []\n[keys]\ntoggle_toolbar = [\"<Cmd-s>\"]\n", dir.0
    )).unwrap();
    let config = Config::load(&launch.config).unwrap();
    let store = Store::open(&dir.0).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, store, launch);
    assert!(app.picker.as_ref().is_some_and(|p| p.kind == Kind::Files));
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    let visible_top = app.viewport.top();
    let modifiers = if cfg!(target_os = "macos") {
        egui::Modifiers {
            mac_cmd: true,
            command: true,
            ..Default::default()
        }
    } else {
        egui::Modifiers::CTRL
    };
    special(&mut app, &ctx, Key::S, modifiers);
    assert!(!app.config.appearance.show_toolbar);
    assert!(app.viewport.top() < visible_top);
    assert!(app.picker.as_ref().unwrap().query.is_empty());
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "b");
    assert_eq!(app.message.as_ref().unwrap().0, "No PDF open");
    assert!(app.browser_result.is_none());
    press(&mut app, &ctx, " ");
    let output = frame(
        &mut app,
        &ctx,
        vec![Event::Text("p".into())],
        vec2(1100.0, 850.0),
    );
    assert_eq!(app.message.as_ref().unwrap().0, "No PDF open");
    assert!(
        !output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(_)))
    );
    special(&mut app, &ctx, Key::S, modifiers);
    assert!(app.config.appearance.show_toolbar);
    app.sizes = vec![PageSize {
        width: 1600.0,
        height: 1600.0,
    }];
    for (key, position) in [
        ("j", vec2(0.0, 120.0)),
        ("l", vec2(120.0, 120.0)),
        ("k", vec2(120.0, 0.0)),
        ("h", Vec2::ZERO),
    ] {
        press(&mut app, &ctx, key);
        assert_eq!(app.scroll, position);
    }
    // Space's Key and Text events must not feed the sequence twice.
    frame(
        &mut app,
        &ctx,
        vec![
            key_event(Key::Space, true, egui::Modifiers::NONE),
            Event::Text(" ".into()),
        ],
        vec2(1100.0, 850.0),
    );
    assert_eq!(app.sequence.pending, ["<Space>"]);
    press(&mut app, &ctx, "t");
    assert!(app.picker.as_ref().is_some_and(|p| p.kind == Kind::Toc));
}

#[test]
fn edit_config_is_searchable_and_uses_the_active_config_path() {
    let dir = TestDir::new();
    let config: Config = toml::from_str(config::DEFAULT_CONFIG).unwrap();
    let ctx = egui::Context::default();
    // The missing custom path exercises dispatch without launching a real editor.
    let launch = Launch {
        config: dir.0.join("custom-missing.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: None,
        find: false,
        screenshot: None,
    };
    let mut config = config;
    config.files.search_root = dir.0.display().to_string();
    config.files.include_paths.clear();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    app.act(Action::CommandPalette, &ctx);
    let rows = &app.picker.as_ref().unwrap().rows;
    let index = crate::picker::ranked(rows, "edit config")[0];
    assert!(matches!(
        rows[index].target,
        Target::Command(Action::EditConfig)
    ));
    app.picker.as_mut().unwrap().query = "edit config".into();
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert!(app.editor_result.is_none());
    assert!(
        app.message
            .as_ref()
            .unwrap()
            .0
            .contains("Cannot locate configuration file")
    );
    app.message = None;
    let modifiers = if cfg!(target_os = "macos") {
        egui::Modifiers::MAC_CMD
    } else {
        egui::Modifiers::CTRL
    };
    special(&mut app, &ctx, Key::Comma, modifiers);
    assert!(
        app.message
            .as_ref()
            .unwrap()
            .0
            .contains("Cannot locate configuration file")
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn toc_opened_while_loading_refreshes_and_fuzzy_selection_jumps() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("outline.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let store = Store::open(&dir.0).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, store, launch);
    app.act(Action::TableOfContents, &ctx);
    assert!(app.picker.as_ref().unwrap().scanning);
    wait(&mut app, &ctx, |a| !a.loading);
    assert_eq!(app.picker.as_ref().unwrap().rows.len(), 3);
    assert!(!app.picker.as_ref().unwrap().scanning);
    press(&mut app, &ctx, "nested");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert_eq!(app.position().page, 1);
    assert!((app.position().fraction - 0.3).abs() < 0.001);
}
