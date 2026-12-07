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

#[test]
fn fitting_pages_stay_centered_and_horizontal_motion_requires_active_page_overflow() {
    let (_dir, ctx, mut app) = app();
    app.sizes = vec![
        PageSize {
            width: 600.0,
            height: 1200.0,
        },
        PageSize {
            width: 1800.0,
            height: 1200.0,
        },
    ];
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    for key in ["l", "h", "l"] {
        press(&mut app, &ctx, key);
        assert_eq!(app.scroll.x, 0.0);
        assert_eq!(app.layout().pages[0].center().x, app.viewport.width() / 2.0);
    }
    app.scroll.y = app.layout().pages[1].top();
    press(&mut app, &ctx, "l");
    assert_eq!(app.scroll.x, app.config.navigation.step);
    app.scroll.y = 0.0;
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    assert_eq!(app.scroll.x, 0.0);
    app.set_zoom(3.0);
    press(&mut app, &ctx, "l");
    assert_eq!(app.scroll.x, app.config.navigation.step);
    app.set_zoom(0.5);
    press(&mut app, &ctx, "l");
    assert_eq!(app.scroll.x, 0.0);
    app.set_zoom(1.0);
    app.rotation = 1;
    press(&mut app, &ctx, "l");
    assert_eq!(app.scroll.x, app.config.navigation.step);
    app.rotation = 0;
    press(&mut app, &ctx, "l");
    assert_eq!(app.scroll.x, 0.0);
}

#[test]
fn leader_tools_do_not_intercept_spaces_inside_picker_queries() {
    let (_dir, ctx, mut app) = app();
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "u");
    assert!(app.config.appearance.show_toolbar);
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "r");
    assert!(
        app.picker
            .as_ref()
            .is_some_and(|picker| picker.kind == Kind::Recent)
    );
    press(&mut app, &ctx, "paper");
    press(&mut app, &ctx, " ");
    press(&mut app, &ctx, "u");
    assert_eq!(app.picker.as_ref().unwrap().query, "paper u");
    assert!(app.config.appearance.show_toolbar);
}

#[test]
fn quit_shortcut_closes_only_outside_text_inputs() {
    let (_dir, ctx, mut app) = app();
    app.act(Action::CommandPalette, &ctx);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    let output = frame(
        &mut app,
        &ctx,
        vec![Event::Text("q".into())],
        vec2(1100.0, 850.0),
    );
    let closes = |output: &egui::FullOutput| {
        output
            .viewport_output
            .values()
            .any(|viewport| viewport.commands.contains(&egui::ViewportCommand::Close))
    };
    assert!(!closes(&output));
    assert_eq!(app.picker.as_ref().unwrap().query, "q");
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    let output = frame(
        &mut app,
        &ctx,
        vec![Event::Text("q".into())],
        vec2(1100.0, 850.0),
    );
    assert!(closes(&output));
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

#[test]
fn goto_page_validates_input_cancels_and_blocks_document_shortcuts() {
    let (_dir, ctx, mut app) = app();
    app.scroll.y = app.layout().offset(2, 0.3);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    let original = app.scroll;
    special(&mut app, &ctx, Key::G, egui::Modifiers::CTRL);
    assert!(app.page_prompt.is_some());
    for query in ["", "0", "9", "-1", "1.5", "abc", "18446744073709551616"] {
        app.page_prompt.as_mut().unwrap().query = query.into();
        special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
        assert!(app.page_prompt.is_some(), "invalid input accepted: {query}");
        assert_eq!(app.scroll, original);
        assert!(
            app.message
                .as_ref()
                .unwrap()
                .0
                .contains("Enter a page number")
        );
    }
    special(&mut app, &ctx, Key::D, egui::Modifiers::CTRL);
    assert_eq!(app.scroll, original);
    special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    assert!(app.page_prompt.is_none());
    assert_eq!(app.scroll, original);

    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "go to page");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.picker.is_none());
    assert!(app.page_prompt.is_some());
    press(&mut app, &ctx, "4");
    special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
    assert!(app.page_prompt.is_none());
    assert_eq!(app.scroll.y, app.layout().pages[3].top());

    app.sizes.clear();
    app.act(Action::GoToPage, &ctx);
    assert!(app.page_prompt.is_none());
    assert_eq!(app.message.as_ref().unwrap().0, "No PDF open");
}

