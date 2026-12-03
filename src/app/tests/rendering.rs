use super::*;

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
