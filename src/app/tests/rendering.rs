use super::*;

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn queued_page_images_upload_one_per_frame_and_scrolling_reuses_them() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("smooth.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| !app.loading && app.sizes.len() == 3);
    app.set_zoom(0.25);
    frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
    let until = Instant::now() + Duration::from_secs(10);
    while !app.requested.is_empty() {
        let before: HashSet<_> = app.textures.keys().copied().collect();
        frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        assert!(
            app.textures
                .keys()
                .filter(|key| !before.contains(key))
                .count()
                <= 1
        );
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    let textures: HashMap<_, _> = app
        .textures
        .iter()
        .map(|(key, page)| (*key, page.texture.id()))
        .collect();
    for offset in 0..200 {
        app.scroll.y = offset as f32 * 0.173;
        frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        assert!(
            app.requested.is_empty(),
            "scrolling must not trigger another raster"
        );
        assert!(
            app.textures
                .iter()
                .all(|(key, page)| textures.get(key) == Some(&page.texture.id()))
        );
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn goto_page_aligns_every_page_at_any_zoom_and_rotation() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("goto.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| !app.loading && app.sizes.len() == 3);
    for rotation in 0..4 {
        for zoom in [0.25, 1.0, 2.0] {
            app.rotation = rotation;
            app.set_zoom(zoom);
            for page in [3, 1, 2] {
                special(&mut app, &ctx, Key::G, egui::Modifiers::CTRL);
                press(&mut app, &ctx, &page.to_string());
                special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
                assert!(app.page_prompt.is_none());
                assert_eq!(app.rotation, rotation);
                assert_eq!(app.zoom, zoom);
                assert!((app.scroll.y - app.layout().pages[page - 1].top()).abs() < 0.01);
                assert_eq!(app.scroll.x, 0.0);
            }
        }
    }
    for action in [Action::FitWidth, Action::FitHeight] {
        app.act(action, &ctx);
        frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        let zoom = app.zoom;
        special(&mut app, &ctx, Key::G, egui::Modifiers::CTRL);
        press(&mut app, &ctx, "3");
        special(&mut app, &ctx, Key::Enter, egui::Modifiers::NONE);
        assert!((app.scroll.y - app.layout().pages[2].top()).abs() < 0.01);
        assert!((app.zoom - zoom).abs() < 0.01);
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn fit_shortcuts_align_the_previously_most_visible_page_to_the_top() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("fit.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |app| !app.loading && !app.sizes.is_empty());
    for rotation in 0..4 {
        for shortcut in ["w", "h", "z"] {
            app.rotation = rotation;
            app.set_zoom(1.0);
            app.scroll.y = app.layout().pages[0].bottom() - 100.0;
            assert_eq!(
                app.layout()
                    .most_visible(app.scroll.y, app.viewport.height()),
                1
            );
            press(&mut app, &ctx, "z");
            press(&mut app, &ctx, shortcut);
            let page = app.layout().pages[1];
            assert!((app.scroll.y - page.top()).abs() < 0.01);
            let (actual, expected) = if shortcut == "w" {
                (page.width(), app.viewport.width())
            } else {
                (page.height(), app.viewport.height())
            };
            assert!((actual - expected).abs() < 0.01);
            assert_eq!(app.scroll.x, 0.0);
        }
    }
    app.act(Action::TableOfContents, &ctx);
    assert!(
        app.picker.as_ref().unwrap().rows[1]
            .label
            .starts_with("    Nested chapter")
    );
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn cached_page_textures_match_display_pixels_after_density_and_rotation_changes() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("sharp.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |a| !a.loading && !a.textures.is_empty());
    app.set_zoom(0.973);
    for density in [1.0, 1.5, 2.0] {
        ctx.set_pixels_per_point(density);
        for rotation in 0..4 {
            app.rotation = rotation;
            app.scroll.y = 17.37;
            frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
            assert_eq!(ctx.pixels_per_point(), density);
            let page = app.layout().pages[0].translate(app.viewport.min.to_vec2() - app.scroll);
            let aligned = geometry::pixel_aligned_page(page, density);
            let displayed = (aligned.size() * density).round();
            let raster = if rotation % 2 == 0 {
                displayed
            } else {
                vec2(displayed.y, displayed.x)
            };
            let key = RenderKey {
                document: app.doc_id,
                page: 0,
                width: raster.x as i32,
                height: raster.y as i32,
            };
            wait(&mut app, &ctx, |a| a.textures.contains_key(&key));
            assert_eq!(
                app.textures[&key].texture.size(),
                [key.width as usize, key.height as usize]
            );
        }
    }
}

#[test]
#[ignore = "requires PDFium; run sh scripts/fetch-pdfium.sh first"]
fn rapid_zoom_out_replaces_previews_with_exact_rasters_for_every_visible_page() {
    let dir = TestDir::new();
    let launch = Launch {
        config: dir.0.join("config.toml"),
        data: dir.0.clone(),
        pdfium: None,
        file: Some(dir.pdf("zoom.pdf")),
        find: false,
        screenshot: None,
    };
    let config = Config::load(&launch.config).unwrap();
    let ctx = egui::Context::default();
    let mut app = Pdvim::create(ctx.clone(), config, Store::open(&dir.0).unwrap(), launch);
    wait(&mut app, &ctx, |a| !a.loading && !a.textures.is_empty());
    for density in [1.0, 2.0] {
        ctx.set_pixels_per_point(density);
        app.scroll = Vec2::ZERO;
        for zoom in [2.0, 1.5, 1.0, 0.85, 0.65, 0.4, 0.27] {
            app.set_zoom(zoom);
            frame(&mut app, &ctx, vec![], vec2(1100.0, 850.0));
        }
        let keys = app
            .layout()
            .pages
            .iter()
            .enumerate()
            .map(|(page, rect)| {
                let rect = geometry::pixel_aligned_page(*rect, density);
                let [width, height] =
                    geometry::page_raster_size(rect, 0, density, 32_000_000, 16384);
                RenderKey {
                    document: app.doc_id,
                    page,
                    width,
                    height,
                }
            })
            .collect::<Vec<_>>();
        wait(&mut app, &ctx, |a| {
            a.requested.is_empty() && keys.iter().all(|key| a.textures.contains_key(key))
        });
        for key in keys {
            assert_eq!(
                app.textures[&key].texture.size(),
                [key.width as usize, key.height as usize]
            );
            assert_eq!(app.textures[&key].touched, app.frame);
        }
        assert!(app.failed_renders.is_empty());
    }
}
