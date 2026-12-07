use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

#[derive(Debug, Clone, Copy)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}
impl PageSize {
    pub fn portrait_rotation(self) -> u8 {
        if self.width > self.height { 3 } else { 0 }
    }
    pub fn rotated(self, rotation: u8) -> Vec2 {
        if rotation % 2 == 1 {
            vec2(self.height, self.width)
        } else {
            vec2(self.width, self.height)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub page: usize,
    pub fraction: f32,
    pub horizontal: f32,
    pub zoom: f32,
    pub rotation: u8,
}
impl Default for Position {
    fn default() -> Self {
        Self {
            page: 0,
            fraction: 0.0,
            horizontal: 0.0,
            zoom: 1.0,
            rotation: 0,
        }
    }
}

pub struct Layout {
    pub pages: Vec<Rect>,
    pub spreads: Vec<Rect>,
    pub gaps: Vec<(usize, Rect)>,
    columns: usize,
    pub width: f32,
    pub height: f32,
}
impl Layout {
    pub fn new(sizes: &[PageSize], zoom: f32, rotation: u8, gap: f32, viewport_width: f32) -> Self {
        Self::build(sizes, zoom, rotation, gap, viewport_width, 1)
    }
    pub fn double_pages(sizes: &[PageSize], zoom: f32, gap: f32, viewport_width: f32) -> Self {
        Self::build(sizes, zoom, 0, gap, viewport_width, 2)
    }
    fn build(
        sizes: &[PageSize],
        zoom: f32,
        rotation: u8,
        gap: f32,
        viewport_width: f32,
        columns: usize,
    ) -> Self {
        let mut width = viewport_width;
        let mut y = 0.0;
        let mut pages = Vec::with_capacity(sizes.len());
        let mut spreads = Vec::with_capacity(sizes.len().div_ceil(columns));
        let mut gaps = Vec::with_capacity(sizes.len());
        for (row, chunk) in sizes.chunks(columns).enumerate() {
            let mut dimensions = [Vec2::ZERO; 2];
            for (index, size) in chunk.iter().enumerate() {
                dimensions[index] = size.rotated(if columns == 2 {
                    size.portrait_rotation()
                } else {
                    rotation
                }) * zoom;
            }
            let dimensions = &dimensions[..chunk.len()];
            let row_width =
                dimensions.iter().map(|size| size.x).sum::<f32>() + gap * (chunk.len() - 1) as f32;
            let row_height = dimensions.iter().map(|size| size.y).fold(0.0, f32::max);
            let left = (viewport_width - row_width).max(0.0) / 2.0;
            let spread = Rect::from_min_size(pos2(left, y), vec2(row_width, row_height));
            spreads.push(spread);
            let mut x = left;
            for (column, size) in dimensions.iter().enumerate() {
                pages.push(Rect::from_min_size(pos2(x, y), *size));
                x += size.x;
                if column + 1 < chunk.len() {
                    gaps.push((
                        row * columns,
                        Rect::from_min_size(pos2(x, y), vec2(gap, row_height)),
                    ));
                    x += gap;
                }
            }
            if (row + 1) * columns < sizes.len() {
                gaps.push((
                    row * columns,
                    Rect::from_min_size(pos2(left, spread.bottom()), vec2(row_width, gap)),
                ));
            }
            width = width.max(row_width);
            y += row_height + gap;
        }
        Self {
            pages,
            spreads,
            gaps,
            columns,
            width,
            height: (y - gap).max(0.0),
        }
    }
    pub fn most_visible(&self, offset: f32, height: f32) -> usize {
        self.spreads
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                let visible =
                    |r: &&Rect| (r.bottom().min(offset + height) - r.top().max(offset)).max(0.0);
                visible(a).total_cmp(&visible(b))
            })
            .map(|(i, _)| i * self.columns)
            .unwrap_or(0)
    }
    pub fn horizontal_limit(&self, offset: f32, viewport: Vec2) -> f32 {
        self.spread(self.most_visible(offset, viewport.y))
            .map_or(0.0, |page| (page.width() - viewport.x).max(0.0))
    }
    pub fn position(&self, offset: f32) -> (usize, f32) {
        let row = self
            .spreads
            .partition_point(|p| p.top() <= offset)
            .saturating_sub(1);
        let mut page = row * self.columns;
        // A shorter left page can end before the current position within its spread.
        if self.columns == 2
            && self
                .pages
                .get(page)
                .is_some_and(|rect| offset >= rect.bottom())
            && self
                .pages
                .get(page + 1)
                .is_some_and(|rect| offset < rect.bottom())
        {
            page += 1;
        }
        let fraction = self
            .pages
            .get(page)
            .map(|r| (offset - r.top()) / r.height())
            .unwrap_or(0.0);
        (page, fraction.clamp(0.0, 1.0))
    }
    pub fn spread(&self, page: usize) -> Option<&Rect> {
        self.spreads.get(page / self.columns)
    }
    pub fn page_at_horizontal_center(&self, page: usize, center: f32) -> usize {
        let first = page / self.columns * self.columns;
        if self.columns == 2
            && self
                .pages
                .get(first + 1)
                .is_some_and(|rect| center > rect.left())
        {
            first + 1
        } else {
            page
        }
    }
    pub fn offset(&self, page: usize, fraction: f32) -> f32 {
        self.pages
            .get(page.min(self.pages.len().saturating_sub(1)))
            .map(|r| r.top() + r.height() * fraction)
            .unwrap_or(0.0)
    }
    pub fn relative_page(&self, offset: f32, delta: isize) -> f32 {
        let row = self.position(offset).0 / self.columns;
        let Some(spread) = self.spreads.get(row) else {
            return 0.0;
        };
        let fraction = ((offset - spread.top()) / spread.height()).clamp(0.0, 1.0);
        let next = row.saturating_add_signed(delta).min(self.spreads.len() - 1);
        self.spreads[next].top() + self.spreads[next].height() * fraction
    }
}

