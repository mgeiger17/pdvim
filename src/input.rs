use crate::commands::Action;
use anyhow::{Result, bail};
use eframe::egui::{Event, Key};
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct Bindings {
    entries: Vec<(Vec<String>, Action)>,
}

pub fn parse_sequence(s: &str) -> Result<Vec<String>> {
    let keys: Vec<String> = s.split_whitespace().map(str::to_owned).collect();
    if keys.is_empty() {
        bail!("Empty key sequence");
    }
    for key in &keys {
        let special = [
            "<Space>",
            "<Tab>",
            "<Enter>",
            "<Esc>",
            "<Up>",
            "<Down>",
            "<Left>",
            "<Right>",
            "<Backspace>",
            "<Alt-Up>",
        ];
        let modified = ["<C-", "<Cmd-"].iter().any(|prefix| {
            key.strip_prefix(prefix)
                .and_then(|s| s.strip_suffix('>'))
                .is_some_and(|s| s == "," || (s.len() == 1 && s.as_bytes()[0].is_ascii_lowercase()))
        });
        if key.chars().count() != 1 && !special.contains(&key.as_str()) && !modified {
            bail!("Unsupported key notation: {key}");
        }
    }
    Ok(keys)
}

impl Bindings {
    pub fn new(keys: &BTreeMap<String, Vec<String>>) -> Result<Self> {
        let mut entries: Vec<(Vec<String>, Action)> = Vec::new();
        for (id, sequences) in keys {
            let action =
                Action::from_id(id).ok_or_else(|| anyhow::anyhow!("Unknown command {id}"))?;
            for sequence in sequences {
                let seq = parse_sequence(sequence)?;
                for (existing, other) in &entries {
                    if existing.starts_with(&seq) || seq.starts_with(existing) {
                        bail!(
                            "Shortcut conflict: {sequence} ({id}) and {} ({})",
                            existing.join(" "),
                            other.id()
                        );
                    }
                }
                entries.push((seq, action));
            }
        }
        Ok(Self { entries })
    }
    pub fn exact(&self, sequence: &[String]) -> Option<Action> {
        self.entries
            .iter()
            .find(|(s, _)| s == sequence)
            .map(|(_, a)| *a)
    }
    pub fn prefix(&self, sequence: &[String]) -> bool {
        self.entries.iter().any(|(s, _)| s.starts_with(sequence))
    }
    pub fn for_platform(keys: &BTreeMap<String, Vec<String>>, mac: bool) -> Result<Self> {
        let mut keys = keys.clone();
        if !mac {
            for sequences in keys.values_mut() {
                for sequence in sequences {
                    *sequence = sequence.replace("<Cmd-", "<C-");
                }
            }
        }
        Self::new(&keys)
    }
}