#[test]
fn held_scrolling_is_not_applied_twice_when_layout_requests_another_pass() {
    let (_dir, ctx, mut app) = app();
    keyboard_frame(
        &mut app,
        &ctx,
        vec![
            key_event(Key::J, true, egui::Modifiers::NONE),
            Event::Text("j".into()),
        ],
        true,
    );
    let before = app.scroll.y;
    let _ = ctx.run(
        egui::RawInput {
            time: Some(0.3),
            ..Default::default()
        },
        |ctx| {
            app.keyboard(ctx);
            if ctx.current_pass_index() == 0 {
                ctx.request_discard("exercise repeated layout");
            }
        },
    );
    let distance = app.scroll.y - before;
    assert!(
        distance
            <= app.config.navigation.scroll_speed
                * app.config.navigation.hold_scroll_multiplier
                * 0.05
                + 0.01,
        "scroll applied twice: {distance}"
    );
}

#[test]
fn held_scroll_multiplier_scales_both_directions_but_not_discrete_steps() {
    for (key, text, direction) in [(Key::J, "j", 1.0), (Key::K, "k", -1.0)] {
        for multiplier in [1.0, 2.0, 3.5] {
            let (_dir, ctx, mut app) = app();
            app.config.navigation.hold_scroll_multiplier = multiplier;
            app.scroll.y = 1000.0;
            keyboard_frame(
                &mut app,
                &ctx,
                vec![
                    key_event(key, true, egui::Modifiers::NONE),
                    Event::Text(text.into()),
                ],
                true,
            );
            assert_eq!(
                app.scroll.y,
                1000.0 + direction * app.config.navigation.step
            );
            let before = app.scroll.y;
            for _ in 0..6 {
                keyboard_frame(&mut app, &ctx, vec![], true);
            }
            assert_eq!(app.scroll.y, before, "hold delay changed");
            let mut expected = before;
            for _ in 0..30 {
                keyboard_frame(&mut app, &ctx, vec![], true);
                if ctx.input(|input| input.time) - app.held.as_ref().unwrap().started
                    >= app.config.navigation.hold_delay_ms as f64 / 1000.0
                {
                    expected += direction
                        * app.config.navigation.scroll_speed
                        * multiplier
                        * ctx.input(|input| input.stable_dt).min(0.05);
                }
            }
            assert!((app.scroll.y - expected).abs() < 0.01);
            let before_release = app.scroll.y;
            keyboard_frame(
                &mut app,
                &ctx,
                vec![key_event(key, false, egui::Modifiers::NONE)],
                true,
            );
            keyboard_frame(&mut app, &ctx, vec![], true);
            assert_eq!(app.scroll.y, before_release);
            assert!(app.held.is_none());
        }
    }
}

#[test]
fn autosave_waits_for_motion_to_stop_but_explicit_save_is_immediate() {
    let (dir, ctx, mut app) = app();
    let path = dir.0.join("position.pdf");
    app.path = Some(path.clone());
    app.store.visit(&path, "Position").unwrap();
    let old = Instant::now() - Duration::from_secs(3);
    app.last_save = old;
    app.last_motion = old;
    app.scroll.y = 450.0;
    app.autosave(&ctx);
    assert_eq!(app.last_save, old);
    assert_eq!(
        app.store.position(&path).unwrap(),
        Some(Position::default())
    );

    app.last_motion = old;
    app.held = Some(Held {
        key: Key::J,
        action: Action::ScrollDown,
        started: 0.0,
    });
    app.autosave(&ctx);
    assert_eq!(app.last_save, old);
    app.held = None;
    app.last_motion = Instant::now() - Duration::from_millis(300);
    app.autosave(&ctx);
    assert!(app.last_save > old);
    assert_eq!(app.store.position(&path).unwrap(), Some(app.position()));

    app.scroll.y = 600.0;
    app.last_motion = Instant::now();
    app.save();
    assert_eq!(app.store.position(&path).unwrap(), Some(app.position()));
}
