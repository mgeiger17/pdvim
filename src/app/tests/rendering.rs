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
