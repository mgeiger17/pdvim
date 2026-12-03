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
    app.sizes = (0..8)
        .map(|index| PageSize {
            width: 600.0,
            height: 800.0 + index as f32 * 100.0,
        })
        .collect();
    (dir, ctx, app)
}

fn keyboard_frame(app: &mut Pdvim, ctx: &egui::Context, events: Vec<Event>, focused: bool) {
    let _ = ctx.run(
        egui::RawInput {
            events,
            focused,
            time: Some(app.frame as f64 / 60.0),
            ..Default::default()
        },
        |ctx| {
            app.frame += 1;
            app.keyboard(ctx);
        },
    );
}

fn repeated_key(key: Key, modifiers: egui::Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: true,
        modifiers,
    }
}

#[test]
fn held_control_page_keys_repeat_exact_jumps_preserving_relative_position() {
    let (_dir, ctx, mut app) = app();
    app.scroll.y = app.layout().offset(1, 0.25);
    for (key, expected_pages) in [(Key::D, [2, 3, 4]), (Key::U, [3, 2, 1])] {
        for (index, page) in expected_pages.into_iter().enumerate() {
            let event = if index == 0 {
                key_event(key, true, egui::Modifiers::CTRL)
            } else {
                repeated_key(key, egui::Modifiers::CTRL)
            };
            keyboard_frame(&mut app, &ctx, vec![event], true);
            assert_eq!(app.position().page, page);
            assert!((app.position().fraction - 0.25).abs() < 0.001);
        }
        keyboard_frame(
            &mut app,
            &ctx,
            vec![key_event(key, false, egui::Modifiers::CTRL)],
            true,
        );
        let stopped = app.scroll;
        for _ in 0..10 {
            keyboard_frame(&mut app, &ctx, vec![], true);
        }
        assert_eq!(app.scroll, stopped);
    }
    for (key, page) in [(Key::D, 7), (Key::U, 0)] {
        for _ in 0..12 {
            keyboard_frame(
                &mut app,
                &ctx,
                vec![repeated_key(key, egui::Modifiers::CTRL)],
                true,
            );
        }
        assert_eq!(app.position().page, page);
    }
}

#[test]
fn page_repeats_respect_modifiers_focus_modals_and_remapped_bindings() {
    let (_dir, ctx, mut app) = app();
    app.scroll.y = app.layout().offset(2, 0.3);
    let original = app.scroll;
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::D, egui::Modifiers::NONE)],
        true,
    );
    assert_eq!(app.scroll, original);
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::D, egui::Modifiers::CTRL)],
        false,
    );
    assert_eq!(app.scroll, original);
    app.act(Action::CommandPalette, &ctx);
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::D, egui::Modifiers::CTRL)],
        true,
    );
    assert_eq!(app.scroll, original);
    app.picker = None;
    app.act(Action::SearchForward, &ctx);
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::U, egui::Modifiers::CTRL)],
        true,
    );
    assert_eq!(app.scroll, original);
    app.search_bar = None;

    app.config
        .keys
        .insert("next_page".into(), vec!["<C-e>".into()]);
    app.bindings = Bindings::for_platform(&app.config.keys, cfg!(target_os = "macos")).unwrap();
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::D, egui::Modifiers::CTRL)],
        true,
    );
    assert_eq!(app.scroll, original);
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::E, egui::Modifiers::CTRL)],
        true,
    );
    assert_eq!(app.position().page, 3);
    assert!((app.position().fraction - 0.3).abs() < 0.001);
    keyboard_frame(
        &mut app,
        &ctx,
        vec![repeated_key(Key::E, egui::Modifiers::CTRL)],
        true,
    );
    assert_eq!(app.position().page, 4);
    assert!((app.position().fraction - 0.3).abs() < 0.001);

    keyboard_frame(
        &mut app,
        &ctx,
        vec![
            key_event(Key::R, true, egui::Modifiers::NONE),
            Event::Text("r".into()),
        ],
        true,
    );
    assert_eq!(app.rotation, 1);
    keyboard_frame(
        &mut app,
        &ctx,
        vec![
            repeated_key(Key::R, egui::Modifiers::NONE),
            Event::Text("r".into()),
        ],
        true,
    );
    assert_eq!(
        app.rotation, 1,
        "unrelated actions must not start repeating"
    );
    keyboard_frame(
        &mut app,
        &ctx,
        vec![
            key_event(Key::J, true, egui::Modifiers::NONE),
            Event::Text("j".into()),
        ],
        true,
    );
    let before = app.scroll;
    keyboard_frame(
        &mut app,
        &ctx,
        vec![
            repeated_key(Key::J, egui::Modifiers::NONE),
            Event::Text("j".into()),
        ],
        true,
    );
    assert_eq!(
        app.scroll, before,
        "scrolling must keep its time-based hold behavior"
    );
}
