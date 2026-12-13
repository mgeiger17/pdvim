mod highlights;
mod reload;
#[cfg(test)]
mod tests;
mod view;

use crate::{
    commands::Action,
    config::{self, Config},
    geometry::{self, Layout, PageSize, Position},
    input::{self, Bindings, Sequence},
    input_history::{HistoryKind, InputHistory},
    pdf::{Glyph, Link, Match, RenderKey, Request, Response, TocEntry, Worker},
    picker::{Kind, Outcome, Picker, Row, Target},
    state::{Highlight, HighlightSpan, Mark, Store},
};
use eframe::egui::{self, Color32, Event, Key, Pos2, Rect, Vec2, pos2, vec2};
use egui_phosphor::regular as icons;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Launch {
    pub config: PathBuf,
    pub data: PathBuf,
    pub pdfium: Option<PathBuf>,
    pub file: Option<PathBuf>,
    pub find: bool,
    pub screenshot: Option<PathBuf>,
}
struct CachedPage {
    texture: egui::TextureHandle,
    bytes: usize,
    touched: u64,
}
struct Held {
    key: Key,
    action: Action,
    started: f64,
}
#[derive(Clone, Copy)]
struct FitMode {
    width: bool,
    factor: f32,
    center_horizontally: bool,
}
struct SearchBar {
    query: String,
    direction: i32,
    focus: bool,
    history: InputHistory,
}
struct PagePrompt {
    query: String,
    focus: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct TextPoint {
    page: usize,
    index: usize,
}

pub struct Pdvim {
    config: Config,
    launch: Launch,
    store: Store,
    worker: Worker,
    bindings: Bindings,
    sequence: Sequence,
    held: Option<Held>,
    path: Option<PathBuf>,
    previous: Option<PathBuf>,
    opening_from: Option<PathBuf>,
    title: String,
    doc_id: u64,
    next_doc_id: u64,
    reload: reload::Reload,
    loading: bool,
    load_timer: Option<crate::diagnostics::LoadTimer>,
    sizes: Vec<PageSize>,
    toc: Vec<TocEntry>,
    zoom: f32,
    rotation: u8,
    scroll: Vec2,
    viewport: Rect,
    restore: Option<Position>,
    initial_fit: bool,
    fit_mode: Option<FitMode>,
    textures: HashMap<RenderKey, CachedPage>,
    requested: HashSet<RenderKey>,
    failed_renders: HashSet<RenderKey>,
    text: HashMap<usize, Vec<Glyph>>,
    text_requested: HashSet<usize>,
    links: HashMap<usize, Vec<Link>>,
    links_requested: HashSet<usize>,
    selection: Option<(TextPoint, TextPoint)>,
    highlights: Vec<Highlight>,
    highlight_rects: HashMap<usize, Vec<Rect>>,
    picker: Option<Picker>,
    search_bar: Option<SearchBar>,
    page_prompt: Option<PagePrompt>,
    search_query: String,
    search_direction: i32,
    search_serial: u64,
    searching: bool,
    search_jump_on_completion: bool,
    matches: Vec<Match>,
    current_match: Option<usize>,
    message: Option<(String, Instant)>,
    browser_result: Option<std::sync::mpsc::Receiver<std::io::Result<()>>>,
    editor_result: Option<std::sync::mpsc::Receiver<std::io::Result<()>>>,
    file_requests: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    frame: u64,
    last_save: Instant,
    last_motion: Instant,
    observed_view: (Vec2, f32, u8),
    screenshot_requested: bool,
    started: Instant,
}

impl Pdvim {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        store: Store,
        launch: Launch,
    ) -> Self {
        Self::create(cc.egui_ctx.clone(), config, store, launch)
    }
    pub fn create(ctx: egui::Context, config: Config, store: Store, launch: Launch) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("phosphor".into());
        ctx.set_fonts(fonts);
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        ctx.set_style(style);
        config.appearance.apply_style(&ctx);
        let worker = Worker::start(
            launch.pdfium.clone(),
            ctx.clone(),
            config.rendering.lcd_text,
        );
        let bindings = Bindings::for_platform(&config.keys, cfg!(target_os = "macos"))
            .expect("validated key bindings");
        let mut app = Self {
            config,
            launch,
            store,
            worker,
            bindings,
            sequence: Sequence::default(),
            held: None,
            path: None,
            previous: None,
            opening_from: None,
            title: "Pdvim".into(),
            doc_id: 0,
            next_doc_id: 0,
            reload: reload::Reload::default(),
            loading: false,
            load_timer: None,
            sizes: vec![],
            toc: vec![],
            zoom: 1.0,
            rotation: 0,
            scroll: Vec2::ZERO,
            viewport: Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 780.0)),
            restore: None,
            initial_fit: false,
            fit_mode: None,
            textures: HashMap::new(),
            requested: HashSet::new(),
            failed_renders: HashSet::new(),
            text: HashMap::new(),
            text_requested: HashSet::new(),
            links: HashMap::new(),
            links_requested: HashSet::new(),
            selection: None,
            highlights: vec![],
            highlight_rects: HashMap::new(),
            picker: None,
            search_bar: None,
            page_prompt: None,
            search_query: String::new(),
            search_direction: 1,
            search_serial: 0,
            searching: false,
            search_jump_on_completion: true,
            matches: vec![],
            current_match: None,
            message: None,
            browser_result: None,
            editor_result: None,
            file_requests: None,
            frame: 0,
            last_save: Instant::now(),
            last_motion: Instant::now(),
            observed_view: (Vec2::ZERO, 1.0, 0),
            screenshot_requested: false,
            started: Instant::now(),
        };
        if let Some(file) = app.launch.file.clone() {
            app.open(file, None, &ctx);
        } else {
            app.find_pdf(&ctx);
        }
        app
    }

    /// Attach native document-open events, including any queued during startup.
    pub fn set_file_requests(
        &mut self,
        receiver: std::sync::mpsc::Receiver<Vec<PathBuf>>,
        ctx: &egui::Context,
    ) {
        self.file_requests = Some(receiver);
        self.receive_file_requests(ctx);
    }

    fn receive_file_requests(&mut self, ctx: &egui::Context) {
        loop {
            let Some(files) = self.file_requests.as_ref().and_then(|r| r.try_recv().ok()) else {
                break;
            };
            let mut files = files.into_iter();
            if let Some(path) = files.next() {
                self.open(path, None, ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            for path in files {
                self.new_window(Some(&path));
            }
        }
    }

    fn new_window(&mut self, file: Option<&Path>) {
        match std::env::current_exe().and_then(|exe| {
            let mut command = Command::new(exe);
            command
                .arg("--config")
                .arg(&self.launch.config)
                .arg("--data-dir")
                .arg(&self.launch.data);
            if let Some(path) = &self.launch.pdfium {
                command.arg("--pdfium").arg(path);
            }
            if let Some(path) = file {
                command.arg(path);
            } else {
                command.arg("--find");
            }
            command.spawn()
        }) {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(error) => self.notify(format!("Cannot open window: {error}")),
        }
    }

    fn notify(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Instant::now()));
    }
    fn layout(&self) -> Layout {
        if self.config.appearance.double_page {
            return Layout::double_pages(
                &self.sizes,
                self.zoom,
                self.config.appearance.page_gap,
                self.viewport.width(),
            );
        }
        Layout::new(
            &self.sizes,
            self.zoom,
            self.rotation,
            self.config.appearance.page_gap,
            self.viewport.width(),
        )
    }
    fn page_rotation(&self, page: usize) -> u8 {
        if self.config.appearance.double_page {
            self.sizes
                .get(page)
                .map_or(0, |size| size.portrait_rotation())
        } else {
            self.rotation
        }
    }
    fn toggle_double_page(&mut self) {
        let layout = self.layout();
        let page = layout.page_at_horizontal_center(
            layout.most_visible(self.scroll.y, self.viewport.height()),
            self.scroll.x + self.viewport.width() * 0.5,
        );
        self.config.appearance.double_page = !self.config.appearance.double_page;
        self.rotation = 0;
        if let Some(position) = &mut self.restore {
            position.rotation = 0;
        }
        self.scroll = vec2(0.0, self.layout().offset(page, 0.0));
        self.fit_page(true, true, page);
    }
    fn jump_page(&mut self, page: usize, fraction: f32) {
        if let Some(rect) = self.layout().pages.get(page) {
            self.scroll.y = rect.top() + fraction * rect.height();
            if self.config.appearance.double_page {
                self.scroll.x = (rect.center().x - self.viewport.width() * 0.5).max(0.0);
            }
        }
    }
    fn position(&self) -> Position {
        let layout = self.layout();
        let (page, fraction) = layout.position(self.scroll.y);
        let active =
            layout.page_at_horizontal_center(page, self.scroll.x + self.viewport.width() * 0.5);
        let (page, fraction) = if active != page {
            (
                active,
                ((self.scroll.y - layout.pages[active].top()) / layout.pages[active].height())
                    .clamp(0.0, 1.0),
            )
        } else {
            (page, fraction)
        };
        Position {
            page,
            fraction,
            horizontal: self.scroll.x,
            zoom: self.zoom,
            rotation: self.rotation,
        }
    }
    fn save(&mut self) {
        if !self.sizes.is_empty()
            && !self.loading
            && let Some(path) = &self.path
            && let Err(e) = self.store.save_position(path, self.position())
        {
            self.notify(format!("Cannot save reading position: {e}"));
        }
        self.last_save = Instant::now();
    }
    fn autosave(&mut self, ctx: &egui::Context) {
        let view = (self.scroll, self.zoom, self.rotation);
        if view != self.observed_view
            || self.held.is_some()
            || ctx
                .input(|input| input.pointer.any_down() || input.smooth_scroll_delta != Vec2::ZERO)
        {
            self.last_motion = Instant::now();
            self.observed_view = view;
        }
        if self.last_save.elapsed() > Duration::from_secs(2) {
            let delay = Duration::from_millis(250).saturating_sub(self.last_motion.elapsed());
            if delay.is_zero() {
                self.save();
            } else {
                ctx.request_repaint_after(delay);
            }
        }
    }
    fn open(&mut self, path: PathBuf, position: Option<Position>, ctx: &egui::Context) {
        let timer = crate::diagnostics::LoadTimer::new("open");
        let path = match std::fs::canonicalize(&path) {
            Ok(p) => p,
            Err(e) => {
                self.notify(format!("{}: {e}", path.display()));
                return;
            }
        };
        timer.mark("path resolved");
        if self.path.as_ref() == Some(&path) && !self.sizes.is_empty() {
            self.refresh_highlights();
            if let Some(p) = position {
                self.restore = Some(p);
            }
            self.picker = None;
            return;
        }
        self.save();
        timer.mark("previous position saved");
        self.restore = position.or_else(|| self.store.position(&path).ok().flatten());
        timer.mark("reading position loaded");
        self.initial_fit = self.restore.is_none();
        if !self.sizes.is_empty() {
            self.opening_from = self.path.clone();
        }
        self.path = Some(path.clone());
        self.title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.next_doc_id += 1;
        self.doc_id = self.next_doc_id;
        self.watch_file(&path, ctx);
        timer.mark("file watcher started");
        self.worker.document.store(self.doc_id, Ordering::Relaxed);
        self.search_serial += 1;
        self.worker
            .search
            .store(self.search_serial, Ordering::Relaxed);
        self.sizes.clear();
        self.toc.clear();
        self.clear_page_data();
        self.refresh_highlights();
        self.matches.clear();
        self.current_match = None;
        self.searching = false;
        self.search_query.clear();
        self.search_bar = None;
        self.page_prompt = None;
        self.picker = None;
        self.held = None;
        self.rotation = 0;
        self.zoom = 1.0;
        self.scroll = Vec2::ZERO;
        self.loading = true;
        self.load_timer = Some(timer);
        self.fit_mode = None;
        if self
            .worker
            .sender
            .send(Request::Open {
                id: self.doc_id,
                path,
            })
            .is_err()
        {
            self.loading = false;
            self.notify("PDF worker unavailable. Check the PDFium installation.");
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{} - Pdvim",
            self.title
        )));
    }
    fn receive(&mut self, ctx: &egui::Context) {
        if ctx.current_pass_index() != 0 {
            return;
        }
        self.receive_file_requests(ctx);
        if let Some(receiver) = &self.editor_result {
            use std::sync::mpsc::TryRecvError;
            match receiver.try_recv() {
                Ok(result) => {
                    self.editor_result = None;
                    match result {
                        Ok(()) => self.notify("Opened config in editor"),
                        Err(error) => self.notify(format!("Cannot open config editor: {error}")),
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.editor_result = None;
                    self.notify("Editor launcher stopped unexpectedly");
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(receiver) = &self.browser_result {
            use std::sync::mpsc::TryRecvError;
            match receiver.try_recv() {
                Ok(result) => {
                    self.browser_result = None;
                    match result {
                        Ok(()) => self.notify("Opened PDF in browser"),
                        Err(error) => self.notify(format!("Cannot open browser: {error}")),
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.browser_result = None;
                    self.notify("Browser launcher stopped unexpectedly");
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        while let Ok(response) = self.worker.receiver.try_recv() {
            match response {
                Response::Reloaded {
                    id,
                    next_id,
                    metadata,
                } if id == self.doc_id && self.reload.pending == Some(next_id) => {
                    self.finish_reload(next_id, metadata, ctx);
                }
                Response::ReloadFailed {
                    id,
                    next_id,
                    message,
                } if id == self.doc_id && self.reload.pending == Some(next_id) => {
                    self.reload_failed(message, ctx);
                }
                Response::Opened { id, metadata } if id == self.doc_id => {
                    if let Some(timer) = &self.load_timer {
                        timer.mark("document ready in UI");
                    }
                    self.sizes = metadata.sizes;
                    self.toc = metadata.toc;
                    self.loading = false;
                    if self.picker.as_ref().is_some_and(|p| p.kind == Kind::Toc) {
                        self.act(Action::TableOfContents, ctx);
                    }
                    if let Some(previous) = self
                        .opening_from
                        .take()
                        .filter(|p| Some(p) != self.path.as_ref())
                    {
                        self.previous = Some(previous);
                    }
                    if let Some(path) = &self.path
                        && let Err(e) = self.store.visit(path, &self.title)
                    {
                        self.notify(format!("Cannot save history: {e}"));
                    }
                    if let Some(timer) = &self.load_timer {
                        timer.mark("history updated");
                    }
                }
                Response::RenderSkipped(key) if key.document == self.doc_id => {
                    self.requested.remove(&key);
                }
                Response::Image { key, image } if key.document == self.doc_id => {
                    self.requested.remove(&key);
                    let bytes = image.pixels.len() * std::mem::size_of::<Color32>();
                    let texture = ctx.load_texture(
                        format!(
                            "pdf-{}-{}-{}x{}",
                            key.document, key.page, key.width, key.height
                        ),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.textures.insert(
                        key,
                        CachedPage {
                            texture,
                            bytes,
                            touched: self.frame,
                        },
                    );
                    // Upload at most one page per frame; a burst of completed
                    // high-resolution rasters must not stall continuous scrolling.
                    ctx.request_repaint();
                    break;
                }
                Response::Links { id, page, links } if id == self.doc_id => {
                    self.links_requested.remove(&page);
                    self.links.insert(page, links);
                }
                Response::Text { id, page, glyphs } if id == self.doc_id => {
                    self.text_requested.remove(&page);
                    self.text.insert(page, glyphs);
                    self.update_highlight_page(page);
                }
                Response::Matches {
                    id,
                    serial,
                    matches,
                    done,
                } if id == self.doc_id && serial == self.search_serial => {
                    self.matches.extend(matches);
                    if done {
                        self.searching = false;
                        if self.search_jump_on_completion {
                            self.jump_match(false);
                        }
                    }
                }
                Response::Error {
                    id,
                    message,
                    render,
                } if id == self.doc_id || id == 0 => {
                    if let Some(key) = render {
                        self.requested.remove(&key);
                        self.failed_renders.insert(key);
                    }
                    if self.sizes.is_empty() {
                        self.loading = false;
                    }
                    self.notify(message);
                }
                _ => {}
            }
        }
        self.poll_reload(ctx);
    }
    fn find_pdf(&mut self, ctx: &egui::Context) {
        let recent = match self.store.recent() {
            Ok(recent) => recent,
            Err(error) => {
                self.notify(format!("Cannot read history: {error}"));
                vec![]
            }
        };
        self.picker = Some(Picker::files(&self.config.files, &recent, ctx.clone()));
    }

    fn set_zoom(&mut self, zoom: f32) {
        if self.sizes.is_empty() {
            return;
        }
        self.fit_mode = None;
        let Position { page, fraction, .. } = self.position();
        let ratio = zoom.clamp(0.1, 8.0) / self.zoom;
        self.zoom = zoom.clamp(0.1, 8.0);
        self.scroll.x *= ratio;
        self.scroll.y = self.layout().offset(page, fraction);
    }
    fn fit(&mut self, width: bool, align: bool) {
        if self.sizes.is_empty() {
            return;
        }
        let page = self
            .layout()
            .most_visible(self.scroll.y, self.viewport.height());
        self.fit_page(width, align, page);
    }
    fn fit_page(&mut self, width: bool, align: bool, page: usize) {
        self.fit_page_with(
            FitMode {
                width,
                factor: 1.0,
                center_horizontally: false,
            },
            align,
            page,
        );
    }
    fn fit_initial(&mut self) {
        self.fit_page_with(
            FitMode {
                width: self.config.appearance.initial_fit == config::InitialFit::Width,
                factor: self.config.appearance.initial_fit_percent / 100.0,
                center_horizontally: true,
            },
            true,
            0,
        );
    }
    fn fit_page_with(&mut self, mode: FitMode, align: bool, page: usize) {
        if self.sizes.is_empty() {
            return;
        }
        let page = page.min(self.sizes.len() - 1);
        let page = if self.config.appearance.double_page {
            page / 2 * 2
        } else {
            page
        };
        let end = if self.config.appearance.double_page {
            (page + 2).min(self.sizes.len())
        } else {
            page + 1
        };
        let size = (page..end)
            .map(|index| self.sizes[index].rotated(self.page_rotation(index)))
            .fold(Vec2::ZERO, |size, next| {
                vec2(size.x + next.x, size.y.max(next.y))
            });
        let gutter = self.config.appearance.page_gap * (end - page - 1) as f32;
        let zoom = if mode.width {
            (self.viewport.width() - gutter).max(1.0) / size.x
        } else {
            self.viewport.height() / size.y
        };
        self.set_zoom(zoom * mode.factor);
        self.fit_mode = Some(mode);
        self.scroll.x = if mode.center_horizontally {
            self.layout().spread(page).map_or(0.0, |spread| {
                (spread.width() - self.viewport.width()).max(0.0) * 0.5
            })
        } else {
            0.0
        };
        if align {
            self.scroll.y = self.layout().offset(page, 0.0);
        }
    }
    fn cancel_search(&mut self) {
        self.search_serial += 1;
        self.worker
            .search
            .store(self.search_serial, Ordering::Relaxed);
        self.search_bar = None;
        self.search_query.clear();
        self.matches.clear();
        self.current_match = None;
        self.searching = false;
        self.search_jump_on_completion = false;
    }
    fn start_search(&mut self, query: String, direction: i32) {
        if self.sizes.is_empty() {
            return;
        }
        let query = if query.is_empty() {
            self.search_query.clone()
        } else {
            query
        };
        if query.is_empty() {
            return;
        }
        self.search_query = query.clone();
        self.search_direction = direction;
        self.search_serial += 1;
        self.worker
            .search
            .store(self.search_serial, Ordering::Relaxed);
        self.matches.clear();
        self.current_match = None;
        self.searching = true;
        self.search_jump_on_completion = true;
        let _ = self.worker.sender.send(Request::Search {
            id: self.doc_id,
            serial: self.search_serial,
            query,
        });
    }
    fn input_history(&mut self, kind: HistoryKind) -> InputHistory {
        match self.store.input_history(kind) {
            Ok(entries) => InputHistory::new(entries),
            Err(error) => {
                self.notify(format!("Cannot load input history: {error}"));
                InputHistory::new(vec![])
            }
        }
    }
    fn remember_input(&mut self, kind: HistoryKind, entry: &str) {
        if let Err(error) = self.store.remember_input(kind, entry) {
            self.notify(format!("Cannot save input history: {error}"));
        }
    }
    fn jump_match(&mut self, opposite: bool) {
        if self.searching {
            self.notify("Search in progress");
            return;
        }
        if self.matches.is_empty() {
            self.notify("No matches");
            return;
        }
        let direction = self.search_direction * if opposite { -1 } else { 1 };
        let len = self.matches.len();
        let index = if let Some(current) = self.current_match {
            if direction > 0 {
                (current + 1) % len
            } else {
                (current + len - 1) % len
            }
        } else {
            let layout = self.layout();
            let (page, fraction) = layout.position(self.scroll.y);
            let after = |m: &Match| {
                m.page > page
                    || (m.page == page
                        && m.rects.first().is_some_and(|r| {
                            geometry::rotate(r.min, self.page_rotation(m.page)).y >= fraction
                        }))
            };
            if direction > 0 {
                self.matches.iter().position(after).unwrap_or(0)
            } else {
                self.matches
                    .iter()
                    .rposition(|m| !after(m))
                    .unwrap_or(len - 1)
            }
        };
        self.current_match = Some(index);
        let found = &self.matches[index];
        let layout = self.layout();
        if let Some(page) = layout.pages.get(found.page) {
            let normalized = found
                .rects
                .first()
                .copied()
                .unwrap_or(Rect::from_min_max(Pos2::ZERO, pos2(1.0, 0.0)));
            let rect = geometry::screen_rect(normalized, *page, self.page_rotation(found.page));
            self.scroll.y = (rect.top() - self.viewport.height() * 0.25).max(0.0);
            self.scroll.x = (rect.center().x - self.viewport.width() * 0.5).max(0.0);
        }
    }
    fn marks(&mut self, kind: Kind) {
        match self.store.marks() {
            Ok(marks) => {
                let rows = marks
                    .into_iter()
                    .map(|b| Row {
                        label: format!("{}  {}", b.key, b.title),
                        detail: format!("page {}  {}", b.position.page + 1, b.path.display()),
                        target: Target::Mark(b),
                    })
                    .collect();
                let title = match kind {
                    Kind::DeleteMark => "Delete Mark",
                    Kind::SetMark => "Set Mark",
                    Kind::GotoMark => "Go to Mark",
                    _ => "Marks",
                };
                self.picker = Some(Picker::new(kind, title, rows));
            }
            Err(e) => self.notify(format!("Cannot load marks: {e}")),
        }
    }
    fn mark_character(&mut self, key: char, kind: Kind, ctx: &egui::Context) {
        if key.is_whitespace() || key.is_control() {
            return;
        }
        if kind == Kind::SetMark {
            if let Some(path) = &self.path
                && !self.sizes.is_empty()
            {
                let b = Mark {
                    key,
                    path: path.clone(),
                    title: self.title.clone(),
                    position: self.position(),
                };
                match self.store.set_mark(&b) {
                    Ok(()) => self.notify(format!("Mark {key} set")),
                    Err(e) => self.notify(format!("Cannot save mark: {e}")),
                }
            }
            self.picker = None;
        } else if kind == Kind::DeleteMark {
            match self.store.delete_mark(key) {
                Ok(true) => {
                    self.notify(format!("Mark {key} deleted"));
                    self.picker = None;
                }
                Ok(false) => self.notify(format!("No mark {key}")),
                Err(e) => self.notify(format!("Cannot delete mark: {e}")),
            }
        } else {
            match self.store.marks() {
                Ok(marks) => {
                    if let Some(b) = marks.into_iter().find(|b| b.key == key) {
                        self.open(b.path, Some(b.position), ctx);
                    } else {
                        self.notify(format!("No mark {key}"));
                    }
                }
                Err(e) => self.notify(format!("Cannot load mark: {e}")),
            }
        }
    }
    fn act(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::ScrollLeft => self.scroll.x -= self.config.navigation.step,
            Action::ScrollRight => self.scroll.x += self.config.navigation.step,
            Action::ScrollUp => self.scroll.y -= self.config.navigation.step,
            Action::ScrollDown => self.scroll.y += self.config.navigation.step,
            Action::NextPage => self.scroll.y = self.layout().relative_page(self.scroll.y, 1),
            Action::PreviousPage => self.scroll.y = self.layout().relative_page(self.scroll.y, -1),
            Action::GoToPage => {
                if self.sizes.is_empty() {
                    self.notify("No PDF open");
                } else {
                    self.page_prompt = Some(PagePrompt {
                        query: String::new(),
                        focus: true,
                    });
                }
            }
            Action::FirstPage => self.scroll.y = 0.0,
            Action::LastPage => {
                self.scroll.y = (self.layout().height - self.viewport.height()).max(0.0)
            }
            Action::ZoomIn => self.set_zoom(self.zoom * self.config.navigation.zoom_factor),
            Action::ZoomOut => self.set_zoom(self.zoom / self.config.navigation.zoom_factor),
            Action::FitWidth => self.fit(true, true),
            Action::FitHeight => self.fit(false, true),
            Action::AlignPage => self.fit(false, true),
            Action::ToggleDoublePage => self.toggle_double_page(),
            Action::RotateClockwise | Action::RotateCounterclockwise => {
                if self.config.appearance.double_page {
                    self.notify("Rotation is disabled in double page view");
                    return;
                }
                let (page, fraction) = self.layout().position(self.scroll.y);
                self.rotation = (self.rotation
                    + if action == Action::RotateClockwise {
                        1
                    } else {
                        3
                    })
                    % 4;
                self.scroll.y = self.layout().offset(page, fraction);
                self.scroll.x = 0.0;
            }
            Action::SearchForward | Action::SearchBackward => {
                if !self.sizes.is_empty() {
                    self.search_bar = Some(SearchBar {
                        query: String::new(),
                        direction: if action == Action::SearchForward {
                            1
                        } else {
                            -1
                        },
                        focus: true,
                        history: self.input_history(HistoryKind::Search),
                    });
                }
            }
            Action::NextMatch => self.jump_match(false),
            Action::PreviousMatch => self.jump_match(true),
            Action::CopySelection => self.copy(ctx),
            Action::HighlightSelection => self.highlight_selection(),
            Action::ListHighlights => self.show_highlights(false),
            Action::DeleteHighlight => self.show_highlights(true),
            Action::CopyFilePath => {
                if let Some(path) = &self.path {
                    if let Some(path) = path.to_str() {
                        ctx.copy_text(path.to_owned());
                        self.notify("Copied absolute file path");
                    } else {
                        self.notify("File path cannot be represented as clipboard text");
                    }
                } else {
                    self.notify("No PDF open");
                }
            }
            Action::ToggleToolbar => {
                self.config.appearance.show_toolbar = !self.config.appearance.show_toolbar;
            }
            Action::ToggleTheme
            | Action::UseDarkTheme
            | Action::UseLightTheme
            | Action::UseCustomTheme => {
                use crate::theme::Theme;
                self.config.appearance.theme = match action {
                    Action::UseDarkTheme => Theme::Dark,
                    Action::UseLightTheme => Theme::Light,
                    Action::UseCustomTheme => Theme::Custom,
                    _ if self.config.appearance.palette().dark => Theme::Light,
                    _ => Theme::Dark,
                };
                self.config.appearance.apply_style(ctx);
            }
            Action::CommandPalette => {
                let rows = Action::ALL
                    .iter()
                    .map(|&a| Row {
                        label: a.title().into(),
                        detail: self.config.shortcuts(a),
                        target: Target::Command(a),
                    })
                    .collect();
                self.picker = Some(Picker::new(Kind::Commands, "Commands", rows));
            }
            Action::EditConfig => {
                if self.editor_result.is_some() {
                    self.notify("Editor launch in progress");
                } else {
                    match crate::editor::open(&self.launch.config, ctx.clone()) {
                        Ok(receiver) => self.editor_result = Some(receiver),
                        Err(error) => self.notify(format!("Cannot open config editor: {error:#}")),
                    }
                }
            }
            Action::OpenFile => {
                let dir = self
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(config::home);
                match Picker::explorer(&dir) {
                    Ok(p) => self.picker = Some(p),
                    Err(e) => self.notify(format!("{e}")),
                }
            }
            Action::RecentFiles => match self.store.recent() {
                Ok(recent) => {
                    self.picker = Some(Picker::new(
                        Kind::Recent,
                        "Recent Files",
                        recent
                            .into_iter()
                            .map(|r| Row {
                                label: r.title,
                                detail: r.path.display().to_string(),
                                target: Target::File(r.path),
                            })
                            .collect(),
                    ))
                }
                Err(e) => self.notify(format!("Cannot load history: {e}")),
            },
            Action::FindPdf => self.find_pdf(ctx),
            Action::OpenInBrowser => {
                if self.browser_result.is_some() {
                    self.notify("Browser launch in progress");
                } else if let Some(path) = &self.path {
                    match crate::browser::open(path, ctx.clone()) {
                        Ok(receiver) => self.browser_result = Some(receiver),
                        Err(error) => self.notify(format!("Cannot open browser: {error:#}")),
                    }
                } else {
                    self.notify("No PDF open");
                }
            }
            Action::NewWindow => self.new_window(None),
            Action::PreviousFile => {
                let path = self.previous.clone().or_else(|| {
                    self.store
                        .recent()
                        .ok()?
                        .into_iter()
                        .find(|r| Some(&r.path) != self.path.as_ref())
                        .map(|r| r.path)
                });
                if let Some(path) = path {
                    self.open(path, None, ctx);
                } else {
                    self.notify("No previous file");
                }
            }
            Action::SetMark => {
                if !self.sizes.is_empty() {
                    self.marks(Kind::SetMark);
                }
            }
            Action::GotoMark => self.marks(Kind::GotoMark),
            Action::ListMarks => self.marks(Kind::Marks),
            Action::DeleteMark => self.marks(Kind::DeleteMark),
            Action::TableOfContents => {
                let rows = self
                    .toc
                    .iter()
                    .map(|t| Row {
                        label: format!("{}{}", "    ".repeat(t.depth), t.title),
                        detail: format!("page {}", t.page + 1),
                        target: Target::Toc {
                            page: t.page,
                            fraction: t.fraction,
                        },
                    })
                    .collect();
                self.picker = Some(Picker::new(Kind::Toc, "Table of Contents", rows));
                if let Some(picker) = &mut self.picker {
                    picker.scanning = self.loading;
                }
            }
            Action::CloseWindow => {
                self.save();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::Cancel => {
                self.cancel_search();
                self.selection = None;
                self.sequence.clear();
                self.message = None;
            }
        }
        if self.input_open() {
            self.held = None;
            self.sequence.clear();
        }
        ctx.request_repaint();
    }
    fn copy(&mut self, ctx: &egui::Context) {
        if let Some((a, b)) = self.selection {
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            let mut result = String::new();
            for page in a.page..=b.page {
                let Some(glyphs) = self.text.get(&page) else {
                    self.notify("Selected text is still loading");
                    return;
                };
                let start = if page == a.page { a.index } else { 0 };
                let end = if page == b.page {
                    b.index + 1
                } else {
                    glyphs.len()
                };
                if page > a.page {
                    result.push('\n');
                }
                for glyph in glyphs.iter().take(end).skip(start) {
                    result.push_str(&glyph.text);
                }
            }
            if !result.is_empty() {
                ctx.copy_text(result);
                self.notify("Copied selection");
            }
        } else {
            self.notify("No text selected");
        }
    }
    fn keyboard(&mut self, ctx: &egui::Context) {
        let (events, time, focused, dt) =
            ctx.input(|i| (i.events.clone(), i.time, i.focused, i.stable_dt));
        if !focused {
            self.held = None;
            return;
        }
        for event in &events {
            if matches!(event, Event::WindowFocused(true)) {
                self.refresh_highlights();
            }
            if let Event::Key {
                key,
                pressed: false,
                ..
            } = event
                && self.held.as_ref().is_some_and(|h| h.key == *key)
            {
                self.held = None;
            }
        }
        if self.input_open() {
            // A single-key toolbar toggle remains available inside input views.
            for event in &events {
                if matches!(event, Event::Key { repeat: true, .. }) {
                    continue;
                }
                if let Some(token) = input::token(event)
                    && self.bindings.exact(std::slice::from_ref(&token))
                        == Some(Action::ToggleToolbar)
                {
                    self.act(Action::ToggleToolbar, ctx);
                    ctx.input_mut(|i| {
                        i.events
                            .retain(|e| input::token(e).as_ref() != Some(&token))
                    });
                }
            }
            return;
        }
        let mut physical = None;
        let mut repeating = false;
        // Backends can send Space as a key event, a text event, or both.
        let space_key = events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Space,
                    pressed: true,
                    ..
                }
            )
        });
        for event in &events {
            if space_key && matches!(event, Event::Text(text) if text == " ") {
                continue;
            }
            if let Event::Key {
                key,
                pressed: true,
                repeat,
                ..
            } = event
            {
                physical = Some(*key);
                repeating = *repeat;
            }
            if repeating {
                if let Some(token) = input::token(event)
                    && let Some(action @ (Action::NextPage | Action::PreviousPage)) =
                        self.bindings.exact(std::slice::from_ref(&token))
                {
                    self.act(action, ctx);
                }
                continue;
            }
            if let Some(token) = input::token(event)
                && let Some(action) = self.sequence.feed(
                    token,
                    time,
                    self.config.navigation.sequence_timeout_ms,
                    &self.bindings,
                )
            {
                self.act(action, ctx);
                if action.is_scroll()
                    && let Some(key) = physical
                {
                    self.held = Some(Held {
                        key,
                        action,
                        started: time,
                    });
                }
                if self.input_open() {
                    // The opening keystroke must not become the picker's first query character.
                    ctx.input_mut(|i| i.events.clear());
                    break;
                }
            }
        }
        if let Some(held) = &self.held {
            if !ctx.input(|i| i.key_down(held.key)) {
                self.held = None;
                return;
            }
            if time - held.started >= self.config.navigation.hold_delay_ms as f64 / 1000.0 {
                let distance = self.config.navigation.scroll_speed
                    * self.config.navigation.hold_scroll_multiplier
                    * dt.min(0.05);
                match held.action {
                    Action::ScrollDown => self.scroll.y += distance,
                    Action::ScrollUp => self.scroll.y -= distance,
                    Action::ScrollLeft => self.scroll.x -= distance,
                    Action::ScrollRight => self.scroll.x += distance,
                    _ => {}
                }
            }
            ctx.request_repaint();
        }
    }
    fn input_open(&self) -> bool {
        self.picker.is_some() || self.search_bar.is_some() || self.page_prompt.is_some()
    }
}

impl eframe::App for Pdvim {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        self.receive(ctx);
        self.keyboard(ctx);
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(path) = file.path {
                self.open(path, None, ctx);
                break;
            }
        }
        self.toolbar(ctx);
        self.status(ctx);
        self.search_ui(ctx);
        self.page_prompt_ui(ctx);
        self.document_ui(ctx);
        self.picker_ui(ctx);
        self.screenshot(ctx);
        self.autosave(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            self.save();
        }
        ctx.request_repaint_after(Duration::from_secs(2));
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save();
    }
}