// Coordinates are normalized to the unrotated page, with the origin at top-left.
pub fn rotate(p: Pos2, rotation: u8) -> Pos2 {
    match rotation % 4 {
        1 => pos2(1.0 - p.y, p.x),
        2 => pos2(1.0 - p.x, 1.0 - p.y),
        3 => pos2(p.y, 1.0 - p.x),
        _ => p,
    }
}
pub fn unrotate(p: Pos2, rotation: u8) -> Pos2 {
    rotate(p, (4 - rotation % 4) % 4)
}
pub fn screen_rect(normalized: Rect, page: Rect, rotation: u8) -> Rect {
    let a = rotate(normalized.min, rotation);
    let b = rotate(normalized.max, rotation);
    Rect::from_two_pos(
        page.min + a.to_vec2() * page.size(),
        page.min + b.to_vec2() * page.size(),
    )
}

pub fn pixel_aligned_page(rect: Rect, pixels_per_point: f32) -> Rect {
    let origin = (rect.min.to_vec2() * pixels_per_point).round() / pixels_per_point;
    // Round the size independently of the scroll offset to avoid requesting a
    // different raster whenever scrolling moves an edge across a pixel boundary.
    let size = (rect.size() * pixels_per_point)
        .round()
        .max(Vec2::splat(1.0))
        / pixels_per_point;
    Rect::from_min_size(origin.to_pos2(), size)
}

