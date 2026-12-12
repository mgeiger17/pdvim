use super::*;
use crate::config::InitialFit;

fn reader(dir: &TestDir, path: PathBuf, config: Config) -> (egui::Context, Pdvim) {
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(path),
        find: false,
        screenshot: None,
    };
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| {
        !app.loading && !app.initial_fit && !app.sizes.is_empty()
    });
    (ctx, app)
}

fn config() -> Config {
    toml::from_str(config::DEFAULT_CONFIG).unwrap()
}

fn assert_position(actual: Position, expected: Position) {
    assert_eq!(actual.page, expected.page);
    assert_eq!(actual.rotation, expected.rotation);
    assert!((actual.zoom - expected.zoom).abs() < 0.0001);
    assert!((actual.fraction - expected.fraction).abs() < 0.0001);
    assert!((actual.horizontal - expected.horizontal).abs() < 0.001);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn new_documents_fit_first_page_or_pair_above_and_below_one_hundred_percent() {
    let dir = TestDir::new();
    for mode in [InitialFit::Height, InitialFit::Width] {
        for percent in [50.0, 80.5, 100.0, 150.0] {
            for double in [false, true] {
                for pages in [1, 3] {
                    let mut config = config();
                    config.appearance.initial_fit = mode;
                    config.appearance.initial_fit_percent = percent;
                    config.appearance.double_page = double;
                    let path = dir.pdf_version(
                        &format!("{mode:?}-{percent}-{double}-{pages}.pdf"),
                        "Alpha",
                        pages,
                    );
                    let (ctx, mut app) = reader(&dir, path, config);
                    let pair = double && pages > 1;
                    let width = if pair { 1200.0 } else { 600.0 };
                    let height = if pair { 1000.0 } else { 800.0 };
                    let gutter = if pair {
                        app.config.appearance.page_gap
                    } else {
                        0.0
                    };
                    let expected = match mode {
                        InitialFit::Height => app.viewport.height() / height,
                        InitialFit::Width => (app.viewport.width() - gutter) / width,
                    } * (percent / 100.0);
                    assert!((app.zoom - expected).abs() < 0.0001);
                    assert_eq!(app.scroll.y, 0.0);
                    let layout = app.layout();
                    let spread = layout.spread(0).unwrap();
                    assert!(
                        (spread.center().x - app.scroll.x - app.viewport.width() * 0.5).abs()
                            < 0.001
                    );
                    assert_eq!(layout.pages[0].top(), 0.0);
                    if pair {
                        assert_eq!(layout.pages[1].top(), 0.0);
                    }
                    assert_eq!(app.fit_mode.unwrap().factor, percent / 100.0);
                    frame(&mut app, &ctx, vec![], vec2(700.0, 600.0));
                    let resized = match mode {
                        InitialFit::Height => app.viewport.height() / height,
                        InitialFit::Width => (app.viewport.width() - gutter) / width,
                    } * (percent / 100.0);
                    assert!(
                        (app.zoom - resized).abs() < 0.0001,
                        "resize discarded the configured fit percentage"
                    );
                    assert_eq!(app.scroll.y, 0.0);
                    let center = app.layout().spread(0).unwrap().center().x - app.scroll.x;
                    assert!((center - app.viewport.width() * 0.5).abs() < 0.001);
                    app.act(Action::FitHeight, &ctx);
                    let layout = app.layout();
                    let page = layout.most_visible(app.scroll.y, app.viewport.height());
                    assert!(
                        (layout.spread(page).unwrap().height() - app.viewport.height()).abs()
                            < 0.001
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn reopening_and_restart_restore_the_saved_view_despite_changed_startup_settings() {
    let dir = TestDir::new();
    let path = dir.pdf("remember.pdf");
    let (ctx, mut app) = reader(&dir, path.clone(), config());
    app.set_zoom(2.0);
    app.rotation = 1;
    app.scroll = vec2(123.0, app.layout().offset(1, 0.32));
    let expected = app.position();
    let second = dir.pdf("other.pdf");
    app.open(second, None, &ctx);
    wait(&mut app, &ctx, |app| !app.loading && !app.initial_fit);
    app.config.appearance.initial_fit = InitialFit::Width;
    app.config.appearance.initial_fit_percent = 50.0;
    app.open(path.clone(), None, &ctx);
    wait(&mut app, &ctx, |app| !app.loading && app.restore.is_none());
    assert_position(app.position(), expected);
    assert!(app.fit_mode.is_none());
    app.save();
    drop(app);
    let mut changed = config();
    changed.appearance.initial_fit_percent = 150.0;
    let (ctx, mut app) = reader(&dir, path, changed);
    assert_position(app.position(), expected);
    frame(&mut app, &ctx, vec![], vec2(1000.0, 800.0));
    assert_position(app.position(), expected);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn explicit_destinations_and_live_reload_do_not_reapply_initial_fit() {
    let dir = TestDir::new();
    let mut config = config();
    config.appearance.initial_fit_percent = 80.0;
    config.live_reload.poll_interval_ms = 100;
    config.live_reload.debounce_ms = 100;
    let (ctx, mut app) = reader(&dir, dir.pdf("start.pdf"), config);
    let destination = Position {
        page: 1,
        fraction: 0.3,
        zoom: 1.25,
        rotation: 0,
        horizontal: 0.0,
    };
    app.open(dir.pdf("destination.pdf"), Some(destination), &ctx);
    wait(&mut app, &ctx, |app| !app.loading && app.restore.is_none());
    assert_position(app.position(), destination);
    let id = app.doc_id;
    dir.pdf_version("destination.pdf", "Updated", 3);
    wait(&mut app, &ctx, |app| app.doc_id != id);
    assert_position(app.position(), destination);
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn initial_fit_scales_before_zoom_limits_and_fits_landscape_pairs_in_portrait() {
    let dir = TestDir::new();
    let (_, mut app) = reader(&dir, dir.pdf("geometry.pdf"), config());
    app.config.appearance.initial_fit = InitialFit::Width;
    app.viewport = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
    app.sizes = vec![PageSize {
        width: 100000.0,
        height: 100000.0,
    }];
    app.config.appearance.initial_fit_percent = 2000.0;
    app.fit_initial();
    assert!(
        (app.zoom - 0.2).abs() < 0.0001,
        "fitted zoom was clamped before scaling"
    );
    for (percent, zoom) in [(0.1, 0.1), (1000000.0, 8.0)] {
        app.config.appearance.initial_fit_percent = percent;
        app.fit_initial();
        assert_eq!(app.zoom, zoom);
        assert_eq!(app.scroll.y, 0.0);
    }
    app.sizes = vec![
        PageSize {
            width: 1000.0,
            height: 600.0,
        },
        PageSize {
            width: 500.0,
            height: 700.0,
        },
    ];
    app.config.appearance.double_page = true;
    app.config.appearance.initial_fit = InitialFit::Height;
    app.config.appearance.initial_fit_percent = 80.0;
    app.fit_initial();
    assert!((app.zoom - 0.64).abs() < 0.0001);
    assert_eq!(app.page_rotation(0), 3);
    assert!((app.layout().spreads[0].height() - 640.0).abs() < 0.001);
}
