use crate::{config::Config, input};
use eframe::egui;

pub(crate) const LIMIT: usize = 10;

#[derive(Clone, Copy)]
pub(crate) enum HistoryKind {
    Search,
    Commands,
    Files,
}

impl HistoryKind {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Commands => "commands",
            Self::Files => "files",
        }
    }
}

pub(crate) struct InputHistory {
    entries: Vec<String>,
    cursor: Option<usize>,
    draft: String,
}

impl InputHistory {
    pub(crate) fn new(entries: Vec<String>) -> Self {
        Self {
            entries,
            cursor: None,
            draft: String::new(),
        }
    }

    fn navigate(&mut self, previous: bool, query: &mut String) -> bool {
        if previous {
            if self.entries.is_empty() {
                return false;
            }
            let index = match self.cursor {
                Some(index) => (index + 1).min(self.entries.len() - 1),
                None => {
                    self.draft.clone_from(query);
                    0
                }
            };
            query.clone_from(&self.entries[index]);
            self.cursor = Some(index);
        } else if let Some(index) = self.cursor {
            if index == 0 {
                query.clone_from(&self.draft);
                self.cursor = None;
            } else {
                query.clone_from(&self.entries[index - 1]);
                self.cursor = Some(index - 1);
            }
        } else {
            return false;
        }
        true
    }

    pub(crate) fn edited(&mut self) {
        self.cursor = None;
        self.draft.clear();
    }

    pub(crate) fn handle_token(
        &mut self,
        token: &str,
        config: &Config,
        query: &mut String,
        allow_start: bool,
    ) -> bool {
        if self.cursor.is_none() && !allow_start {
            return false;
        }
        let previous = config.history_keys["previous"]
            .iter()
            .any(|key| key == token);
        let next = config.history_keys["next"].iter().any(|key| key == token);
        (previous || next) && self.navigate(previous, query)
    }

    /// Consume history keys before TextEdit or picker selection can handle them.
    pub(crate) fn handle(
        &mut self,
        ctx: &egui::Context,
        config: &Config,
        query: &mut String,
    ) -> bool {
        let mut changed = false;
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let Some(token) = input::token(event) else {
                    return true;
                };
                if self.handle_token(&token, config, query, true) {
                    changed = true;
                    false
                } else {
                    true
                }
            });
        });
        changed
    }
}

pub(crate) fn move_cursor_to_end(ctx: &egui::Context, id: egui::Id, query: &str) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(query.chars().count()),
            )));
        state.store(ctx, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_restores_the_draft_and_stops_at_the_oldest_entry() {
        let mut history = InputHistory::new(vec!["new".into(), "old".into()]);
        let mut query = "draft".into();
        assert!(!history.navigate(false, &mut query));
        for (previous, expected) in [
            (true, "new"),
            (true, "old"),
            (true, "old"),
            (false, "new"),
            (false, "draft"),
        ] {
            assert!(history.navigate(previous, &mut query));
            assert_eq!(query, expected);
        }
        assert!(!history.navigate(false, &mut query));
    }

    #[test]
    fn edited_recalled_entries_become_a_new_draft() {
        let mut history = InputHistory::new(vec!["previous".into()]);
        let mut query = String::new();
        history.navigate(true, &mut query);
        query.push_str(" edited");
        history.edited();
        history.navigate(true, &mut query);
        assert_eq!(query, "previous");
        history.navigate(false, &mut query);
        assert_eq!(query, "previous edited");
    }

    #[test]
    fn empty_history_leaves_input_and_navigation_untouched() {
        let mut history = InputHistory::new(vec![]);
        let mut query = "draft".into();
        assert!(!history.navigate(true, &mut query));
        assert!(!history.navigate(false, &mut query));
        assert_eq!(query, "draft");
    }
}
