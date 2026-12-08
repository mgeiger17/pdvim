use crate::config::{Appearance, color};
use eframe::egui::{self, Color32};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    pub window: Color32,
    pub hover: Color32,
    pub foreground: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub page_gap: Color32,
    pub highlight: Color32,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

impl Theme {
    fn palette(self) -> Palette {
        if self == Self::Light {
            Palette {
                dark: false,
                background: Color32::WHITE,
                window: Color32::WHITE,
                hover: rgb(0xe6e6e6),
                foreground: rgb(0x242424),
                muted: rgb(0x626262),
                accent: rgb(0x236960),
                selection: rgb(0xdceee9),
                page_gap: rgb(0xb8b8b8),
                highlight: rgb(0xe5c75b),
            }
        } else {
            Palette {
                dark: true,
                background: rgb(0x181818),
                window: rgb(0x1a1a1a),
                hover: rgb(0x282828),
                foreground: rgb(0xdddddd),
                muted: rgb(0x929292),
                accent: rgb(0x83c5be),
                selection: rgb(0x344c4a),
                page_gap: rgb(0xb8b8b8),
                highlight: rgb(0xe5c75b),
            }
        }
    }
}

impl Appearance {
    pub fn palette(&self) -> Palette {
        if self.theme != Theme::Custom {
            return self.theme.palette();
        }
        let background = color(&self.background).expect("validated appearance color");
        let [r, g, b, _] = background.to_array();
        let dark = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) < 128_000;
        Palette {
            background,
            foreground: color(&self.foreground).unwrap(),
            muted: color(&self.muted).unwrap(),
            accent: color(&self.accent).unwrap(),
            selection: color(&self.selection).unwrap(),
            page_gap: color(&self.page_gap_color).unwrap(),
            highlight: color(&self.highlight).unwrap(),
            ..if dark {
                Theme::Dark.palette()
            } else {
                Theme::Light.palette()
            }
        }
    }

    pub fn apply_style(&self, ctx: &egui::Context) {
        let palette = self.palette();
        let mut style = (*ctx.style()).clone();
        ctx.set_theme(if palette.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        style.visuals = if palette.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        style.visuals.panel_fill = palette.background;
        style.visuals.window_fill = palette.window;
        style.visuals.window_corner_radius = egui::CornerRadius::ZERO;
        style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::ZERO;
        style.visuals.selection.bg_fill = palette.selection;
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, palette.accent);
        style.visuals.override_text_color = Some(palette.foreground);
        style.override_font_id = Some(egui::FontId::monospace(self.font_size));
        ctx.set_style(style);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DEFAULT_CONFIG};

    #[test]
    fn standard_palettes_have_exact_canvas_colors_and_keep_custom_values() {
        let mut appearance = toml::from_str::<Config>(DEFAULT_CONFIG).unwrap().appearance;
        let default = appearance.palette();
        assert_eq!(default.background, rgb(0x181818));
        appearance.theme = Theme::Custom;
        assert_eq!(appearance.palette(), default);
        appearance.background = "#123456".into();
        let custom = appearance.palette();
        appearance.theme = Theme::Light;
        assert_eq!(appearance.palette().background, Color32::WHITE);
        assert_eq!(appearance.palette().window, Color32::WHITE);
        appearance.theme = Theme::Dark;
        assert_eq!(appearance.palette(), default);
        appearance.theme = Theme::Custom;
        assert_eq!(appearance.palette(), custom);
        appearance.background = "#ffffff".into();
        assert!(!appearance.palette().dark);
    }

    #[test]
    fn switching_themes_updates_all_native_surfaces_without_changing_spacing() {
        let mut appearance = toml::from_str::<Config>(DEFAULT_CONFIG).unwrap().appearance;
        let ctx = egui::Context::default();
        ctx.style_mut(|style| style.spacing.item_spacing = egui::vec2(8.0, 6.0));
        for theme in [Theme::Light, Theme::Dark, Theme::Light, Theme::Custom] {
            appearance.theme = theme;
            appearance.apply_style(&ctx);
            let style = ctx.style();
            let palette = appearance.palette();
            assert_eq!(style.visuals.dark_mode, palette.dark);
            assert_eq!(style.visuals.panel_fill, palette.background);
            assert_eq!(style.visuals.window_fill, palette.window);
            assert_eq!(style.visuals.override_text_color, Some(palette.foreground));
            assert_eq!(style.visuals.selection.bg_fill, palette.selection);
            assert_eq!(style.spacing.item_spacing, egui::vec2(8.0, 6.0));
        }
    }

    #[test]
    fn preset_text_and_selected_rows_have_readable_contrast() {
        fn luminance(color: Color32) -> f32 {
            let [r, g, b, _] = color.to_array();
            let linear = |channel: u8| {
                let value = f32::from(channel) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        }
        for theme in [Theme::Light, Theme::Dark] {
            let palette = theme.palette();
            for (foreground, background) in [
                (palette.foreground, palette.background),
                (palette.foreground, palette.window),
                (palette.muted, palette.window),
                (palette.accent, palette.selection),
                (palette.foreground, palette.hover),
                (palette.foreground, palette.selection),
            ] {
                let a = luminance(foreground);
                let b = luminance(background);
                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(
                    contrast >= 3.0,
                    "{theme:?}: {foreground:?} on {background:?}: {contrast}"
                );
            }
        }
    }
}
