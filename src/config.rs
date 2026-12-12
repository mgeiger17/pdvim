use crate::commands::Action;
use anyhow::{Context, Result, bail};
use eframe::egui::Color32;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub const DEFAULT_CONFIG: &str = include_str!("../config/default.toml");

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub appearance: Appearance,
    pub navigation: Navigation,
    pub rendering: Rendering,
    pub live_reload: LiveReload,
    pub files: Files,
    pub keys: BTreeMap<String, Vec<String>>,
    pub picker_keys: BTreeMap<String, Vec<String>>,
    pub history_keys: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    #[serde(default)]
    pub theme: crate::theme::Theme,
    pub show_toolbar: bool,
    pub double_page: bool,
    pub initial_fit: InitialFit,
    pub initial_fit_percent: f32,
    pub background: String,
    pub page_gap_color: String,
    pub page_gap: f32,
    pub foreground: String,
    pub muted: String,
    pub accent: String,
    pub selection: String,
    pub highlight: String,
    pub font_size: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InitialFit {
    Width,
    Height,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Navigation {
    pub step: f32,
    pub scroll_speed: f32,
    pub hold_scroll_multiplier: f32,
    pub hold_delay_ms: u64,
    pub sequence_timeout_ms: u64,
    pub zoom_factor: f32,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rendering {
    pub cache_mb: usize,
    pub max_page_pixels: u64,
    pub lcd_text: bool,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveReload {
    pub enabled: bool,
    pub poll_interval_ms: u64,
    pub debounce_ms: u64,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Files {
    pub search_root: String,
    pub include_paths: Vec<String>,
    pub exclude_paths: Vec<String>,
    pub include_hidden: bool,
    pub skip_sensitive_dirs: bool,
    pub exclude_dirs: Vec<String>,
}

pub fn color(s: &str) -> Result<Color32> {
    if s.len() != 7 || !s.starts_with('#') {
        bail!("Expected color #RRGGBB, got {s}");
    }
    let rgb = u32::from_str_radix(&s[1..], 16).context("Invalid color")?;
    Ok(Color32::from_rgb(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ))
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let mut value: toml::Value = toml::from_str(DEFAULT_CONFIG)?;
        if path.exists() {
            let mut user = toml::from_str(&std::fs::read_to_string(path)?)
                .with_context(|| format!("Invalid TOML in {}", path.display()))?;
            normalize_legacy_keys(&mut user);
            preserve_legacy_colors(&mut user);
            merge(&mut value, user);
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, DEFAULT_CONFIG)?;
        }
        let config: Self = value.try_into()?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        for path in &self.files.include_paths {
            if path.is_empty() {
                bail!("include_paths must not contain empty paths");
            }
            glob::Pattern::new(path).context("Invalid include_paths pattern")?;
        }
        if self.files.exclude_paths.iter().any(|path| path.is_empty()) {
            bail!("exclude_paths must not contain empty paths");
        }
        let a = &self.appearance;
        if !a.initial_fit_percent.is_finite() || a.initial_fit_percent <= 0.0 {
            bail!("initial_fit_percent must be a finite number greater than 0");
        }
        for c in [
            &a.background,
            &a.page_gap_color,
            &a.foreground,
            &a.muted,
            &a.accent,
            &a.selection,
            &a.highlight,
        ] {
            color(c)?;
        }
        if !a.page_gap.is_finite() || !(0.0..=200.0).contains(&a.page_gap) {
            bail!("page_gap must be 0..200");
        }
        if !a.font_size.is_finite() || !(10.0..=32.0).contains(&a.font_size) {
            bail!("font_size must be 10..32");
        }
        let n = &self.navigation;
        if !(100..=60000).contains(&self.live_reload.poll_interval_ms)
            || !(100..=10000).contains(&self.live_reload.debounce_ms)
        {
            bail!("live_reload poll_interval_ms must be 100..60000 and debounce_ms 100..10000");
        }
        if !n.zoom_factor.is_finite() || !(1.01..=2.0).contains(&n.zoom_factor) {
            bail!("zoom_factor must be 1.01..2");
        }
        if !n.step.is_finite()
            || !(1.0..=1000.0).contains(&n.step)
            || !n.scroll_speed.is_finite()
            || !(1.0..=10000.0).contains(&n.scroll_speed)
        {
            bail!("Invalid navigation speed");
        }
        if !n.hold_scroll_multiplier.is_finite()
            || !(0.1..=10.0).contains(&n.hold_scroll_multiplier)
        {
            bail!("hold_scroll_multiplier must be 0.1..10");
        }
        if !(16..=4096).contains(&self.rendering.cache_mb)
            || !(1_000_000..=100_000_000).contains(&self.rendering.max_page_pixels)
        {
            bail!("Invalid rendering memory limit");
        }
        for key in self.keys.keys() {
            if Action::from_id(key).is_none() {
                bail!("Unknown command: {key}");
            }
        }
        for key in self.picker_keys.keys() {
            if !["next", "previous", "accept", "cancel", "parent_directory"].contains(&key.as_str())
            {
                bail!("Unknown picker command: {key}");
            }
        }
        crate::input::Bindings::for_platform(&self.keys, cfg!(target_os = "macos"))?;
        crate::input::validate_picker(&self.picker_keys)?;
        for (command, keys) in &self.history_keys {
            if !["previous", "next"].contains(&command.as_str()) {
                bail!("Unknown history command: {command}");
            }
            for reserved in ["accept", "cancel", "parent_directory"] {
                if keys
                    .iter()
                    .any(|key| self.picker_keys[reserved].contains(key))
                {
                    bail!("History keys conflict with picker command: {reserved}");
                }
            }
        }
        crate::input::validate_picker(&self.history_keys)?;
        Ok(())
    }

    pub fn shortcuts(&self, action: Action) -> String {
        self.keys
            .get(action.id())
            .map(|v| v.join(", "))
            .unwrap_or_default()
    }
}

fn preserve_legacy_colors(user: &mut toml::Value) {
    let Some(appearance) = user
        .get_mut("appearance")
        .and_then(toml::Value::as_table_mut)
    else {
        return;
    };
    if !appearance.contains_key("theme")
        && [
            "background",
            "foreground",
            "muted",
            "accent",
            "selection",
            "page_gap_color",
            "highlight",
        ]
        .iter()
        .any(|key| appearance.contains_key(*key))
    {
        appearance.insert("theme".into(), toml::Value::String("custom".into()));
    }
}

fn normalize_legacy_keys(user: &mut toml::Value) {
    let Some(keys) = user.get_mut("keys").and_then(toml::Value::as_table_mut) else {
        return;
    };
    for (old, new) in [
        ("set_bookmark", "set_mark"),
        ("goto_bookmark", "goto_mark"),
        ("list_bookmarks", "list_marks"),
        ("delete_bookmark", "delete_mark"),
    ] {
        if let Some(value) = keys.remove(old) {
            keys.entry(new).or_insert(value);
        }
    }
}

fn merge(base: &mut toml::Value, user: toml::Value) {
    if let (Some(base), Some(user)) = (base.as_table_mut(), user.as_table()) {
        for (k, v) in user {
            if let Some(existing) = base.get_mut(k) {
                merge(existing, v.clone());
            } else {
                base.insert(k.clone(), v.clone());
            }
        }
    } else {
        *base = user;
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
pub fn expand_home(path: &str) -> PathBuf {
    if path == "~" {
        home()
    } else if let Some(tail) = path.strip_prefix("~/") {
        home().join(tail)
    } else {
        PathBuf::from(path)
    }
}
pub fn config_path() -> PathBuf {
    config_path_from(std::env::var_os("XDG_CONFIG_HOME").as_deref(), &home())
}
fn config_path_from(xdg: Option<&std::ffi::OsStr>, home: &Path) -> PathBuf {
    xdg.map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("pdvim/config.toml")
}
pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("pdvim")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_uses_xdg_on_all_platforms_and_ignores_invalid_relative_values() {
        let home = Path::new("/home/reader");
        for value in [
            None,
            Some(std::ffi::OsStr::new("")),
            Some(std::ffi::OsStr::new("relative")),
        ] {
            assert_eq!(
                config_path_from(value, home),
                home.join(".config/pdvim/config.toml")
            );
        }
        assert_eq!(
            config_path_from(Some(std::ffi::OsStr::new("/tmp/config")), home),
            Path::new("/tmp/config/pdvim/config.toml")
        );
    }
    #[test]
    fn defaults_are_valid() {
        let config = toml::from_str::<Config>(DEFAULT_CONFIG).unwrap();
        config.validate().unwrap();
        assert_eq!(config.appearance.page_gap, 2.0);
        assert!(!config.appearance.double_page);
        assert_eq!(config.keys["edit_config"], ["<Space> c", "<Cmd-,>"]);
        assert_eq!(config.keys["goto_page"], ["<C-g>"]);
        for mac in [false, true] {
            let bindings = crate::input::Bindings::for_platform(&config.keys, mac).unwrap();
            for (key, action) in [
                ("f", Action::FindPdf),
                ("o", Action::OpenFile),
                ("r", Action::RecentFiles),
                ("n", Action::NewWindow),
                ("c", Action::EditConfig),
                ("u", Action::ToggleToolbar),
                ("h", Action::ListHighlights),
                ("d", Action::ToggleDoublePage),
                ("T", Action::ToggleTheme),
                ("q", Action::CloseWindow),
            ] {
                assert_eq!(
                    bindings.exact(&["<Space>".into(), key.into()]),
                    Some(action)
                );
            }
            assert_eq!(bindings.exact(&["q".into()]), Some(Action::CloseWindow));
            assert_eq!(
                bindings.exact(&["H".into()]),
                Some(Action::HighlightSelection)
            );
            for (sequence, action) in [
                (["z", "w"], Action::FitWidth),
                (["z", "h"], Action::FitHeight),
                (["z", "z"], Action::AlignPage),
                (["d", "m"], Action::DeleteMark),
                (["d", "h"], Action::DeleteHighlight),
            ] {
                assert_eq!(bindings.exact(&sequence.map(String::from)), Some(action));
            }
            for removed in [
                vec!["z"],
                vec!["_"],
                vec!["|"],
                vec!["d", "b"],
                vec!["<Space>", "a"],
            ] {
                assert_eq!(
                    bindings.exact(&removed.into_iter().map(String::from).collect::<Vec<_>>()),
                    None
                );
            }
        }
        let mut config = config;
        config
            .keys
            .insert("edit_config".into(), vec!["<Space> e".into()]);
        config.validate().unwrap();
        assert_eq!(
            crate::input::Bindings::new(&config.keys)
                .unwrap()
                .exact(&["<Space>".into(), "e".into()]),
            Some(Action::EditConfig)
        );
    }
    #[test]
    fn colors_are_strict() {
        assert!(color("#000000").is_ok());
        assert!(color("red").is_err());
        assert!(color("#zzzzzz").is_err());
    }

    #[test]
    fn initial_fit_defaults_merge_and_validate_positive_percentages() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.0.join("config.toml");
        let legacy = "[appearance]\nshow_toolbar = true\n";
        std::fs::write(&path, legacy).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.appearance.initial_fit, InitialFit::Height);
        assert_eq!(config.appearance.initial_fit_percent, 100.0);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), legacy);
        for mode in ["height", "width"] {
            for percent in ["0.1", "50", "80.5", "100", "150", "1000"] {
                std::fs::write(
                    &path,
                    format!(
                        "[appearance]\ninitial_fit = '{mode}'\ninitial_fit_percent = {percent}\n"
                    ),
                )
                .unwrap();
                let config = Config::load(&path).unwrap();
                assert_eq!(
                    config.appearance.initial_fit == InitialFit::Width,
                    mode == "width"
                );
                assert_eq!(
                    config.appearance.initial_fit_percent,
                    percent.parse::<f32>().unwrap()
                );
            }
        }
        for percent in ["0", "-20", "nan", "inf", "-inf", "'80%'"] {
            std::fs::write(
                &path,
                format!("[appearance]\ninitial_fit_percent = {percent}\n"),
            )
            .unwrap();
            assert!(
                Config::load(&path).is_err(),
                "accepted invalid percentage {percent}"
            );
        }
        std::fs::write(&path, "[appearance]\ninitial_fit = 'page'\n").unwrap();
        assert!(Config::load(&path).is_err());
    }

    #[test]
    fn theme_presets_override_legacy_colors_only_when_explicitly_selected() {
        use crate::theme::Theme;
        let dir = crate::test_support::TestDir::new();
        let path = dir.0.join("config.toml");
        let original = "[appearance]\nbackground = '#123456'\nforeground = '#eeeeee'\n";
        std::fs::write(&path, original).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.appearance.theme, Theme::Custom);
        assert_eq!(
            config.appearance.palette().background,
            color("#123456").unwrap()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        std::fs::write(&path, format!("{original}theme = 'light'\n")).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.appearance.theme, Theme::Light);
        assert_eq!(config.appearance.palette().background, Color32::WHITE);
        assert_eq!(config.appearance.background, "#123456");
        std::fs::write(&path, "[appearance]\npage_gap = 5.0\n").unwrap();
        assert_eq!(Config::load(&path).unwrap().appearance.theme, Theme::Dark);
        std::fs::write(&path, "[appearance]\ntheme = 'unknown'\n").unwrap();
        assert!(Config::load(&path).is_err());
        std::fs::write(&path, "[keys]\ntoggle_theme = ['<Space> v']\n").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.shortcuts(Action::ToggleTheme), "<Space> v");
    }

    #[test]
    fn double_page_startup_and_shortcut_are_configurable_without_shadowing_deletion() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.0.join("config.toml");
        std::fs::write(
            &path,
            "[appearance]\ndouble_page = true\n[keys]\ntoggle_double_page = ['<Space> v']\n",
        )
        .unwrap();
        let config = Config::load(&path).unwrap();
        assert!(config.appearance.double_page);
        let bindings = crate::input::Bindings::new(&config.keys).unwrap();
        assert_eq!(
            bindings.exact(&["<Space>".into(), "v".into()]),
            Some(Action::ToggleDoublePage)
        );
        assert_eq!(
            bindings.exact(&["d".into(), "m".into()]),
            Some(Action::DeleteMark)
        );
        assert_eq!(
            bindings.exact(&["d".into(), "h".into()]),
            Some(Action::DeleteHighlight)
        );
        std::fs::write(&path, "[keys]\ntoggle_double_page = ['d']\n").unwrap();
        assert!(Config::load(&path).is_err());
    }

    #[test]
    fn hold_scroll_multiplier_inherits_default_and_rejects_invalid_values() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.0.join("config.toml");
        std::fs::write(&path, "[navigation]\nscroll_speed = 800.0\n").unwrap();
        let mut config = Config::load(&path).unwrap();
        assert_eq!(config.navigation.scroll_speed, 800.0);
        assert_eq!(config.navigation.hold_scroll_multiplier, 2.0);
        for value in [0.0, -1.0, 10.1, f32::NAN, f32::INFINITY] {
            config.navigation.hold_scroll_multiplier = value;
            assert!(config.validate().is_err());
        }
        for value in [0.1, 1.0, 2.5, 10.0] {
            config.navigation.hold_scroll_multiplier = value;
            config.validate().unwrap();
        }
        std::fs::write(&path, "[navigation]\nhold_scroll_multiplier = 3.0\n").unwrap();
        assert_eq!(
            Config::load(&path)
                .unwrap()
                .navigation
                .hold_scroll_multiplier,
            3.0
        );
    }

    #[test]
    fn legacy_mark_keys_preserve_custom_arrays_and_new_names_take_precedence() {
        let dir = crate::test_support::TestDir::new();
        let path = dir.0.join("config.toml");
        let original = "[keys]\nset_bookmark = ['m', 's m']\ngoto_bookmark = ['`']\nlist_bookmarks = []\ndelete_bookmark = ['d b']\n";
        std::fs::write(&path, original).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.keys["set_mark"], ["m", "s m"]);
        assert_eq!(config.keys["goto_mark"], ["`"]);
        assert!(config.keys["list_marks"].is_empty());
        assert_eq!(config.keys["delete_mark"], ["d b"]);
        assert!(config.keys.keys().all(|key| !key.contains("bookmark")));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        std::fs::write(&path, format!("{original}delete_mark = ['d m']\n")).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.keys["delete_mark"], ["d m"]);
        assert_eq!(config.shortcuts(Action::SetMark), "m, s m");
        std::fs::write(&path, format!("{original}delete_mark = ['m']\n")).unwrap();
        assert!(Config::load(&path).is_err());
    }
    #[test]
    fn partial_config_keeps_defaults() {
        let mut base: toml::Value = toml::from_str(DEFAULT_CONFIG).unwrap();
        merge(
            &mut base,
            toml::from_str("[appearance]\npage_gap = 17.0\n[keys]\nzoom_in = []").unwrap(),
        );
        let c: Config = base.try_into().unwrap();
        c.validate().unwrap();
        assert!(!c.appearance.show_toolbar);
        assert_eq!(c.appearance.page_gap, 17.0);
        assert!(c.keys["zoom_in"].is_empty());
        assert_eq!(c.keys["zoom_out"], ["-"]);
        assert!(c.live_reload.enabled);
        assert!(c.files.skip_sensitive_dirs);
        assert_eq!(c.keys["copy_file_path"], ["<Space> p"]);
        assert_eq!(c.history_keys["previous"], ["<Up>"]);
        assert_eq!(c.history_keys["next"], ["<Down>"]);
    }

    #[test]
    fn history_keys_can_be_remapped_and_disabled_but_not_shadow_accept_or_cancel() {
        let mut config: Config = toml::from_str(DEFAULT_CONFIG).unwrap();
        config
            .history_keys
            .insert("previous".into(), vec!["<C-u>".into()]);
        config.history_keys.insert("next".into(), vec![]);
        config.validate().unwrap();
        for keys in [vec!["<Enter>"], vec!["<Esc>"], vec!["g g"]] {
            config.history_keys.insert(
                "previous".into(),
                keys.into_iter().map(String::from).collect(),
            );
            assert!(config.validate().is_err());
        }
        config
            .history_keys
            .insert("previous".into(), vec!["<Down>".into()]);
        config
            .history_keys
            .insert("next".into(), vec!["<Down>".into()]);
        assert!(config.validate().is_err());
    }

    #[test]
    fn older_file_settings_inherit_safe_search_defaults() {
        let mut base: toml::Value = toml::from_str(DEFAULT_CONFIG).unwrap();
        merge(
            &mut base,
            toml::from_str(
                "[files]\nsearch_root = '~'\ninclude_hidden = true\nexclude_dirs = ['target']",
            )
            .unwrap(),
        );
        let config: Config = base.try_into().unwrap();
        config.validate().unwrap();
        assert!(config.files.skip_sensitive_dirs);
        assert_eq!(config.files.exclude_dirs, ["target"]);
        assert!(config.files.include_paths.contains(&"~/Downloads".into()));
        assert!(
            config
                .files
                .include_paths
                .contains(&"~/Library/CloudStorage/OneDrive*".into())
        );
    }

    #[test]
    fn explicit_path_lists_replace_defaults_and_reject_invalid_includes() {
        let mut base: toml::Value = toml::from_str(DEFAULT_CONFIG).unwrap();
        merge(&mut base, toml::from_str("[files]\ninclude_paths = []\nexclude_paths = ['~/private']\n[rendering]\nlcd_text = false").unwrap());
        let mut config: Config = base.try_into().unwrap();
        config.validate().unwrap();
        assert!(config.files.include_paths.is_empty());
        assert_eq!(config.files.exclude_paths, ["~/private"]);
        assert!(!config.rendering.lcd_text);
        for pattern in ["", "[broken"] {
            config.files.include_paths = vec![pattern.into()];
            assert!(config.validate().is_err());
        }
    }

    #[test]
    fn live_reload_intervals_are_bounded_and_path_shortcut_can_be_remapped() {
        let mut base: toml::Value = toml::from_str(DEFAULT_CONFIG).unwrap();
        merge(&mut base, toml::from_str("[live_reload]\nenabled = false\npoll_interval_ms = 1000\n[keys]\ncopy_file_path = ['<C-p>']").unwrap());
        let mut config: Config = base.try_into().unwrap();
        config.validate().unwrap();
        assert!(!config.live_reload.enabled);
        assert_eq!(config.live_reload.debounce_ms, 300);
        let bindings = crate::input::Bindings::new(&config.keys).unwrap();
        assert_eq!(
            bindings.exact(&["<C-p>".into()]),
            Some(Action::CopyFilePath)
        );
        assert_eq!(bindings.exact(&["<Space>".into(), "p".into()]), None);
        for interval in [0, 99, 60001, u64::MAX] {
            config.live_reload.poll_interval_ms = interval;
            assert!(config.validate().is_err());
        }
        config.live_reload.poll_interval_ms = 500;
        for interval in [0, 99, 10001, u64::MAX] {
            config.live_reload.debounce_ms = interval;
            assert!(config.validate().is_err());
        }
    }
}
