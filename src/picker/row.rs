use super::{Row, Target};
use crate::config::Config;
use eframe::egui::{self, Color32, FontId, Rect, pos2};

pub(super) fn height(font_size: f32) -> f32 {
    font_size + 6.0
}

pub(super) fn page_column_width(ui: &egui::Ui, rows: &[Row], font_size: f32) -> f32 {
    let maximum = rows
        .iter()
        .filter_map(|row| match row.target {
            Target::Toc { page, .. } | Target::Highlight { page, .. } => Some(page + 1),
            _ => None,
        })
        .max();
    maximum.map_or(0.0, |page| {
        ui.painter()
            .layout_no_wrap(
                page.to_string(),
                FontId::monospace(font_size - 1.0),
                Color32::WHITE,
            )
            .size()
            .x
            + 10.0
    })
}

fn columns(rect: Rect, trailing: f32) -> (Rect, Rect) {
    let inner = rect.shrink2(egui::vec2(6.0, 0.0));
    let trailing = trailing.min(inner.width() * 0.42);
    let last = Rect::from_min_max(pos2(inner.right() - trailing, inner.top()), inner.max);
    let label = Rect::from_min_max(
        inner.min,
        pos2(
            (last.left() - if trailing > 0.0 { 12.0 } else { 0.0 }).max(inner.left()),
            inner.bottom(),
        ),
    );
    (label, last)
}

fn text(ui: &egui::Ui, rect: Rect, value: &str, font: FontId, color: Color32, right: bool) {
    if rect.width() <= 0.0 || value.is_empty() {
        return;
    }
    let mut job = egui::text::LayoutJob::simple(value.into(), font, color, rect.width());
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let x = if right {
        rect.right() - galley.size().x
    } else {
        rect.left()
    };
    let y = rect.center().y - galley.size().y * 0.5;
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(rect))
        .galley(pos2(x, y), galley, color);
}

pub(super) fn paint(
    ui: &egui::Ui,
    rect: Rect,
    row: &Row,
    config: &Config,
    selected: bool,
    page_width: f32,
) {
    let appearance = &config.appearance;
    let palette = appearance.palette();
    let foreground = if selected {
        palette.accent
    } else {
        palette.foreground
    };
    let muted = if selected {
        palette.foreground
    } else {
        palette.muted
    };
    let font = FontId::monospace(appearance.font_size);
    let page = match row.target {
        Target::Toc { page, .. } | Target::Highlight { page, .. } => Some((page + 1).to_string()),
        _ => None,
    };
    let trailing = if page.is_some() {
        page_width
    } else if row.detail.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(
                row.detail.clone(),
                FontId::monospace(appearance.font_size - 1.0),
                muted,
            )
            .size()
            .x
            .min(rect.width() * 0.42)
    };
    let (label, detail) = columns(rect, trailing);
    text(
        ui,
        detail,
        page.as_deref().unwrap_or(&row.detail),
        FontId::monospace(appearance.font_size - 1.0),
        muted,
        true,
    );
    text(ui, label, &row.label, font, foreground, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_columns_are_disjoint_at_small_and_large_widths() {
        for width in [160.0, 280.0, 450.0, 900.0] {
            let rect = Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(width, height(14.0)));
            for trailing in [80.0, 400.0, 0.0] {
                let (label, last) = columns(rect, trailing);
                assert!(label.right() <= last.left());
                assert!(label.width() > 0.0);
                for column in [label, last] {
                    assert!(rect.contains_rect(column));
                    assert_eq!(column.height(), 20.0);
                }
            }
        }
    }

    #[test]
    fn long_labels_and_metadata_render_as_single_clipped_rows() {
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        let ctx = egui::Context::default();
        for width in [280.0, 900.0] {
            for toc in [false, true] {
                let row = Row {
                    label: "    A long section title with more text than fits in a narrow window"
                        .into(),
                    detail: "/a/very/long/directory/path/containing/research/documents".into(),
                    target: if toc {
                        Target::Toc {
                            page: 1234,
                            fraction: 0.0,
                        }
                    } else {
                        Target::File("/tmp/paper.pdf".into())
                    },
                };
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let rect =
                            Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(width, height(14.0)));
                        paint(ui, rect, &row, &config, true, 70.0);
                    });
                });
                let texts = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) => Some((shape.clip_rect, text)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(texts.len(), 2);
                assert_eq!(
                    texts[0].1.fallback_color,
                    config.appearance.palette().foreground
                );
                if toc {
                    assert_eq!(texts[0].1.galley.job.text, "1235");
                    assert!(texts[0].1.pos.x > texts[1].1.pos.x);
                    assert_eq!(texts[1].1.galley.job.text, row.label);
                }
                for (clip, text) in &texts {
                    assert_eq!(text.galley.rows.len(), 1);
                    assert!(text.galley.size().x <= clip.width() + 0.1);
                    assert!(text.galley.size().y <= height(14.0));
                }
                assert!(
                    texts[0].0.right() <= texts[1].0.left()
                        || texts[1].0.right() <= texts[0].0.left()
                );
            }
        }
    }
}
