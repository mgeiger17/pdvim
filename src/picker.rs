use crate::{
    commands::Action,
    config::{Config, Files, expand_home},
    input,
    input_history::{HistoryKind, InputHistory},
    state::{Mark, Recent},
};
use eframe::egui::{self, RichText};
use fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
mod row;
mod scan;
use scan::Scan;

#[derive(Clone)]
pub enum Target {
    Command(Action),
    File(PathBuf),
    Directory(PathBuf),
    Mark(Mark),
    Toc { page: usize, fraction: f32 },
    Highlight { id: i64, page: usize },
}
#[derive(Clone)]
pub struct Row {
    pub label: String,
    pub detail: String,
    pub target: Target,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Commands,
    Explorer,
    Recent,
    Files,
    Marks,
    DeleteMark,
    GotoMark,
    SetMark,
    Toc,
    Highlights,
    DeleteHighlight,
}
impl Kind {
    pub(crate) fn history_kind(self) -> Option<HistoryKind> {
        match self {
            Self::Commands => Some(HistoryKind::Commands),
            Self::Files | Self::Recent | Self::Explorer => Some(HistoryKind::Files),
            _ => None,
        }
    }
}
pub enum Outcome {
    Selected(Target),
    Cancel,
    Parent,
    Character(char),
}

pub struct Picker {
    pub kind: Kind,
    pub title: String,
    pub directory: Option<PathBuf>,
    pub rows: Vec<Row>,
    pub query: String,
    pub scanning: bool,
    pub skipped: usize,
    pub scan_errors: Vec<String>,
    pub scan_directory: Option<PathBuf>,
    selected: usize,
    filtered: Vec<usize>,
    dirty: bool,
    focus: bool,
    scroll_to_selection: bool,
    selection_moved: bool,
    scan: Option<Scan>,
    history: HashMap<PathBuf, i64>,
    pub(crate) input_history: Option<InputHistory>,
}

