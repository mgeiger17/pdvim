use super::*;

fn reader(dir: &TestDir, path: PathBuf, enabled: bool) -> (Pdvim, egui::Context) {
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(path),
        find: false,
        screenshot: None,
    };
    let mut config = Config::load(&launch.config).unwrap();
    config.live_reload.enabled = enabled;
    config.live_reload.poll_interval_ms = 100;
    config.live_reload.debounce_ms = 100;
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |a| {
        !a.loading && a.text.contains_key(&0) && !a.textures.is_empty()
    });
    (app, ctx)
}

fn text(app: &Pdvim, page: usize) -> String {
    app.text
        .get(&page)
        .map(|glyphs| glyphs.iter().map(|g| g.text.as_str()).collect())
        .unwrap_or_default()
}

fn settle(app: &mut Pdvim, ctx: &egui::Context, duration: Duration) {
    let until = Instant::now() + duration;
    while Instant::now() < until {
        frame(app, ctx, vec![], vec2(1100.0, 850.0));
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn copies_absolute_path_with_spaces_and_special_characters_without_selection() {
    let dir = TestDir::new();
    let path = dir.pdf("paper #1 & n\u{00f6}tes.pdf");
    let (mut app, ctx) = reader(&dir, path.clone(), true);
    special(&mut app, &ctx, Key::Space, egui::Modifiers::NONE);
    let output = frame(
        &mut app,
        &ctx,
        vec![Event::Text("p".into())],
        vec2(1100.0, 850.0),
    );
    let expected = path.canonicalize().unwrap().to_str().unwrap().to_owned();
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(s) if *s == expected))
    );
    assert!(app.selection.is_none());
    press(&mut app, &ctx, ":");
    press(&mut app, &ctx, "copy absolute file path");
    let output = frame(
        &mut app,
        &ctx,
        vec![key_event(Key::Enter, true, egui::Modifiers::NONE)],
        vec2(1100.0, 850.0),
    );
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(s) if *s == expected))
    );
    app.config
        .keys
        .insert("copy_file_path".into(), vec!["<C-p>".into()]);
    app.bindings = Bindings::for_platform(&app.config.keys, cfg!(target_os = "macos")).unwrap();
    let output = frame(
        &mut app,
        &ctx,
        vec![key_event(Key::P, true, egui::Modifiers::CTRL)],
        vec2(1100.0, 850.0),
    );
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(s) if *s == expected))
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn live_edit_preserves_view_and_history_and_refreshes_search_and_outline() {
    let dir = TestDir::new();
    let path = dir.pdf("live.pdf");
    let (mut app, ctx) = reader(&dir, path, true);
    app.start_search("Alpha".into(), 1);
    wait(&mut app, &ctx, |a| !a.searching);
    assert_eq!(app.matches.len(), 6);
    app.set_zoom(1.5);
    app.rotation = 1;
    app.scroll = vec2(40.0, app.layout().offset(1, 0.2));
    let position = app.position();
    app.mark_character('a', Kind::SetMark, &ctx);
    let mark = app.store.marks().unwrap().remove(0).position;
    let original_id = app.doc_id;
    let other = dir.pdf("recent.pdf");
    app.store.visit(&other, "recent.pdf").unwrap();
    let recent = app
        .store
        .recent()
        .unwrap()
        .into_iter()
        .map(|entry| entry.path)
        .collect::<Vec<_>>();
    app.act(Action::TableOfContents, &ctx);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    press(&mut app, &ctx, "chapter");
    assert_eq!(app.picker.as_ref().unwrap().query, "chapter");
    dir.pdf_version("live.pdf", "Gamma", 3);
    wait(&mut app, &ctx, |a| {
        a.doc_id != original_id && !a.searching && text(a, 1).contains("Gamma")
    });
    assert_eq!(app.position(), position);
    assert!(app.matches.is_empty());
    assert_eq!(app.search_query, "Alpha");
    assert_eq!(app.picker.as_ref().unwrap().query, "chapter");
    assert_eq!(app.picker.as_ref().unwrap().rows.len(), 3);
    assert_eq!(app.store.marks().unwrap()[0].position, mark);
    assert_eq!(
        app.store
            .recent()
            .unwrap()
            .into_iter()
            .map(|entry| entry.path)
            .collect::<Vec<_>>(),
        recent
    );
    assert!(app.previous.is_none());
    assert!(app.textures.keys().all(|key| key.document == app.doc_id));
    let id = app.doc_id;
    settle(&mut app, &ctx, Duration::from_millis(450));
    assert_eq!(app.doc_id, id, "unchanged PDF was reloaded again");
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn broken_write_keeps_old_snapshot_and_atomic_replacement_recovers() {
    let dir = TestDir::new();
    let path = dir.pdf("live.pdf");
    let (mut app, ctx) = reader(&dir, path.clone(), true);
    let original_id = app.doc_id;
    std::fs::write(&path, b"%PDF-1.7\nnot finished yet").unwrap();
    wait(&mut app, &ctx, |a| {
        a.message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("keeping current version"))
    });
    assert_eq!(app.doc_id, original_id);
    assert_eq!(app.sizes.len(), 3);
    assert!(text(&app, 0).contains("Alpha"));
    // Request a new raster and fresh text after truncation, not just cached data.
    app.clear_page_data();
    wait(&mut app, &ctx, |a| {
        !a.textures.is_empty() && text(a, 0).contains("Alpha")
    });
    assert!(app.failed_renders.is_empty());
    let replacement = dir.pdf_version("replacement.pdf", "Gamma", 3);
    std::fs::rename(replacement, &path).unwrap();
    wait(&mut app, &ctx, |a| {
        a.doc_id != original_id && text(a, 0).contains("Gamma")
    });
    assert_eq!(app.sizes.len(), 3);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn deleting_recreating_and_shortening_a_pdf_clamps_the_reading_position() {
    let dir = TestDir::new();
    let path = dir.pdf("live.pdf");
    let (mut app, ctx) = reader(&dir, path.clone(), true);
    app.set_zoom(1.25);
    app.scroll.y = app.layout().offset(2, 0.4);
    let original_id = app.doc_id;
    std::fs::remove_file(&path).unwrap();
    wait(&mut app, &ctx, |a| {
        a.message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("keeping current version"))
    });
    assert_eq!(app.doc_id, original_id);
    dir.pdf_version("live.pdf", "Gamma", 1);
    wait(&mut app, &ctx, |a| {
        a.sizes.len() == 1 && text(a, 0).contains("Gamma")
    });
    assert_eq!(app.position().page, 0);
    assert!((app.position().fraction - 0.4).abs() < 0.001);
    assert_eq!(app.zoom, 1.25);
    assert_eq!(app.toc.len(), 1);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn live_reload_can_be_disabled_and_stops_watching_previous_files() {
    let dir = TestDir::new();
    let path = dir.pdf("first.pdf");
    let second = dir.pdf("second.pdf");
    let (mut app, ctx) = reader(&dir, path, false);
    let id = app.doc_id;
    dir.pdf_version("first.pdf", "Gamma", 3);
    settle(&mut app, &ctx, Duration::from_millis(400));
    assert_eq!(app.doc_id, id);
    assert!(text(&app, 0).contains("Alpha"));
    app.config.live_reload.enabled = true;
    app.open(second.clone(), None, &ctx);
    wait(&mut app, &ctx, |a| !a.loading && a.text.contains_key(&0));
    let id = app.doc_id;
    dir.pdf_version("first.pdf", "Delta", 3);
    settle(&mut app, &ctx, Duration::from_millis(400));
    assert_eq!(app.doc_id, id);
    assert_eq!(app.path.as_ref(), Some(&second.canonicalize().unwrap()));
    dir.pdf_version("second.pdf", "Omega", 3);
    wait(&mut app, &ctx, |a| {
        a.doc_id != id && text(a, 0).contains("Omega")
    });
    assert_eq!(app.store.recent().unwrap().len(), 2);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn invalid_pdf_retries_are_bounded_and_new_changes_restart_reloading() {
    let dir = TestDir::new();
    let path = dir.pdf("live.pdf");
    let (mut app, ctx) = reader(&dir, path.clone(), true);
    let original_id = app.doc_id;
    std::fs::write(&path, b"not a PDF").unwrap();
    wait(&mut app, &ctx, |a| {
        a.next_doc_id == original_id + 4 && a.reload.pending.is_none()
    });
    settle(&mut app, &ctx, Duration::from_millis(400));
    assert_eq!(app.next_doc_id, original_id + 4);
    assert_eq!(app.doc_id, original_id);
    assert!(text(&app, 0).contains("Alpha"));
    dir.pdf_version("live.pdf", "Omega", 3);
    wait(&mut app, &ctx, |a| {
        a.doc_id > original_id + 4 && text(a, 0).contains("Omega")
    });
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn switching_documents_discards_pending_reload_results() {
    let dir = TestDir::new();
    let path = dir.pdf("first.pdf");
    let second = dir.pdf_version("second.pdf", "Omega", 3);
    let (mut app, ctx) = reader(&dir, path.clone(), true);
    let old_id = app.doc_id;
    app.next_doc_id += 1;
    let pending = app.next_doc_id;
    app.reload.pending = Some(pending);
    app.worker
        .sender
        .send(Request::Reload {
            id: old_id,
            next_id: pending,
            path,
        })
        .unwrap();
    app.open(second, None, &ctx);
    wait(&mut app, &ctx, |a| {
        !a.loading && text(a, 0).contains("Omega")
    });
    let current = app.doc_id;
    assert!(current > pending);
    assert!(app.reload.pending.is_none());
    // Deliver delayed results explicitly so this assertion does not depend on
    // whether the worker won the race with the new Open request.
    let (sender, receiver) = std::sync::mpsc::channel();
    let actual = std::mem::replace(&mut app.worker.receiver, receiver);
    sender
        .send(Response::Reloaded {
            id: old_id,
            next_id: pending,
            metadata: crate::pdf::Metadata {
                sizes: vec![],
                toc: vec![],
            },
        })
        .unwrap();
    sender
        .send(Response::ReloadFailed {
            id: old_id,
            next_id: pending,
            message: "stale failure".into(),
        })
        .unwrap();
    app.receive(&ctx);
    app.worker.receiver = actual;
    assert_eq!(app.doc_id, current);
    assert_eq!(app.worker.document.load(Ordering::Relaxed), current);
    assert_eq!(app.sizes.len(), 3);
    assert!(text(&app, 0).contains("Omega"));
    assert!(
        !app.message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("stale failure"))
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn initially_incomplete_pdf_recovers_when_the_writer_finishes() {
    let dir = TestDir::new();
    let path = dir.0.join("building.pdf");
    std::fs::write(&path, b"%PDF-1.7\n").unwrap();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(path),
        find: false,
        screenshot: None,
    };
    let mut config = Config::load(&launch.config).unwrap();
    config.live_reload.poll_interval_ms = 100;
    config.live_reload.debounce_ms = 100;
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |a| !a.loading);
    assert!(app.sizes.is_empty());
    dir.pdf_version("building.pdf", "Gamma", 3);
    wait(&mut app, &ctx, |a| {
        a.sizes.len() == 3 && text(a, 0).contains("Gamma")
    });
    assert_eq!(app.store.recent().unwrap().len(), 1);
    assert!((app.layout().pages[0].height() - app.viewport.height()).abs() < 1.0);
    assert_eq!(app.scroll.y, 0.0);
}
