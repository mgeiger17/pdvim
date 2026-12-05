use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

#[derive(Debug, Clone, Copy)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}
impl PageSize {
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
    pub width: f32,
    pub height: f32,
}
impl Layout {
    pub fn new(sizes: &[PageSize], zoom: f32, rotation: u8, gap: f32, viewport_width: f32) -> Self {
        let width = sizes
            .iter()
            .map(|s| s.rotated(rotation).x * zoom)
            .fold(viewport_width, f32::max);
        let mut y = 0.0;
        let pages = sizes
            .iter()
            .map(|s| {
                let size = s.rotated(rotation) * zoom;
                let rect =
                    Rect::from_min_size(pos2((viewport_width - size.x).max(0.0) / 2.0, y), size);
                y += size.y + gap;
                rect
            })
            .collect::<Vec<_>>();
        Self {
            pages,
            width,
            height: (y - gap).max(0.0),
        }
    }
    pub fn most_visible(&self, offset: f32, height: f32) -> usize {
        self.pages
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                let visible =
                    |r: &&Rect| (r.bottom().min(offset + height) - r.top().max(offset)).max(0.0);
                visible(a).total_cmp(&visible(b))
            })
            .map(|(i, _)| i)
            .unwrap_or(0)
    }
    pub fn horizontal_limit(&self, offset: f32, viewport: Vec2) -> f32 {
        self.pages
            .get(self.most_visible(offset, viewport.y))
            .map_or(0.0, |page| (page.width() - viewport.x).max(0.0))
    }
    pub fn position(&self, offset: f32) -> (usize, f32) {
        let page = self
            .pages
            .partition_point(|p| p.top() <= offset)
            .saturating_sub(1);
        let fraction = self
            .pages
            .get(page)
            .map(|r| (offset - r.top()) / r.height())
            .unwrap_or(0.0);
        (page, fraction.clamp(0.0, 1.0))
    }
    pub fn offset(&self, page: usize, fraction: f32) -> f32 {
        self.pages
            .get(page.min(self.pages.len().saturating_sub(1)))
            .map(|r| r.top() + r.height() * fraction)
            .unwrap_or(0.0)
    }
    pub fn relative_page(&self, offset: f32, delta: isize) -> f32 {
        let (page, fraction) = self.position(offset);
        let next = page
            .saturating_add_signed(delta)
            .min(self.pages.len().saturating_sub(1));
        self.offset(next, fraction)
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