impl Picker {
    pub fn new(kind: Kind, title: &str, rows: Vec<Row>) -> Self {
        Self {
            kind,
            title: title.into(),
            directory: None,
            rows,
            query: String::new(),
            scanning: false,
            skipped: 0,
            scan_errors: vec![],
            scan_directory: None,
            selected: 0,
            filtered: vec![],
            dirty: true,
            focus: true,
            scroll_to_selection: false,
            selection_moved: false,
            scan: None,
            history: HashMap::new(),
            input_history: None,
        }
    }
    pub fn explorer(path: &Path) -> anyhow::Result<Self> {
        let mut entries = std::fs::read_dir(path)?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let dir = path.is_dir();
                if !dir && !is_pdf(&path) {
                    return None;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    return None;
                }
                Some((
                    !dir,
                    name.to_lowercase(),
                    Row {
                        label: if dir { format!("{name}/") } else { name },
                        detail: String::new(),
                        target: if dir {
                            Target::Directory(path)
                        } else {
                            Target::File(path)
                        },
                    },
                ))
            })
            .collect::<Vec<_>>();
        entries.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        let mut picker = Self::new(
            Kind::Explorer,
            "Open File",
            entries.into_iter().map(|(_, _, row)| row).collect(),
        );
        picker.directory = Some(path.into());
        Ok(picker)
    }
    pub fn files(config: &Files, recent: &[Recent], ctx: egui::Context) -> Self {
        let mut picker = Self::new(Kind::Files, "Find PDF", vec![]);
        picker.history = history_scores(recent);
        picker.directory = Some(expand_home(&config.search_root));
        picker.scanning = true;
        picker.scan = Some(Scan::start(config.clone(), ctx));
        picker
    }
    fn update(&mut self) {
        if let Some(scan) = &self.scan {
            for batch in scan.receiver.try_iter().take(8) {
                self.rows.extend(batch.paths.into_iter().map(|path| {
                    Row {
                        label: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        detail: path.parent().unwrap_or(Path::new("")).display().to_string(),
                        target: Target::File(path),
                    }
                }));
                self.skipped = batch.skipped;
                self.scan_errors = batch.errors;
                self.scan_directory = batch.directory;
                if batch.done {
                    self.scanning = false;
                }
                self.dirty = true;
            }
        }
        if !self.dirty {
            return;
        }
        let selected_row = self.filtered.get(self.selected).copied();
        self.filtered = if self.kind == Kind::DeleteHighlight && !self.query.is_empty() {
            let id = self
                .query
                .parse::<i64>()
                .ok()
                .filter(|_| self.query.bytes().all(|byte| byte.is_ascii_digit()));
            self.rows.iter().enumerate().filter_map(|(index, row)| {
                matches!(row.target, Target::Highlight { id: candidate, .. } if Some(candidate) == id)
                    .then_some(index)
            }).collect()
        } else {
            ranked_with_history(
                &self.rows,
                &self.query,
                &self.history,
                self.kind == Kind::Files,
            )
        };
        if self.selection_moved
            && let Some(row) = selected_row
        {
            self.selected = self
                .filtered
                .iter()
                .position(|&index| index == row)
                .unwrap_or(0);
        }
        self.selected = self.selected.min(self.filtered.len().saturating_sub(1));
        self.dirty = false;
    }
    pub fn show(&mut self, ctx: &egui::Context, config: &Config) -> Option<Outcome> {
        let palette = config.appearance.palette();
        let mut recalled = false;
        self.update();
        let character_mode = matches!(self.kind, Kind::SetMark | Kind::GotoMark | Kind::DeleteMark);
        let events = ctx.input(|i| i.events.clone());
        let mut result = None;
        let mut accept = false;
        for event in &events {
            if let Some(token) = input::token(event) {
                // Check the boundary per event so rapid key presses stay in order.
                if self.input_history.as_mut().is_some_and(|history| {
                    history.handle_token(&token, config, &mut self.query, self.selected == 0)
                }) {
                    recalled = true;
                    self.query_changed();
                    self.update();
                    ctx.input_mut(|i| {
                        i.events
                            .retain(|e| input::token(e).as_ref() != Some(&token))
                    });
                    continue;
                }
                let command = config
                    .picker_keys
                    .iter()
                    .find(|(_, keys)| keys.contains(&token))
                    .map(|(k, _)| k.as_str());
                match command {
                    Some("cancel") => result = Some(Outcome::Cancel),
                    Some("accept") => {
                        // TextEdit must apply text received in this frame before accepting a row.
                        accept = true;
                    }
                    Some("next") => {
                        self.selection_moved = true;
                        self.selected =
                            (self.selected + 1).min(self.filtered.len().saturating_sub(1));
                        self.scroll_to_selection = true;
                    }
                    Some("previous") => {
                        self.selection_moved = true;
                        self.selected = self.selected.saturating_sub(1);
                        self.scroll_to_selection = true;
                    }
                    Some("parent_directory") if self.kind == Kind::Explorer => {
                        result = Some(Outcome::Parent)
                    }
                    _ if character_mode
                        && token.chars().count() == 1
                        && !token.chars().next().unwrap().is_control() =>
                    {
                        result = Some(Outcome::Character(token.chars().next().unwrap()))
                    }
                    _ => {}
                }
                if command.is_some() || character_mode {
                    ctx.input_mut(|i| {
                        i.events
                            .retain(|e| input::token(e).as_ref() != Some(&token))
                    });
                }
            }
        }
        if result.is_some() {
            return result;
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 40.0).clamp(280.0, 900.0);
        let height = (screen.height() * 0.68)
            .clamp(180.0, 580.0)
            .min(screen.height() - 40.0);
        let mut open = true;
        egui::Window::new(&self.title)
            .id(egui::Id::new("pdvim-picker"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -12.0])
            .fixed_size([width, height])
            .resizable(false)
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(dir) = &self.directory {
                    let font = egui::FontId::monospace(config.appearance.font_size - 1.0);
                    let directory = row::fit_path(
                        ui,
                        &display_path(dir, &crate::config::home()),
                        &font,
                        palette.muted,
                        ui.available_width(),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(directory).font(font).color(palette.muted))
                            .truncate(),
                    )
                    .on_hover_text(dir.display().to_string());
                }
                if character_mode {
                    ui.label(match self.kind {
                        Kind::SetMark => "Set mark",
                        Kind::DeleteMark => "Delete mark",
                        _ => "Go to mark",
                    });
                } else {
                    let id = ui.make_persistent_id("picker-query");
                    if recalled {
                        crate::input_history::move_cursor_to_end(ctx, id, &self.query);
                    }
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .id(id)
                            .desired_width(f32::INFINITY)
                            .font(egui::TextStyle::Monospace)
                            .hint_text(if self.kind == Kind::DeleteHighlight {
                                "Highlight ID"
                            } else {
                                "Search"
                            }),
                    );
                    if self.focus {
                        response.request_focus();
                        self.focus = false;
                    }
                    if response.changed() {
                        if let Some(history) = &mut self.input_history {
                            history.edited();
                        }
                        self.query_changed();
                        self.update();
                    }
                }
                ui.separator();
                let count = if self.scanning {
                    format!("{} results  /  scanning", self.filtered.len())
                } else {
                    format!("{} results", self.filtered.len())
                };
                ui.horizontal_wrapped(|ui| {
                    let progress = ui.label(RichText::new(count).small().color(palette.muted));
                    if let Some(directory) = &self.scan_directory {
                        progress.on_hover_text(directory.display().to_string());
                    }
                    if self.skipped > 0 {
                        ui.label(
                            RichText::new(format!("{} unreadable entries", self.skipped)).small(),
                        )
                        .on_hover_text(self.scan_errors.join("\n"));
                    }
                    if self.kind == Kind::Explorer
                        && ui
                            .add_sized(
                                [22.0, 22.0],
                                egui::Button::new(
                                    RichText::new(egui_phosphor::regular::ARROW_UP).size(14.0),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Parent Directory")
                            .clicked()
                    {
                        result = Some(Outcome::Parent);
                    }
                });
                let row_height = row::height(config.appearance.font_size);
                let page_width =
                    row::page_column_width(ui, &self.rows, config.appearance.font_size);
                let available = ui.available_height();
                if self.filtered.is_empty() {
                    ui.allocate_ui(egui::vec2(width, available), |ui| {
                        ui.centered_and_justified(|ui| {
                            ui.label(if self.scanning && self.kind == Kind::Toc {
                                "Loading table of contents..."
                            } else if self.scanning {
                                "Scanning..."
                            } else if self.kind == Kind::Toc {
                                "No embedded table of contents"
                            } else {
                                "No results"
                            });
                        });
                    });
                } else {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let scroll = egui::ScrollArea::vertical()
                        .id_salt("picker-results")
                        .max_height(available)
                        .auto_shrink([false, false]);
                    let scroll = if self.scroll_to_selection {
                        scroll.vertical_scroll_offset(
                            (self.selected as f32 * (row_height + ui.spacing().item_spacing.y)
                                - available * 0.5)
                                .max(0.0),
                        )
                    } else {
                        scroll
                    };
                    scroll.show_rows(ui, row_height, self.filtered.len(), |ui, range| {
                        for rank in range {
                            let row = &self.rows[self.filtered[rank]];
                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), row_height),
                                egui::Sense::click(),
                            );
                            let response =
                                response.on_hover_text(format!("{}\n{}", row.label, row.detail));
                            let selected = rank == self.selected;
                            if selected || response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    0.0,
                                    if selected {
                                        palette.selection
                                    } else {
                                        palette.hover
                                    },
                                );
                            }
                            row::paint(ui, rect, row, config, selected, page_width);
                            if response.clicked() {
                                self.selected = rank;
                                result = Some(Outcome::Selected(row.target.clone()));
                            }
                        }
                    });
                    self.scroll_to_selection = false;
                }
            });
        if !open {
            result = Some(Outcome::Cancel);
        } else if accept
            && result.is_none()
            && let Some(&index) = self.filtered.get(self.selected)
        {
            result = Some(Outcome::Selected(self.rows[index].target.clone()));
        }
        result
    }
    fn query_changed(&mut self) {
        self.dirty = true;
        self.selected = 0;
        self.selection_moved = false;
        self.filtered.clear();
        self.scroll_to_selection = true;
    }
}

