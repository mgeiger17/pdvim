use super::*;
use crate::{live::FileWatch, pdf::Metadata};

#[derive(Default)]
pub(super) struct Reload {
    watch: Option<FileWatch>,
    pub pending: Option<u64>,
    dirty: bool,
    retries: u32,
    retry_at: Option<Instant>,
}

impl Pdvim {
    pub(super) fn watch_file(&mut self, path: &Path, ctx: &egui::Context) {
        self.reload = Reload::default();
        if self.config.live_reload.enabled {
            match FileWatch::start(path.into(), &self.config.live_reload, ctx.clone()) {
                Ok(watch) => self.reload.watch = Some(watch),
                Err(error) => self.notify(format!("Cannot watch PDF: {error}")),
            }
        }
    }

    pub(super) fn clear_page_data(&mut self) {
        self.text.clear();
        self.text_requested.clear();
        self.links.clear();
        self.links_requested.clear();
        self.textures.clear();
        self.requested.clear();
        self.failed_renders.clear();
        self.selection = None;
        self.highlight_rects.clear();
    }

    pub(super) fn poll_reload(&mut self, ctx: &egui::Context) {
        if self.reload.watch.as_ref().is_some_and(FileWatch::changed) {
            self.reload.dirty = true;
            self.reload.retries = 0;
            self.reload.retry_at = None;
        }
        if let Some(at) = self.reload.retry_at {
            if let Some(delay) = at.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(delay);
                return;
            }
            self.reload.retry_at = None;
        }
        if !self.reload.dirty || self.reload.pending.is_some() || self.loading {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        self.next_doc_id += 1;
        let next_id = self.next_doc_id;
        self.reload.dirty = false;
        self.reload.pending = Some(next_id);
        if self
            .worker
            .sender
            .send(Request::Reload {
                id: self.doc_id,
                next_id,
                path,
            })
            .is_err()
        {
            self.reload.pending = None;
            self.notify("PDF worker unavailable; cannot reload");
        }
    }

    pub(super) fn reload_failed(&mut self, message: String, ctx: &egui::Context) {
        self.reload.pending = None;
        self.notify(format!(
            "Cannot reload PDF; keeping current version: {message}"
        ));
        // Recover from transient reads, but never reparse a permanently broken
        // file indefinitely. A subsequent file change starts a fresh attempt.
        if self.reload.retries < 3 {
            let delay = Duration::from_millis(250 << self.reload.retries);
            self.reload.retries += 1;
            self.reload.retry_at = Some(Instant::now() + delay);
            self.reload.dirty = true;
            ctx.request_repaint_after(delay);
        }
    }

    pub(super) fn finish_reload(&mut self, next_id: u64, metadata: Metadata, ctx: &egui::Context) {
        let mut notice = "PDF reloaded".to_owned();
        let had_pages = !self.sizes.is_empty();
        let position = self.restore.take().unwrap_or_else(|| self.position());
        self.doc_id = next_id;
        self.reload.pending = None;
        self.reload.retries = 0;
        self.reload.retry_at = None;
        self.sizes = metadata.sizes;
        self.toc = metadata.toc;
        self.clear_page_data();
        self.refresh_highlights();
        self.zoom = position.zoom;
        self.rotation = if self.config.appearance.double_page {
            0
        } else {
            position.rotation
        };
        self.scroll = vec2(
            position.horizontal,
            self.layout().offset(position.page, position.fraction),
        );
        if !had_pages {
            if let Some(previous) = self
                .opening_from
                .take()
                .filter(|p| Some(p) != self.path.as_ref())
            {
                self.previous = Some(previous);
            }
            if let Some(path) = &self.path
                && let Err(error) = self.store.visit(path, &self.title)
            {
                notice = format!("PDF reloaded; cannot save history: {error}");
            }
        }
        self.matches.clear();
        self.current_match = None;
        self.searching = false;
        self.search_serial += 1;
        self.worker
            .search
            .store(self.search_serial, Ordering::Relaxed);
        if !self.search_query.is_empty() {
            self.start_search(self.search_query.clone(), self.search_direction);
            self.search_jump_on_completion = false;
        }
        if self.picker.as_ref().is_some_and(|p| p.kind == Kind::Toc) {
            let query = self.picker.as_ref().unwrap().query.clone();
            self.act(Action::TableOfContents, ctx);
            self.picker.as_mut().unwrap().query = query;
        }
        self.notify(notice);
    }
}
