use super::{Row, Target};
use crate::config::Config;
use eframe::egui::{self, Color32, FontId, Rect, pos2};
use std::path::{Component, Path, PathBuf};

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

fn compact_path(value: &str, mut fits: impl FnMut(&str) -> bool) -> String {
    if fits(value) {
        return value.into();
    }
    let components = Path::new(value).components().collect::<Vec<_>>();
    let anchored = components.first().is_some_and(|component| {
        matches!(component, Component::RootDir) || component.as_os_str() == "~"
    });
    let minimum_head = usize::from(anchored);
    // Keep the first folder and as much of the parent-folder suffix as fits.
    for head in (minimum_head..=2).rev() {
        for tail in head + 1..components.len() {
            let mut candidate = components[..head].iter().collect::<PathBuf>();
            candidate.push("...");
            candidate.extend(&components[tail..]);
            let candidate = candidate.display().to_string();
            if fits(&candidate) {
                return candidate;
            }
        }
    }
    let anchor = components[..minimum_head].iter().collect::<PathBuf>();
    if let Some(last) = components.last() {
        let last = last.as_os_str().to_string_lossy();
        // A single very long folder still keeps its distinguishing ending.
        for (offset, _) in last.char_indices() {
            let candidate = anchor
                .join(format!("...{}", &last[offset..]))
                .display()
                .to_string();
            if fits(&candidate) {
                return candidate;
            }
        }
    }
    let abbreviated = anchor.join("...").display().to_string();
    if fits(&abbreviated) {
        abbreviated
    } else {
        String::new()
    }
}

pub(super) fn fit_path(
    ui: &egui::Ui,
    value: &str,
    font: &FontId,
    color: Color32,
    width: f32,
) -> String {
    compact_path(value, |candidate| {
        ui.painter()
            .layout_no_wrap(candidate.into(), font.clone(), color)
            .size()
            .x
            <= width
    })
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
    let detail_font = FontId::monospace(appearance.font_size - 1.0);
    let displayed_detail = if matches!(row.target, Target::File(_)) {
        let short = super::display_path(Path::new(&row.detail), &crate::config::home());
        fit_path(
            ui,
            &short,
            &detail_font,
            muted,
            columns(rect, f32::INFINITY).1.width(),
        )
    } else {
        row.detail.clone()
    };
    let trailing = if page.is_some() {
        page_width
    } else if displayed_detail.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(displayed_detail.clone(), detail_font.clone(), muted)
            .size()
            .x
            .min(rect.width() * 0.42)
    };
    let (label, detail) = columns(rect, trailing);
    text(
        ui,
        detail,
        page.as_deref().unwrap_or(&displayed_detail),
        detail_font,
        muted,
        true,
    );
    text(ui, label, &row.label, font, foreground, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_paths_preserve_the_first_and_parent_folders_when_space_allows() {
        let path = "~/Downloads/course/nested/srt_pdf";
        assert_eq!(compact_path(path, |s| s.len() <= 80), path);
        assert_eq!(
            compact_path(path, |s| s.len() <= 30),
            "~/Downloads/.../nested/srt_pdf"
        );
        assert_eq!(
            compact_path(path, |s| s.len() <= 24),
            "~/Downloads/.../srt_pdf"
        );
        assert_eq!(compact_path(path, |s| s.len() <= 14), "~/.../srt_pdf");
        assert_eq!(
            compact_path("/Volumes/Drive/course/pdfs", |s| s.len() <= 20),
            "/Volumes/.../pdfs"
        );
    }

    #[test]
    fn compact_paths_fit_even_with_long_unicode_folder_names_and_tiny_columns() {
        for path in [
            "~/Downloads/very-long-folder-\u{00fc}bungen",
            "~/folder",
            "/folder",
            "relative-folder",
            "~",
            "",
        ] {
            for width in 0..40 {
                let result = compact_path(path, |s| s.chars().count() <= width);
                assert!(
                    result.chars().count() <= width,
                    "{path} at {width}: {result}"
                );
                if path.starts_with("~/") && !result.is_empty() {
                    assert!(result.starts_with("~/"));
                }
            }
        }
    }

    #[test]
    fn file_rows_render_short_home_paths_without_changing_search_or_targets() {
        let home = crate::config::home();
        let path = home.join("Downloads/srt_pdf/paper.pdf");
        let full_detail = path.parent().unwrap().display().to_string();
        let row = Row {
            label: "paper.pdf".into(),
            detail: full_detail.clone(),
            target: Target::File(path.clone()),
        };
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        let ctx = egui::Context::default();
        for width in [280.0, 900.0] {
            let mut expected = String::new();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rect =
                        Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(width, height(14.0)));
                    expected = fit_path(
                        ui,
                        &super::super::display_path(Path::new(&full_detail), &home),
                        &FontId::monospace(config.appearance.font_size - 1.0),
                        config.appearance.palette().muted,
                        columns(rect, f32::INFINITY).1.width(),
                    );
                    paint(ui, rect, &row, &config, false, 0.0);
                });
            });
            assert!(expected.ends_with("srt_pdf"));
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == expected)
            }));
        }
        assert_eq!(row.detail, full_detail);
        assert!(matches!(&row.target, Target::File(target) if *target == path));
        for query in ["downloads paper".to_owned(), path.display().to_string()] {
            assert_eq!(
                crate::picker::ranked(std::slice::from_ref(&row), &query),
                [0]
            );
        }
    }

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