pub fn ranked(rows: &[Row], query: &str) -> Vec<usize> {
    ranked_with_history(rows, query, &HashMap::new(), false)
}

fn history_scores(recent: &[Recent]) -> HashMap<PathBuf, i64> {
    recent
        .iter()
        .enumerate()
        .map(|(rank, entry)| {
            // Bounded bonuses favor familiar files without overpowering query relevance.
            let recency = 24 / (rank as i64 + 1);
            let frequency = (entry.visits.saturating_add(1).ilog2() as i64 * 8).min(32);
            (entry.path.clone(), recency + frequency)
        })
        .collect()
}

fn ranked_with_history(
    rows: &[Row],
    query: &str,
    history: &HashMap<PathBuf, i64>,
    alphabetical: bool,
) -> Vec<usize> {
    if query.is_empty() && !alphabetical {
        return (0..rows.len()).collect();
    }
    let matcher = SkimMatcherV2::default().ignore_case();
    let query = query.to_lowercase();
    let terms = query.split_whitespace().collect::<Vec<_>>();
    let mut matches = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let score = match &row.target {
                Target::File(_) | Target::Directory(_) if terms.is_empty() => Some(0),
                Target::File(path) | Target::Directory(path) => {
                    let name = row.label.to_lowercase();
                    let path = path.to_string_lossy().to_lowercase();
                    // File terms are unordered AND filters over names and full paths.
                    terms.iter().try_fold(0_i64, |score, term| {
                        matcher
                            .fuzzy_match(&name, term)
                            .max(matcher.fuzzy_match(&path, term))
                            .map(|value| score + value)
                    })
                }
                _ if query.is_empty() => Some(0),
                _ => matcher.fuzzy_match(
                    &format!("{} {}", row.label, row.detail).to_lowercase(),
                    &query,
                ),
            };
            let bonus = match &row.target {
                Target::File(path) => history.get(path).copied().unwrap_or(0),
                _ => 0,
            };
            score.map(|score| (i, score + bonus))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|(ia, a), (ib, b)| {
        b.cmp(a).then_with(|| {
            if alphabetical {
                (&rows[*ia].label, &rows[*ia].detail).cmp(&(&rows[*ib].label, &rows[*ib].detail))
            } else {
                ia.cmp(ib)
            }
        })
    });
    matches.into_iter().map(|(i, _)| i).collect()
}

