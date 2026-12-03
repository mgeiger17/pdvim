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
                let rect = Rect::from_min_size(pos2((width - size.x) / 2.0, y), size);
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

#[cfg(test)]
mod tests {
    use super::*;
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