pub fn page_raster_size(
    rect: Rect,
    rotation: u8,
    pixels_per_point: f32,
    max_pixels: u64,
    max_texture_side: usize,
) -> [i32; 2] {
    let mut size = (rect.size() * pixels_per_point)
        .round()
        .max(Vec2::splat(1.0));
    if rotation % 2 == 1 {
        size = vec2(size.y, size.x);
    }
    let width = f64::from(size.x);
    let height = f64::from(size.y);
    let side = max_texture_side.clamp(1, 16384) as f64;
    let scale = 1.0_f64
        .min(side / width)
        .min(side / height)
        .min((max_pixels.max(1) as f64 / (width * height)).sqrt());
    let width = ((width * scale).floor().max(1.0) as u64).min(max_pixels.max(1));
    let height = ((height * scale).floor().max(1.0) as u64).min(max_pixels.max(1) / width);
    [width as i32, height as i32]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn double_pages_are_portrait_top_aligned_centered_and_separated_at_every_zoom() {
        let sizes = [
            PageSize {
                width: 600.0,
                height: 800.0,
            },
            PageSize {
                width: 1000.0,
                height: 600.0,
            },
            PageSize {
                width: 300.0,
                height: 500.0,
            },
        ];
        for zoom in [0.25, 1.0, 2.0] {
            let layout = Layout::double_pages(&sizes, zoom, 10.0, 1400.0);
            assert_eq!(layout.pages.len(), 3);
            assert_eq!(layout.spreads.len(), 2);
            assert_eq!(layout.pages[0].top(), layout.pages[1].top());
            assert_eq!(layout.pages[1].left() - layout.pages[0].right(), 10.0);
            assert_eq!(layout.pages[2].top() - layout.spreads[0].bottom(), 10.0);
            assert_eq!(layout.height, 1500.0 * zoom + 10.0);
            assert_eq!(layout.pages[2].center().x, 700.0);
            assert_eq!(layout.gaps.len(), 2);
            for rect in &layout.pages {
                assert!(rect.height() >= rect.width());
            }
            for (_, gap) in &layout.gaps {
                assert!(
                    !layout
                        .pages
                        .iter()
                        .any(|page| gap.intersect(*page).is_positive())
                );
            }
            assert_eq!(
                layout.horizontal_limit(0.0, vec2(1400.0, 100.0)),
                (1200.0 * zoom + 10.0 - 1400.0).max(0.0)
            );
        }
    }

    #[test]
    fn double_page_positions_and_relative_spread_jumps_handle_unequal_heights() {
        let layout = Layout::double_pages(
            &[
                PageSize {
                    width: 100.0,
                    height: 200.0,
                },
                PageSize {
                    width: 100.0,
                    height: 400.0,
                },
                PageSize {
                    width: 100.0,
                    height: 600.0,
                },
            ],
            1.0,
            10.0,
            500.0,
        );
        for offset in [0.0, 100.0, 300.0, 410.0, 900.0] {
            let (page, fraction) = layout.position(offset);
            assert!((layout.offset(page, fraction) - offset).abs() < 0.001);
        }
        assert_eq!(layout.position(300.0), (1, 0.75));
        assert_eq!(layout.relative_page(100.0, 1), 560.0);
        assert_eq!(layout.relative_page(560.0, -1), 100.0);
        assert_eq!(layout.relative_page(560.0, 1), 560.0);
        assert_eq!(layout.most_visible(300.0, 300.0), 2);
    }

    #[test]
    fn double_pages_handle_empty_single_and_even_documents() {
        for count in [0, 1, 2, 4] {
            let layout = Layout::double_pages(
                &vec![
                    PageSize {
                        width: 600.0,
                        height: 800.0
                    };
                    count
                ],
                1.0,
                2.0,
                1400.0,
            );
            assert_eq!(layout.spreads.len(), count.div_ceil(2));
            assert_eq!(layout.pages.len(), count);
            assert_eq!(layout.position(0.0), (0, 0.0));
            assert_eq!(layout.relative_page(0.0, -1), 0.0);
            if count == 0 {
                assert_eq!(layout.height, 0.0);
                assert_eq!(layout.relative_page(0.0, 1), 0.0);
            }
        }
    }
    #[test]
    fn mixed_width_pages_are_centered_against_the_viewport_not_the_widest_page() {
        let layout = Layout::new(
            &[
                PageSize {
                    width: 600.0,
                    height: 800.0,
                },
                PageSize {
                    width: 1200.0,
                    height: 800.0,
                },
            ],
            1.0,
            0,
            2.0,
            800.0,
        );
        assert_eq!(layout.pages[0].left(), 100.0);
        assert_eq!(layout.pages[1].left(), 0.0);
        assert_eq!(layout.horizontal_limit(0.0, vec2(800.0, 400.0)), 0.0);
        assert_eq!(layout.horizontal_limit(802.0, vec2(800.0, 400.0)), 400.0);
    }
    #[test]
    fn native_rasters_map_one_texel_to_one_display_pixel() {
        let page = Rect::from_min_size(pos2(17.13, -40.37), vec2(783.61, 1108.79));
        for density in [1.0, 1.25, 1.5, 2.0] {
            let aligned = pixel_aligned_page(page, density);
            for coordinate in [aligned.min.x, aligned.min.y, aligned.max.x, aligned.max.y] {
                assert!((coordinate * density - (coordinate * density).round()).abs() < 0.001);
            }
            for rotation in 0..4 {
                let raster = page_raster_size(aligned, rotation, density, 32_000_000, 16384);
                let displayed = if rotation % 2 == 0 {
                    raster
                } else {
                    [raster[1], raster[0]]
                };
                assert!((displayed[0] as f32 - aligned.width() * density).abs() < 0.001);
                assert!((displayed[1] as f32 - aligned.height() * density).abs() < 0.001);
                // Pixel centers land at texture texel centers, not between samples.
                let center = aligned.min + vec2(0.5, 0.5) / density;
                let uv = (center - aligned.min) / aligned.size();
                assert!((uv.x * displayed[0] as f32 - 0.5).abs() < 0.001);
                assert!((uv.y * displayed[1] as f32 - 0.5).abs() < 0.001);
            }
        }
    }

    #[test]
    fn fractional_scrolling_does_not_change_raster_dimensions() {
        let page = Rect::from_min_size(pos2(17.13, 83.37), vec2(783.61, 1108.79));
        let expected = page_raster_size(pixel_aligned_page(page, 2.0), 0, 2.0, 32_000_000, 16384);
        for step in 0..100 {
            let shifted = page.translate(vec2(-0.13, -0.17) * step as f32);
            let raster =
                page_raster_size(pixel_aligned_page(shifted, 2.0), 0, 2.0, 32_000_000, 16384);
            assert_eq!(raster, expected);
        }
    }

    #[test]
    fn raster_sizes_respect_both_gpu_and_memory_limits() {
        for size in [
            vec2(600.0, 800.0),
            vec2(80000.0, 120000.0),
            vec2(1.0, 90000.0),
        ] {
            for max_pixels in [1, 1_000_000, 32_000_000] {
                for max_side in [1024, 8192, 32768] {
                    for rotation in 0..4 {
                        let [width, height] = page_raster_size(
                            Rect::from_min_size(Pos2::ZERO, size),
                            rotation,
                            2.0,
                            max_pixels,
                            max_side,
                        );
                        assert!(width > 0 && height > 0);
                        assert!(width as usize <= max_side.min(16384));
                        assert!(height as usize <= max_side.min(16384));
                        assert!(width as u64 * height as u64 <= max_pixels);
                    }
                }
            }
        }
    }
    #[test]
    fn page_gap_stays_constant_across_zoom_and_rotation() {
        for zoom in [0.5, 1.0, 2.0] {
            for rotation in 0..4 {
                let layout = Layout::new(
                    &[PageSize {
                        width: 100.0,
                        height: 200.0,
                    }; 3],
                    zoom,
                    rotation,
                    2.0,
                    800.0,
                );
                for pair in layout.pages.windows(2) {
                    assert_eq!(pair[1].top() - pair[0].bottom(), 2.0);
                }
            }
        }
    }
    #[test]
    fn relative_jump_handles_different_sizes_and_gaps() {
        let l = Layout::new(
            &[
                PageSize {
                    width: 100.0,
                    height: 200.0,
                },
                PageSize {
                    width: 100.0,
                    height: 400.0,
                },
            ],
            2.0,
            0,
            10.0,
            100.0,
        );
        assert_eq!(l.relative_page(100.0, 1), 610.0);
        assert_eq!(l.relative_page(610.0, -1), 100.0);
        assert_eq!(l.relative_page(100.0, -1), 100.0);
    }
    #[test]
    fn transforms_round_trip() {
        for r in 0..4 {
            let p = pos2(0.25, 0.75);
            assert_eq!(unrotate(rotate(p, r), r), p);
        }
    }
    #[test]
    fn alignment_chooses_most_visible() {
        let l = Layout::new(
            &[PageSize {
                width: 100.0,
                height: 200.0,
            }; 3],
            1.0,
            0,
            10.0,
            100.0,
        );
        assert_eq!(l.most_visible(180.0, 180.0), 1);
    }
}