pub fn validate_picker(keys: &BTreeMap<String, Vec<String>>) -> Result<()> {
    let mut seen = BTreeMap::new();
    for (command, keys) in keys {
        for key in keys {
            if parse_sequence(key)?.len() != 1 {
                bail!("Picker shortcuts must be single keys");
            }
            if let Some(old) = seen.insert(key, command) {
                bail!("Picker shortcut {key} is assigned to {old} and {command}");
            }
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Sequence {
    pub pending: Vec<String>,
    last_time: f64,
}
impl Sequence {
    pub fn feed(
        &mut self,
        token: String,
        time: f64,
        timeout_ms: u64,
        bindings: &Bindings,
    ) -> Option<Action> {
        if time - self.last_time > timeout_ms as f64 / 1000.0 {
            self.pending.clear();
        }
        self.last_time = time;
        self.pending.push(token.clone());
        if let Some(action) = bindings.exact(&self.pending) {
            self.pending.clear();
            return Some(action);
        }
        if !bindings.prefix(&self.pending) {
            self.pending = vec![token];
            if let Some(action) = bindings.exact(&self.pending) {
                self.pending.clear();
                return Some(action);
            }
            if !bindings.prefix(&self.pending) {
                self.pending.clear();
            }
        }
        None
    }
    pub fn clear(&mut self) {
        self.pending.clear();
    }
}

// Printable keys come from Text, not physical US key codes. This matters for
// German layouts, especially +, _, |, :, ?, and uppercase bindings.
pub fn token(event: &Event) -> Option<String> {
    match event {
        // Winit translates the platform clipboard shortcut into a semantic event.
        Event::Copy => Some(if cfg!(target_os = "macos") {
            "<Cmd-c>".into()
        } else {
            "<C-c>".into()
        }),
        Event::Text(s) if s.chars().count() == 1 => Some(if s == " " {
            "<Space>".into()
        } else {
            s.clone()
        }),
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            let name = if *key == Key::Comma {
                ",".into()
            } else {
                key.name().to_lowercase()
            };
            if modifiers.mac_cmd && !modifiers.ctrl && !modifiers.alt && name.len() == 1 {
                return Some(format!("<Cmd-{name}>"));
            }
            if modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd && name.len() == 1 {
                return Some(format!("<C-{name}>"));
            }
            if modifiers.alt && *key == Key::ArrowUp {
                return Some("<Alt-Up>".into());
            }
            let name = match key {
                Key::Escape => "Esc",
                Key::Enter => "Enter",
                Key::Tab => "Tab",
                Key::ArrowUp => "Up",
                Key::ArrowDown => "Down",
                Key::ArrowLeft => "Left",
                Key::ArrowRight => "Right",
                Key::Backspace => "Backspace",
                Key::Space => "Space",
                _ => return None,
            };
            Some(format!("<{name}>"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_prefix_conflicts() {
        let keys = BTreeMap::from([
            ("first_page".into(), vec!["g g".into()]),
            ("last_page".into(), vec!["g".into()]),
        ]);
        assert!(Bindings::new(&keys).is_err());
    }
    #[test]
    fn sequences_timeout_and_recover() {
        let keys = BTreeMap::from([
            ("first_page".into(), vec!["g g".into()]),
            ("scroll_down".into(), vec!["j".into()]),
        ]);
        let b = Bindings::new(&keys).unwrap();
        let mut seq = Sequence::default();
        assert_eq!(seq.feed("g".into(), 0.0, 1000, &b), None);
        assert_eq!(seq.feed("g".into(), 0.2, 1000, &b), Some(Action::FirstPage));
        seq.feed("g".into(), 0.3, 1000, &b);
        assert_eq!(
            seq.feed("j".into(), 0.4, 1000, &b),
            Some(Action::ScrollDown)
        );
        seq.feed("g".into(), 1.0, 1000, &b);
        assert_eq!(seq.feed("g".into(), 3.0, 1000, &b), None);
    }
    #[test]
    fn accepts_layout_characters() {
        for key in [
            "+",
            "-",
            "_",
            "|",
            "?",
            "R",
            "<C-o>",
            "<Cmd-s>",
            "<Cmd-,>",
            "<C-,>",
            "<Space> <Tab>",
        ] {
            assert!(parse_sequence(key).is_ok());
        }
    }

    #[test]
    fn command_modifier_maps_to_control_on_linux_and_checks_conflicts() {
        let mut keys = BTreeMap::from([("toggle_toolbar".into(), vec!["<Cmd-s>".into()])]);
        for (mac, shortcut) in [(true, "<Cmd-s>"), (false, "<C-s>")] {
            let bindings = Bindings::for_platform(&keys, mac).unwrap();
            assert_eq!(
                bindings.exact(&[shortcut.into()]),
                Some(Action::ToggleToolbar)
            );
        }
        keys.insert("copy_selection".into(), vec!["<C-s>".into()]);
        assert!(Bindings::for_platform(&keys, false).is_err());
        assert!(Bindings::for_platform(&keys, true).is_ok());
    }

    #[test]
    fn settings_shortcut_parses_and_dispatches_on_both_platforms() {
        let keys = BTreeMap::from([("edit_config".into(), vec!["<Cmd-,>".into()])]);
        for (mac, modifiers) in [
            (true, eframe::egui::Modifiers::MAC_CMD),
            (false, eframe::egui::Modifiers::CTRL),
        ] {
            let bindings = Bindings::for_platform(&keys, mac).unwrap();
            let event = Event::Key {
                key: Key::Comma,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            assert_eq!(
                bindings.exact(&[token(&event).unwrap()]),
                Some(Action::EditConfig)
            );
        }
    }

    #[test]
    fn native_copy_event_uses_the_configurable_platform_binding() {
        let config: crate::config::Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        for (mac, shortcut) in [(true, "<Cmd-c>"), (false, "<C-c>")] {
            let bindings = Bindings::for_platform(&config.keys, mac).unwrap();
            assert_eq!(
                bindings.exact(&[shortcut.into()]),
                Some(Action::CopySelection)
            );
            assert_eq!(bindings.exact(&["y".into()]), Some(Action::CopySelection));
        }
        let token = token(&Event::Copy).unwrap();
        let mut keys = config.keys;
        let bindings = Bindings::for_platform(&keys, cfg!(target_os = "macos")).unwrap();
        assert_eq!(
            bindings.exact(std::slice::from_ref(&token)),
            Some(Action::CopySelection)
        );
        keys.insert("copy_selection".into(), vec!["y".into()]);
        let bindings = Bindings::for_platform(&keys, cfg!(target_os = "macos")).unwrap();
        assert_eq!(bindings.exact(&[token]), None);
    }
}
