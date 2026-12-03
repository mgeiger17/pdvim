use super::*;

fn copied(output: &egui::FullOutput) -> Vec<&str> {
    output
        .platform_output
        .commands
        .iter()
        .filter_map(|command| {
            if let egui::OutputCommand::CopyText(text) = command {
                Some(text.as_str())
            } else {
                None
            }
        })
        .collect()
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn native_copy_copies_pdf_selection_but_leaves_input_clipboards_to_text_fields() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("clipboard.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| app.text.contains_key(&0));
    app.selection = Some((
        TextPoint { page: 0, index: 0 },
        TextPoint { page: 0, index: 4 },
    ));
    let modifier = egui::Modifiers {
        mac_cmd: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        command: true,
        ..Default::default()
    };
    for event in [
        Event::Copy,
        Event::Text("y".into()),
        key_event(Key::C, true, modifier),
    ] {
        let output = frame(&mut app, &ctx, vec![event], vec2(1100.0, 850.0));
        assert_eq!(copied(&output), ["Alpha"]);
    }
    for (action, query) in [
        (Action::SearchForward, "search text"),
        (Action::CommandPalette, "command text"),
        (Action::GoToPage, "2"),
    ] {
        app.act(action, &ctx);
        frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        press(&mut app, &ctx, query);
        special(&mut app, &ctx, Key::A, modifier);
        let output = frame(&mut app, &ctx, vec![Event::Copy], vec2(1100.0, 850.0));
        assert_eq!(copied(&output), [query]);
        special(&mut app, &ctx, Key::Escape, egui::Modifiers::NONE);
    }
    app.config
        .keys
        .insert("copy_selection".into(), vec!["y".into()]);
    app.bindings = Bindings::for_platform(&app.config.keys, cfg!(target_os = "macos")).unwrap();
    let output = frame(&mut app, &ctx, vec![Event::Copy], vec2(1100.0, 850.0));
    assert!(copied(&output).is_empty());
    app.selection = None;
    let output = frame(
        &mut app,
        &ctx,
        vec![Event::Text("y".into())],
        vec2(1100.0, 850.0),
    );
    assert!(copied(&output).is_empty());
    assert_eq!(app.message.as_ref().unwrap().0, "No text selected");
}
