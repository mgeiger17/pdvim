use super::*;

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn native_file_requests_open_at_startup_and_restore_views_when_already_running() {
    let dir = TestDir::new();
    let first = dir.pdf("First #100%.pdf").canonicalize().unwrap();
    let second = dir.pdf("Second file.pdf").canonicalize().unwrap();
    let ctx = egui::Context::default();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: None,
        find: false,
        screenshot: None,
    };
    let mut config = Config::load(&launch.config).unwrap();
    config.files.search_root = dir.0.display().to_string();
    config.files.include_paths.clear();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    let (sender, receiver) = std::sync::mpsc::channel();
    sender.send(vec![first.clone()]).unwrap();
    app.set_file_requests(receiver, &ctx);
    assert!(app.picker.is_none());
    wait(&mut app, &ctx, |a| !a.loading);
    assert_eq!(app.path.as_ref(), Some(&first));
    press(&mut app, &ctx, "+");
    app.scroll.y = 100.0;
    let saved = app.position();

    sender.send(vec![second.clone()]).unwrap();
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    wait(&mut app, &ctx, |a| !a.loading);
    assert_eq!(app.path.as_ref(), Some(&second));
    assert_eq!(app.previous.as_ref(), Some(&first));
    sender.send(vec![first.clone()]).unwrap();
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    wait(&mut app, &ctx, |a| !a.loading && a.restore.is_none());
    assert_eq!(app.path.as_ref(), Some(&first));
    assert_eq!(app.position().page, saved.page);
    assert!((app.position().fraction - saved.fraction).abs() < 0.001);
    assert_eq!(app.zoom, saved.zoom);

    let doc_id = app.doc_id;
    sender.send(vec![first.clone()]).unwrap();
    sender.send(vec![]).unwrap();
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    assert_eq!(
        app.doc_id, doc_id,
        "reopening the same PDF must not reload it"
    );
    sender.send(vec![dir.0.join("missing.pdf")]).unwrap();
    drop(sender);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    assert_eq!(app.path.as_ref(), Some(&first));
    assert!(app.message.as_ref().unwrap().0.contains("missing.pdf"));
}