fn display_path(path: &Path, home: &Path) -> String {
    if home.is_absolute()
        && let Ok(relative) = path.strip_prefix(home)
    {
        return if relative.as_os_str().is_empty() {
            "~".into()
        } else {
            Path::new("~").join(relative).display().to_string()
        };
    }
    path.display().to_string()
}

pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displayed_paths_abbreviate_only_the_exact_home_directory() {
        let home = Path::new("/Users/reader");
        for (path, expected) in [
            ("/Users/reader", "~"),
            ("/Users/reader/Downloads/srt_pdf", "~/Downloads/srt_pdf"),
            (
                "/Users/reader/OneDrive/Shared Documents",
                "~/OneDrive/Shared Documents",
            ),
            ("/Users/reader2/Downloads", "/Users/reader2/Downloads"),
            ("/Volumes/External/Papers", "/Volumes/External/Papers"),
            ("Downloads", "Downloads"),
            ("", ""),
        ] {
            assert_eq!(display_path(Path::new(path), home), expected);
        }
        assert_eq!(
            display_path(Path::new("./Downloads"), Path::new(".")),
            "./Downloads"
        );
    }

    fn file_row(path: &str) -> Row {
        let path = PathBuf::from(path);
        Row {
            label: path.file_name().unwrap().to_string_lossy().into_owned(),
            detail: path.parent().unwrap().display().to_string(),
            target: Target::File(path),
        }
    }

    #[test]
    fn file_terms_match_folders_and_names_in_any_order_without_case_sensitivity() {
        let rows = [
            "/home/reader/Downloads/research/annual-report.pdf",
            "/home/reader/Documents/research/annual-report.pdf",
            "/home/reader/Downloads/invoices/letter.pdf",
            "/home/reader/Downloads/other/annual-report.pdf",
        ]
        .map(file_row);
        for query in [
            "Downloads research annual",
            "ANNUAL RESEARCH DOWNLOADS",
            " dwnlds\t rsrch\n annl ",
            "Downloads/research annual-report",
        ] {
            assert_eq!(ranked(&rows, query), [0], "query: {query}");
        }
        assert!(ranked(&rows, "Downloads research nonexistent").is_empty());
    }

    #[test]
    fn multi_term_history_boosts_only_matching_files_and_blank_queries_preserve_order() {
        let rows = [
            "/home/reader/Downloads/A/report.pdf",
            "/home/reader/Downloads/B/report.pdf",
            "/home/reader/Documents/C/report.pdf",
        ]
        .map(file_row);
        let history = history_scores(&[
            Recent {
                path: "/home/reader/Documents/C/report.pdf".into(),
                title: "report.pdf".into(),
                visits: 100,
            },
            Recent {
                path: "/home/reader/Downloads/B/report.pdf".into(),
                title: "report.pdf".into(),
                visits: 20,
            },
        ]);
        for query in ["Downloads report", "report downloads", "REPORT DOWNLOADS"] {
            assert_eq!(ranked_with_history(&rows, query, &history, true), [1, 0]);
        }
        for query in ["", "  \t\n"] {
            assert_eq!(ranked(&rows, query), [0, 1, 2]);
            assert_eq!(ranked_with_history(&rows, query, &history, true), [2, 1, 0]);
        }
    }

    #[test]
    fn folder_terms_support_spaces_unicode_and_explorer_targets() {
        let mut row =
            file_row("/home/reader/OneDrive/Shared Documents/\u{00dc}bungen/Linear Algebra.pdf");
        row.detail.clear();
        assert_eq!(
            ranked(&[row], "ONEDRIVE shared documents \u{00fc}BG linear ALG"),
            [0]
        );
        let row = Row {
            label: "Research Notes/".into(),
            detail: String::new(),
            target: Target::Directory("/home/reader/Downloads/Research Notes".into()),
        };
        assert_eq!(ranked(&[row], "downloads notes rsrch"), [0]);
    }

    #[test]
    fn non_file_queries_keep_whole_query_ordering() {
        let rows = [Row {
            label: "Alpha Beta".into(),
            detail: String::new(),
            target: Target::Command(Action::FitWidth),
        }];
        assert_eq!(ranked(&rows, "alpha beta"), [0]);
        assert!(ranked(&rows, "beta alpha").is_empty());
    }

    #[test]
    fn multi_term_queries_can_be_typed_and_confirmed_in_each_file_picker() {
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        let expected = PathBuf::from("/home/reader/Downloads/research/annual-report.pdf");
        for kind in [Kind::Files, Kind::Recent, Kind::Explorer] {
            let ctx = egui::Context::default();
            let rows = [
                "/home/reader/Documents/research/annual-report.pdf",
                "/home/reader/Downloads/research/annual-report.pdf",
            ]
            .map(file_row)
            .to_vec();
            let mut picker = Picker::new(kind, "Files", rows);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                assert!(picker.show(ctx, &config).is_none());
            });
            let _ = ctx.run(egui::RawInput {
                events: vec![
                    egui::Event::Text("Downloads research annual".into()),
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            }, |ctx| {
                assert!(matches!(picker.show(ctx, &config), Some(Outcome::Selected(Target::File(path))) if path == expected));
            });
        }
    }

    #[test]
    fn background_finder_filters_folder_terms_while_discovering_files() {
        let dir = crate::test_support::TestDir::new();
        for folder in [
            "Downloads/research",
            "Documents/research",
            "Downloads/invoices",
        ] {
            std::fs::create_dir_all(dir.0.join(folder)).unwrap();
            std::fs::write(dir.0.join(folder).join("annual-report.pdf"), b"fixture").unwrap();
        }
        let mut config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        config.files.search_root = dir.0.display().to_string();
        config.files.include_paths.clear();
        let mut picker = Picker::files(&config.files, &[], egui::Context::default());
        picker.query = "Downloads research annual".into();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while picker.scanning {
            picker.update();
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(picker.rows.len(), 3);
        assert_eq!(picker.filtered.len(), 1);
        let expected = dir.0.join("Downloads/research/annual-report.pdf");
        assert!(
            matches!(&picker.rows[picker.filtered[0]].target, Target::File(path) if *path == expected)
        );
    }

    #[test]
    fn highlight_deletion_uses_exact_ids_never_fuzzy_numbers_or_text() {
        let mut picker = Picker::new(
            Kind::DeleteHighlight,
            "Delete Highlight",
            [12, 1, 123]
                .map(|id| Row {
                    label: format!("{id}  Chapter 9"),
                    detail: String::new(),
                    target: Target::Highlight { id, page: 0 },
                })
                .to_vec(),
        );
        for (query, expected) in [
            ("", vec![0, 1, 2]),
            ("1", vec![1]),
            ("12", vec![0]),
            ("123", vec![2]),
            ("9", vec![]),
            ("13", vec![]),
            ("Chapter", vec![]),
            ("-1", vec![]),
            ("+1", vec![]),
            ("9999999999999999999999999", vec![]),
        ] {
            picker.query = query.into();
            picker.query_changed();
            picker.update();
            assert_eq!(picker.filtered, expected, "query: {query}");
        }
    }

    #[test]
    fn highlight_id_and_enter_in_same_frame_accept_only_updated_input() {
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        for (query, expected) in [("12", Some(12)), ("9", None)] {
            let ctx = egui::Context::default();
            let mut picker = Picker::new(
                Kind::DeleteHighlight,
                "Delete Highlight",
                [1, 12]
                    .map(|id| Row {
                        label: format!("{id}  Selected text"),
                        detail: String::new(),
                        target: Target::Highlight { id, page: 0 },
                    })
                    .to_vec(),
            );
            picker_keys(&mut picker, &ctx, &config, &[]);
            let mut result = None;
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![
                        egui::Event::Text(query.into()),
                        egui::Event::Key {
                            key: egui::Key::Enter,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| {
                    result = picker.show(ctx, &config);
                },
            );
            assert_eq!(picker.query, query);
            match result {
                Some(Outcome::Selected(Target::Highlight { id, .. })) => {
                    assert_eq!(Some(id), expected)
                }
                None => assert_eq!(expected, None),
                _ => panic!("unexpected deletion outcome"),
            }
        }
    }

    fn history_picker(kind: Kind) -> Picker {
        let rows = ["alpha.pdf", "beta.pdf", "gamma.pdf"]
            .map(|name| Row {
                label: name.into(),
                detail: String::new(),
                target: Target::File(name.into()),
            })
            .to_vec();
        let mut picker = Picker::new(kind, "Test picker", rows);
        picker.input_history = Some(InputHistory::new(vec!["pdf".into(), "alpha".into()]));
        picker
    }

    fn picker_keys(
        picker: &mut Picker,
        ctx: &egui::Context,
        config: &Config,
        keys: &[(egui::Key, egui::Modifiers)],
    ) {
        let events = keys
            .iter()
            .flat_map(|&(key, modifiers)| {
                [true, false].map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
            })
            .collect();
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                assert!(picker.show(ctx, config).is_none());
            },
        );
    }

    #[test]
    fn picker_history_starts_only_above_the_first_result() {
        use egui::{Key::*, Modifiers};
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        for kind in [Kind::Commands, Kind::Recent, Kind::Files, Kind::Explorer] {
            let ctx = egui::Context::default();
            let mut picker = history_picker(kind);
            picker.query = "p".into();
            for (key, selected, query) in [
                (ArrowDown, 1, "p"),
                (ArrowDown, 2, "p"),
                (ArrowUp, 1, "p"),
                (ArrowUp, 0, "p"),
                (ArrowUp, 0, "pdf"),
                (ArrowUp, 0, "alpha"),
                (ArrowDown, 0, "pdf"),
                (ArrowDown, 0, "p"),
                (ArrowDown, 1, "p"),
            ] {
                picker_keys(&mut picker, &ctx, &config, &[(key, Modifiers::NONE)]);
                assert_eq!(picker.selected, selected);
                assert_eq!(picker.query, query);
            }
        }
    }

    #[test]
    fn rapid_picker_keys_check_the_history_boundary_in_event_order() {
        use egui::{Key::*, Modifiers};
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        let ctx = egui::Context::default();
        let mut picker = history_picker(Kind::Recent);
        for (keys, selected, query) in [
            (vec![ArrowDown, ArrowUp], 0, ""),
            (vec![ArrowDown, ArrowDown], 2, ""),
            (vec![ArrowUp, ArrowUp], 0, ""),
            (vec![ArrowUp, ArrowUp], 0, "alpha"),
            (vec![ArrowDown, ArrowDown, ArrowDown], 1, ""),
        ] {
            let keys: Vec<_> = keys.into_iter().map(|key| (key, Modifiers::NONE)).collect();
            picker_keys(&mut picker, &ctx, &config, &keys);
            assert_eq!(picker.selected, selected);
            assert_eq!(picker.query, query);
        }
    }

    #[test]
    fn custom_history_keys_respect_the_boundary_but_active_history_stays_available() {
        use egui::{Key::*, Modifiers};
        let mut config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        config
            .history_keys
            .insert("previous".into(), vec!["<C-g>".into()]);
        let ctx = egui::Context::default();
        let mut picker = history_picker(Kind::Recent);
        for (key, modifiers, selected, query) in [
            (ArrowDown, Modifiers::NONE, 1, ""),
            (G, Modifiers::CTRL, 1, ""),
            (ArrowUp, Modifiers::NONE, 0, ""),
            (ArrowUp, Modifiers::NONE, 0, ""),
            (G, Modifiers::CTRL, 0, "pdf"),
            (N, Modifiers::CTRL, 1, "pdf"),
            (G, Modifiers::CTRL, 0, "alpha"),
            (ArrowDown, Modifiers::NONE, 0, "pdf"),
            (N, Modifiers::CTRL, 1, "pdf"),
            (ArrowDown, Modifiers::NONE, 0, ""),
        ] {
            picker_keys(&mut picker, &ctx, &config, &[(key, modifiers)]);
            assert_eq!(picker.selected, selected);
            assert_eq!(picker.query, query);
        }
    }

    #[test]
    fn empty_results_allow_recall_and_empty_history_keeps_arrow_navigation() {
        use egui::{Key::*, Modifiers};
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        let ctx = egui::Context::default();
        let mut picker = history_picker(Kind::Recent);
        picker.query = "no matching files".into();
        picker_keys(&mut picker, &ctx, &config, &[]);
        assert!(picker.filtered.is_empty());
        picker_keys(&mut picker, &ctx, &config, &[(ArrowUp, Modifiers::NONE)]);
        assert_eq!(picker.query, "pdf");
        assert_eq!(picker.filtered.len(), 3);
        for history in [None, Some(InputHistory::new(vec![]))] {
            picker.input_history = history;
            for (key, selected) in [(ArrowUp, 0), (ArrowDown, 1), (ArrowUp, 0)] {
                picker_keys(&mut picker, &ctx, &config, &[(key, Modifiers::NONE)]);
                assert_eq!(picker.selected, selected);
                assert_eq!(picker.query, "pdf");
            }
        }
    }

    #[test]
    fn fuzzy_file_matching_ignores_case_in_names_paths_and_ranking() {
        let rows = [
            ("Algorithms.pdf", "/home/reader/Downloads"),
            ("ALGEBRA.PDF", "/home/reader/OneDrive/Lectures"),
            ("\u{00dc}bungen.pdf", "/home/reader/\u{00dc}bersicht"),
            ("unrelated.pdf", "/home/reader/Notes"),
        ]
        .map(|(name, directory)| Row {
            label: name.into(),
            detail: directory.into(),
            target: Target::File(Path::new(directory).join(name)),
        });
        let history = history_scores(&[Recent {
            path: "/home/reader/OneDrive/Lectures/ALGEBRA.PDF".into(),
            title: "ALGEBRA.PDF".into(),
            visits: 30,
        }]);
        for (query, expected) in [
            ("AGRTH", vec![0]),
            ("aGrTh", vec![0]),
            ("ODR/LCT", vec![1]),
            ("\u{00dc}BG", vec![2]),
            ("\u{00fc}BG", vec![2]),
            ("\u{00dc}BSCHT", vec![2]),
            ("ZZZZZ", vec![]),
        ] {
            assert_eq!(ranked_with_history(&rows, query, &history, true), expected);
        }
        for alphabetical in [false, true] {
            let lower = ranked_with_history(&rows, "alg", &history, alphabetical);
            assert_eq!(lower.len(), 2);
            for query in ["ALG", "Alg", "aLg"] {
                assert_eq!(
                    ranked_with_history(&rows, query, &history, alphabetical),
                    lower
                );
            }
        }
    }
    #[test]
    fn finder_boosts_recent_and_frequent_files_but_never_includes_nonmatches() {
        let rows = ["algebra.pdf", "algorithms.pdf", "analysis.pdf", "other.pdf"].map(|name| Row {
            label: name.into(),
            detail: String::new(),
            target: Target::File(name.into()),
        });
        let history = history_scores(&[
            Recent {
                path: "analysis.pdf".into(),
                title: "Analysis".into(),
                visits: 1,
            },
            Recent {
                path: "algorithms.pdf".into(),
                title: "Algorithms".into(),
                visits: 32,
            },
        ]);
        assert_eq!(ranked_with_history(&rows, "", &history, true), [1, 2, 0, 3]);
        assert_eq!(ranked_with_history(&rows, "a", &history, true)[0], 1);
        assert_eq!(ranked_with_history(&rows, "agrth", &history, true), [1]);
        assert_eq!(ranked_with_history(&rows, "algebra", &history, true), [0]);
        assert_eq!(ranked_with_history(&rows, "other", &history, true), [3]);
        assert!(ranked_with_history(&rows, "zzzzz", &history, true).is_empty());
    }

    #[test]
    fn streaming_results_keep_the_manually_selected_file() {
        let row = |name: &str| Row {
            label: name.into(),
            detail: String::new(),
            target: Target::File(name.into()),
        };
        let mut picker = Picker::new(Kind::Files, "Find PDF", vec![row("b.pdf"), row("c.pdf")]);
        picker.update();
        picker.selected = 1;
        picker.selection_moved = true;
        picker.rows.push(row("a.pdf"));
        picker.dirty = true;
        picker.update();
        assert_eq!(picker.rows[picker.filtered[picker.selected]].label, "c.pdf");
    }

    #[test]
    fn background_finder_applies_history_only_to_discovered_paths() {
        let dir = crate::test_support::TestDir::new();
        for name in ["alpha.pdf", "frequent.pdf"] {
            std::fs::write(dir.0.join(name), b"fixture").unwrap();
        }
        let mut config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        config.files.search_root = dir.0.display().to_string();
        config.files.include_paths.clear();
        let history = ["missing.pdf", "frequent.pdf"].map(|name| Recent {
            path: dir.0.join(name),
            title: name.into(),
            visits: 10,
        });
        let mut picker = Picker::files(&config.files, &history, egui::Context::default());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while picker.scanning {
            picker.update();
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(picker.rows.len(), 2);
        assert_eq!(picker.rows[picker.filtered[0]].label, "frequent.pdf");
        picker.query = "aa".into();
        picker.dirty = true;
        picker.update();
        assert_eq!(picker.filtered.len(), 1);
        assert_eq!(picker.rows[picker.filtered[0]].label, "alpha.pdf");
    }
    #[test]
    fn fuzzy_results_keep_recency_when_empty() {
        let rows = vec![
            Row {
                label: "Algebra.pdf".into(),
                detail: "".into(),
                target: Target::File("a".into()),
            },
            Row {
                label: "Algorithms.pdf".into(),
                detail: "".into(),
                target: Target::File("b".into()),
            },
        ];
        assert_eq!(ranked(&rows, ""), vec![0, 1]);
        assert_eq!(ranked(&rows, "agrth"), vec![1]);
        assert!(ranked(&rows, "zzzz").is_empty());
    }

    #[test]
    fn discovery_respects_hidden_and_excluded_directories() {
        let dir = crate::test_support::TestDir::new();
        std::fs::create_dir_all(dir.0.join("node_modules")).unwrap();
        std::fs::create_dir_all(dir.0.join("papers")).unwrap();
        for path in [
            "paper.PDF",
            ".hidden.pdf",
            "notes.txt",
            "node_modules/vendor.pdf",
            "papers/nested.pdf",
        ] {
            std::fs::write(dir.0.join(path), b"").unwrap();
        }
        let config = Files {
            search_root: dir.0.display().to_string(),
            include_paths: vec![],
            exclude_paths: vec![],
            include_hidden: false,
            skip_sensitive_dirs: true,
            exclude_dirs: vec!["node_modules".into()],
        };
        let scan = Scan::start(config, egui::Context::default());
        let mut paths = Vec::new();
        loop {
            let batch = scan
                .receiver
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            paths.extend(batch.paths);
            if batch.done {
                break;
            }
        }
        paths.sort();
        assert_eq!(
            paths,
            vec![dir.0.join("paper.PDF"), dir.0.join("papers/nested.pdf")]
        );
    }

    #[test]
    fn explorer_hides_dot_entries_and_keeps_parent_navigation() {
        let dir = crate::test_support::TestDir::new();
        for name in ["papers", ".private"] {
            std::fs::create_dir(dir.0.join(name)).unwrap();
        }
        for name in ["visible.pdf", ".hidden.pdf", "notes.txt"] {
            std::fs::write(dir.0.join(name), b"").unwrap();
        }
        let picker = Picker::explorer(&dir.0).unwrap();
        assert_eq!(
            picker
                .rows
                .iter()
                .map(|r| r.label.as_str())
                .collect::<Vec<_>>(),
            ["papers/", "visible.pdf"]
        );
        let mut child = Picker::explorer(&dir.0.join("papers")).unwrap();
        assert_eq!(
            child.directory.as_deref().unwrap().parent(),
            Some(dir.0.as_path())
        );
        let ctx = egui::Context::default();
        let config: Config = toml::from_str(crate::config::DEFAULT_CONFIG).unwrap();
        let mut outcome = None;
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::ArrowUp,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::ALT,
                }],
                ..Default::default()
            },
            |ctx| outcome = child.show(ctx, &config),
        );
        assert!(matches!(outcome, Some(Outcome::Parent)));
    }
}
