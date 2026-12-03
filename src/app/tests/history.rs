use super::*;

fn app() -> (TestDir, egui::Context, Pdvim) {
    let dir = TestDir::new();
    let mut config: Config = toml::from_str(config::DEFAULT_CONFIG).unwrap();
    config.files.search_root = dir.0.display().to_string();
    config.files.include_paths.clear();
    let ctx = egui::Context::default();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: None,
        find: false,
        screenshot: None,
    };
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    app.picker = None;
    // Input handling does not require a live PDF worker.
    app.sizes = vec![PageSize {
        width: 600.0,
        height: 800.0,
    }];
    (dir, ctx, app)
}

#[test]
fn search_arrows_recall_edit_and_restore_without_searching_until_enter() {
    let (_dir, ctx, mut app) = app();
    for entry in ["older", "Grüße"] {
        app.store
            .remember_input(HistoryKind::Search, entry)
            .unwrap();
    }
    press(&mut app, &ctx, "/");
    press(&mut app, &ctx, "draft");
    for (key, expected) in [
        (Key::ArrowUp, "Grüße"),
        (Key::ArrowUp, "older"),
        (Key::ArrowUp, "older"),
        (Key::ArrowDown, "Grüße"),
        (Key::ArrowDown, "draft"),
    ] {
        special(&mut app, &ctx, key, egui::Modifiers::NONE);
        assert_eq!(app.search_bar.as_ref().unwrap().query, expected);
        assert_eq!(app.search_serial, 0);
    }
    special(&mut app, &ctx, Key::ArrowUp, egui::Modifiers::NONE);
    press(&mut app, &ctx, " edited");
    assert_eq!(app.search_bar.as_ref().unwrap().query, "Grüße edited");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.search_bar.is_none());
    assert_eq!(app.search_query, "Grüße edited");
    assert_eq!(app.search_serial, 1);
    press(&mut app, &ctx, "?");
    special(&mut app, &ctx, Key::ArrowUp, egui::Modifiers::NONE);
    assert_eq!(app.search_bar.as_ref().unwrap().query, "Grüße edited");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.search_direction, -1);
    assert_eq!(
        app.store.input_history(HistoryKind::Search).unwrap().len(),
        3
    );
    press(&mut app, &ctx, "/");
    press(&mut app, &ctx, "cancelled");
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_eq!(
        app.store.input_history(HistoryKind::Search).unwrap().len(),
        3
    );
}

#[test]
fn command_history_records_executed_names_and_keeps_result_navigation_available() {
    let (_dir, ctx, mut app) = app();
    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "rotate clockwise");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.rotation, 1);
    let title = Action::RotateClockwise.title();
    assert_eq!(
        app.store.input_history(HistoryKind::Commands).unwrap(),
        [title]
    );
    press(&mut app, &ctx, ":");
    special(&mut app, &ctx, Key::ArrowUp, egui::Modifiers::NONE);
    assert_eq!(app.picker.as_ref().unwrap().query, title);
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.rotation, 2);
    assert_eq!(
        app.store.input_history(HistoryKind::Commands).unwrap(),
        [title]
    );

    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "rotate");
    special(&mut app, &ctx, Key::ArrowUp, egui::Modifiers::NONE);
    special(&mut app, &ctx, Key::ArrowDown, egui::Modifiers::NONE);
    assert_eq!(app.picker.as_ref().unwrap().query, "rotate");
    special(&mut app, &ctx, Key::N, egui::Modifiers::CTRL);
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(
        app.rotation, 1,
        "Ctrl+n should select the counterclockwise result"
    );
    assert_eq!(
        app.store.input_history(HistoryKind::Commands).unwrap()[0],
        Action::RotateCounterclockwise.title()
    );

    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "cancelled");
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_eq!(
        app.store
            .input_history(HistoryKind::Commands)
            .unwrap()
            .len(),
        2
    );
    assert!(
        app.store
            .input_history(HistoryKind::Search)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn file_query_history_is_shared_between_finders_and_honors_custom_keys() {
    let (dir, ctx, mut app) = app();
    let folder = dir.0.join("papers");
    std::fs::create_dir(&folder).unwrap();
    app.picker = Some(Picker::explorer(&dir.0).unwrap());
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    press(&mut app, &ctx, "ppr");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(
        app.picker.as_ref().unwrap().directory.as_ref(),
        Some(&folder)
    );
    assert_eq!(
        app.store.input_history(HistoryKind::Files).unwrap(),
        ["ppr"]
    );
    app.config
        .history_keys
        .insert("previous".into(), vec!["<C-u>".into()]);
    app.act(Action::RecentFiles, &ctx);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    special(&mut app, &ctx, Key::ArrowUp, egui::Modifiers::NONE);
    assert!(app.picker.as_ref().unwrap().query.is_empty());
    special(&mut app, &ctx, Key::U, egui::Modifiers::CTRL);
    assert_eq!(app.picker.as_ref().unwrap().query, "ppr");
    special(&mut app, &ctx, Key::ArrowDown, egui::Modifiers::NONE);
    assert!(app.picker.as_ref().unwrap().query.is_empty());
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert_eq!(
        app.store.input_history(HistoryKind::Files).unwrap(),
        ["ppr"]
    );
}

#[test]
fn automatic_search_refresh_does_not_reorder_confirmed_history() {
    let (_dir, _ctx, mut app) = app();
    for query in ["current document", "another window"] {
        app.store
            .remember_input(HistoryKind::Search, query)
            .unwrap();
    }
    let before = app.store.input_history(HistoryKind::Search).unwrap();
    app.start_search("current document".into(), 1);
    assert_eq!(
        app.store.input_history(HistoryKind::Search).unwrap(),
        before
    );
}
