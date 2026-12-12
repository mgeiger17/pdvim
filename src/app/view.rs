use super::*;

impl Pdvim {
    pub(super) fn toolbar(&mut self, ctx: &egui::Context) {
        if !self.config.appearance.show_toolbar {
            return;
        }
        let mut action = None;
        egui::TopBottomPanel::top("toolbar")
            .exact_height((self.config.appearance.font_size + 24.0).max(38.0))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        egui::RichText::new("PDVIM").color(self.config.appearance.palette().accent),
                    );
                    ui.separator();
                    for (icon, a) in [
                        (icons::FOLDER_OPEN, Action::OpenFile),
                        (icons::CLOCK_COUNTER_CLOCKWISE, Action::RecentFiles),
                        (icons::MAGNIFYING_GLASS, Action::SearchForward),
                        (icons::LIST, Action::TableOfContents),
                        (icons::BOOKMARK_SIMPLE, Action::ListMarks),
                    ] {
                        if tool(ui, icon, a.title(), &self.config.shortcuts(a)) {
                            action = Some(a);
                        }
                    }
                    if ctx.content_rect().width() > 650.0 {
                        ui.separator();
                        for (icon, a) in [
                            (icons::MINUS, Action::ZoomOut),
                            (icons::PLUS, Action::ZoomIn),
                            (icons::ARROWS_HORIZONTAL, Action::FitWidth),
                            (icons::ARROWS_VERTICAL, Action::FitHeight),
                            (icons::ARROW_CLOCKWISE, Action::RotateClockwise),
                        ] {
                            if ui
                                .add_enabled_ui(
                                    !self.config.appearance.double_page
                                        || a != Action::RotateClockwise,
                                    |ui| tool(ui, icon, a.title(), &self.config.shortcuts(a)),
                                )
                                .inner
                            {
                                action = Some(a);
                            }
                        }
                        if ui
                            .selectable_label(self.config.appearance.double_page, icons::COLUMNS)
                            .on_hover_text(format!(
                                "{} ({})",
                                Action::ToggleDoublePage.title(),
                                self.config.shortcuts(Action::ToggleDoublePage)
                            ))
                            .clicked()
                        {
                            action = Some(Action::ToggleDoublePage);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tool(
                            ui,
                            icons::DOTS_THREE,
                            "Commands",
                            &self.config.shortcuts(Action::CommandPalette),
                        ) {
                            action = Some(Action::CommandPalette);
                        }
                        if tool(
                            ui,
                            icons::PLUS_SQUARE,
                            "New Window",
                            &self.config.shortcuts(Action::NewWindow),
                        ) {
                            action = Some(Action::NewWindow);
                        }
                    });
                });
            });
        if let Some(action) = action {
            self.act(action, ctx);
        }
    }
    pub(super) fn status(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .exact_height((self.config.appearance.font_size + 14.0).max(28.0))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let page = if self.sizes.is_empty() {
                        0
                    } else {
                        self.layout()
                            .most_visible(self.scroll.y, self.viewport.height())
                            + 1
                    };
                    let page_label = if self.config.appearance.double_page
                        && page > 0
                        && page < self.sizes.len()
                    {
                        format!("pages {page}-{}/{}", page + 1, self.sizes.len())
                    } else {
                        format!("page {page}/{}", self.sizes.len())
                    };
                    ui.label(
                        egui::RichText::new(page_label)
                            .color(self.config.appearance.palette().accent),
                    );
                    ui.separator();
                    let right = format!(
                        "{}  {:.0}%  {}",
                        if self.searching {
                            "searching".into()
                        } else if !self.matches.is_empty() {
                            format!(
                                "{}/{}",
                                self.current_match.map(|i| i + 1).unwrap_or(0),
                                self.matches.len()
                            )
                        } else {
                            String::new()
                        },
                        self.zoom * 100.0,
                        self.sequence.pending.join(" ")
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(right);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let text = self
                                .message
                                .as_ref()
                                .filter(|(_, t)| t.elapsed() < Duration::from_secs(12))
                                .map(|(s, _)| s.as_str())
                                .unwrap_or(&self.title);
                            ui.add(egui::Label::new(text).truncate())
                                .on_hover_text(text);
                        });
                    });
                });
            });
    }
    pub(super) fn search_ui(&mut self, ctx: &egui::Context) {
        if self.search_bar.is_none() && self.search_query.is_empty() {
            return;
        }
        let recalled = self
            .search_bar
            .as_mut()
            .is_some_and(|bar| bar.history.handle(ctx, &self.config, &mut bar.query));
        let mut finish = false;
        let mut cancel = false;
        if self.search_bar.is_some() {
            for event in ctx.input(|i| i.events.clone()) {
                if let Some(token) = input::token(&event) {
                    if self.config.picker_keys["accept"].contains(&token) {
                        finish = true;
                    }
                    if self.config.picker_keys["cancel"].contains(&token) {
                        cancel = true;
                    }
                }
            }
        }
        egui::TopBottomPanel::bottom("search")
            .exact_height((self.config.appearance.font_size + 22.0).max(36.0))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let direction = self
                        .search_bar
                        .as_ref()
                        .map_or(self.search_direction, |bar| bar.direction);
                    ui.label(if direction > 0 { "/" } else { "?" });
                    let width = (ui.available_width() - 40.0).max(20.0);
                    let response = if let Some(bar) = &mut self.search_bar {
                        let id = ui.make_persistent_id("search-query");
                        if recalled {
                            crate::input_history::move_cursor_to_end(ctx, id, &bar.query);
                        }
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut bar.query)
                                .id(id)
                                .desired_width(width)
                                .font(egui::TextStyle::Monospace),
                        );
                        if bar.focus {
                            response.request_focus();
                            bar.focus = false;
                        }
                        if response.changed() {
                            bar.history.edited();
                        }
                        response
                    } else {
                        ui.allocate_ui_with_layout(
                            vec2(width, ui.spacing().interact_size.y),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(width);
                                ui.add(egui::Label::new(&self.search_query).truncate())
                                    .on_hover_text(&self.search_query)
                            },
                        )
                        .inner
                    };
                    if tool(ui, icons::X, "Close Search", "") {
                        cancel = true;
                    }
                    if finish || cancel {
                        response.surrender_focus();
                    }
                });
            });
        if cancel {
            self.cancel_search();
        } else if finish {
            let bar = self.search_bar.take().unwrap();
            let query = if bar.query.is_empty() {
                self.search_query.clone()
            } else {
                bar.query
            };
            self.remember_input(HistoryKind::Search, &query);
            self.start_search(query, bar.direction);
        }
    }
    pub(super) fn picker_ui(&mut self, ctx: &egui::Context) {
        if let Some(kind) = self
            .picker
            .as_ref()
            .filter(|picker| picker.input_history.is_none())
            .and_then(|picker| picker.kind.history_kind())
        {
            let history = self.input_history(kind);
            self.picker.as_mut().unwrap().input_history = Some(history);
        }
        let Some(picker) = &mut self.picker else {
            return;
        };
        let kind = picker.kind;
        let parent = picker
            .directory
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        let outcome = picker.show(ctx, &self.config);
        let remembered = if let Some(Outcome::Selected(target)) = &outcome {
            kind.history_kind().map(|kind| {
                let entry = match target {
                    Target::Command(action) => action.title().to_owned(),
                    _ => picker.query.clone(),
                };
                (kind, entry)
            })
        } else {
            None
        };
        if let Some((kind, entry)) = remembered {
            self.remember_input(kind, &entry);
        }
        match outcome {
            Some(Outcome::Cancel) => self.picker = None,
            Some(Outcome::Parent) => {
                if let Some(parent) = parent {
                    match Picker::explorer(&parent) {
                        Ok(p) => self.picker = Some(p),
                        Err(e) => self.notify(format!("{e}")),
                    }
                }
            }
            Some(Outcome::Character(key)) => self.mark_character(key, kind, ctx),
            Some(Outcome::Selected(target)) => match target {
                Target::Command(action) => {
                    self.picker = None;
                    self.act(action, ctx);
                }
                Target::File(path) => self.open(path, None, ctx),
                Target::Directory(path) => match Picker::explorer(&path) {
                    Ok(p) => self.picker = Some(p),
                    Err(e) => self.notify(format!("{e}")),
                },
                Target::Toc { page, fraction } => {
                    self.jump_page(page, fraction);
                    self.picker = None;
                }
                Target::Highlight { id, .. } => {
                    self.select_highlight(id, kind == Kind::DeleteHighlight);
                }
                Target::Mark(b) => {
                    if kind == Kind::DeleteMark || kind == Kind::SetMark {
                        self.mark_character(b.key, kind, ctx);
                    } else {
                        self.open(b.path, Some(b.position), ctx);
                    }
                }
            },
            None => {}
        }
    }
    pub(super) fn page_prompt_ui(&mut self, ctx: &egui::Context) {
        let Some(prompt) = &mut self.page_prompt else {
            return;
        };
        let mut accept = false;
        let mut cancel = false;
        for event in ctx.input(|input| input.events.clone()) {
            if let Some(token) = input::token(&event) {
                accept |= self.config.picker_keys["accept"].contains(&token);
                cancel |= self.config.picker_keys["cancel"].contains(&token);
            }
        }
        let mut open = true;
        egui::Window::new("Go to Page")
            .id(egui::Id::new("goto-page"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -12.0])
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(format!("Page (1-{})", self.sizes.len()));
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut prompt.query)
                            .id_salt("page-number")
                            .char_limit(20)
                            .desired_width(100.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    if prompt.focus {
                        response.request_focus();
                        prompt.focus = false;
                    }
                    if tool(ui, icons::CHECK, "Go to Page", "") {
                        accept = true;
                    }
                    if tool(ui, icons::X, "Cancel", "") {
                        cancel = true;
                    }
                });
            });
        if cancel || !open {
            self.page_prompt = None;
        } else if accept {
            let query = prompt.query.trim();
            let page = query
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| query.parse::<usize>().ok())
                .flatten()
                .filter(|&page| page > 0 && page <= self.sizes.len());
            if let Some(page) = page {
                self.jump_page(page - 1, 0.0);
                if !self.config.appearance.double_page {
                    self.scroll.x = 0.0;
                }
                self.page_prompt = None;
                self.message = None;
            } else {
                prompt.focus = true;
                self.notify(format!(
                    "Enter a page number from 1 to {}",
                    self.sizes.len()
                ));
            }
        }
    }
    pub(super) fn document_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.config.appearance.palette().background))
            .show(ctx, |ui| {
                let resized = self.viewport.size() != ui.max_rect().size();
                self.viewport = ui.max_rect();
                if self.sizes.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(if self.loading {
                            "Loading PDF..."
                        } else {
                            self.message
                                .as_ref()
                                .map(|(message, _)| message.as_str())
                                .unwrap_or(&self.title)
                        });
                    });
                    return;
                }
                if let Some(p) = self.restore.take() {
                    self.initial_fit = false;
                    self.fit_mode = None;
                    self.zoom = p.zoom;
                    self.rotation = if self.config.appearance.double_page {
                        0
                    } else {
                        p.rotation
                    };
                    self.scroll.x = p.horizontal;
                    self.scroll.y = self.layout().offset(p.page, p.fraction);
                }
                if self.initial_fit {
                    self.fit_initial();
                    self.initial_fit = false;
                } else if resized && let Some(mode) = self.fit_mode {
                    let page = self
                        .layout()
                        .most_visible(self.scroll.y, self.viewport.height());
                    self.fit_page_with(mode, false, page);
                }
                let active = !self.input_open();
                let response = ui.interact(
                    self.viewport,
                    ui.id().with("pdf-canvas"),
                    if active {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::hover()
                    },
                );
                if active && response.hovered() {
                    let delta = ctx.input(|i| i.smooth_scroll_delta);
                    if ctx.input(|i| i.modifiers.ctrl || i.modifiers.command) {
                        if delta.y != 0.0 {
                            self.set_zoom(self.zoom * (delta.y * 0.005).exp());
                        }
                    } else {
                        self.scroll -= delta;
                    }
                    let zoom = ctx.input(|i| i.zoom_delta());
                    if (zoom - 1.0).abs() > 0.001 {
                        self.set_zoom(self.zoom * zoom);
                    }
                }
                let layout = self.layout();
                self.scroll.x = self.scroll.x.clamp(
                    0.0,
                    layout.horizontal_limit(self.scroll.y, self.viewport.size()),
                );
                // Allow the last page's relative position to be restored, even if it leaves blank space below.
                let max_y = (layout.height - 1.0).max(0.0);
                self.scroll.y = self.scroll.y.clamp(0.0, max_y);
                let shift = self.viewport.min.to_vec2() - self.scroll;
                let painter = ui.painter().with_clip_rect(self.viewport);
                for (index, gap) in &layout.gaps {
                    let gap_shift = if layout
                        .spread(*index)
                        .is_some_and(|spread| spread.width() <= self.viewport.width())
                    {
                        vec2(self.viewport.left(), shift.y)
                    } else {
                        shift
                    };
                    let gap = gap.translate(gap_shift);
                    if gap.intersects(self.viewport) {
                        painter.rect_filled(gap, 0.0, self.config.appearance.palette().page_gap);
                    }
                }
                let mut visible = Vec::new();
                let render_pages = layout
                    .pages
                    .iter()
                    .enumerate()
                    .filter_map(|(index, page)| {
                        let page_shift = if layout
                            .spread(index)
                            .is_some_and(|spread| spread.width() <= self.viewport.width())
                        {
                            vec2(self.viewport.left(), shift.y)
                        } else {
                            shift
                        };
                        let rect = geometry::pixel_aligned_page(
                            page.translate(page_shift),
                            ctx.pixels_per_point(),
                        );
                        if rect.bottom() < self.viewport.top()
                            || rect.top() > self.viewport.bottom()
                        {
                            return None;
                        }
                        let [width, height] = geometry::page_raster_size(
                            rect,
                            self.page_rotation(index),
                            ctx.pixels_per_point(),
                            self.config.rendering.max_page_pixels,
                            ctx.input(|i| i.max_texture_side),
                        );
                        Some((
                            index,
                            rect,
                            RenderKey {
                                document: self.doc_id,
                                page: index,
                                width,
                                height,
                            },
                        ))
                    })
                    .collect::<Vec<_>>();
                // The worker discards queued rasters from obsolete zoom/viewport states.
                self.worker
                    .set_render_targets(render_pages.iter().map(|(_, _, key)| *key));
                for (index, rect, key) in render_pages {
                    let rotation = self.page_rotation(index);
                    visible.push((index, rect));
                    painter.rect_filled(rect, 0.0, Color32::WHITE);
                    if !self.textures.contains_key(&key)
                        && !self.requested.contains(&key)
                        && !self.failed_renders.contains(&key)
                        && self.requested.len() < 4
                    {
                        self.requested.insert(key);
                        let _ = self.worker.sender.send(Request::Render(key));
                    }
                    let fallback = if self.textures.contains_key(&key) {
                        Some(key)
                    } else {
                        self.textures
                            .keys()
                            .filter(|k| k.page == index)
                            .min_by_key(|k| {
                                (k.width - key.width).abs() + (k.height - key.height).abs()
                            })
                            .copied()
                    };
                    if let Some(cached) = fallback.and_then(|k| self.textures.get_mut(&k)) {
                        cached.touched = self.frame;
                        paint_page(&painter, rect, cached.texture.id(), rotation);
                        if let Some(timer) = self.load_timer.take() {
                            timer.mark("first page submitted for display");
                        }
                    } else {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            if self.failed_renders.contains(&key) {
                                "Page rendering failed"
                            } else {
                                "Rendering..."
                            },
                            egui::FontId::monospace(14.0),
                            Color32::DARK_GRAY,
                        );
                    }
                    if !self.text.contains_key(&index) && self.text_requested.insert(index) {
                        let _ = self.worker.sender.send(Request::Text {
                            id: self.doc_id,
                            page: index,
                        });
                    }
                    if !self.links.contains_key(&index) && self.links_requested.insert(index) {
                        let _ = self.worker.sender.send(Request::Links {
                            id: self.doc_id,
                            page: index,
                        });
                    }
                    let [red, green, blue, _] =
                        self.config.appearance.palette().highlight.to_array();
                    for bounds in self.highlight_rects.get(&index).into_iter().flatten() {
                        painter.rect_filled(
                            geometry::screen_rect(*bounds, rect, rotation),
                            0.0,
                            Color32::from_rgba_unmultiplied(red, green, blue, 85),
                        );
                    }
                    for (match_index, found) in self
                        .matches
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.page == index)
                    {
                        for bounds in &found.rects {
                            painter.rect_filled(
                                geometry::screen_rect(*bounds, rect, rotation),
                                0.0,
                                if self.current_match == Some(match_index) {
                                    Color32::from_rgba_unmultiplied(220, 145, 45, 125)
                                } else {
                                    Color32::from_rgba_unmultiplied(240, 215, 80, 85)
                                },
                            );
                        }
                    }
                    if let Some((a, b)) = self.selection {
                        let (a, b) = if a <= b { (a, b) } else { (b, a) };
                        if index >= a.page
                            && index <= b.page
                            && let Some(glyphs) = self.text.get(&index)
                        {
                            for (i, glyph) in glyphs.iter().enumerate() {
                                if (TextPoint {
                                    page: index,
                                    index: i,
                                }) >= a
                                    && (TextPoint {
                                        page: index,
                                        index: i,
                                    }) <= b
                                    && glyph.rect.is_positive()
                                {
                                    painter.rect_filled(
                                        geometry::screen_rect(glyph.rect, rect, rotation),
                                        0.0,
                                        Color32::from_rgba_unmultiplied(65, 140, 180, 90),
                                    );
                                }
                            }
                        }
                    }
                }
                if active {
                    if response.hovered()
                        && let Some(pointer) = ctx.pointer_hover_pos()
                        && let Some(link) = self.link_at(pointer, &visible)
                    {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        response
                            .clone()
                            .on_hover_text(format!("Go to page {}", link.page + 1));
                    }
                    if let Some(pointer) = response.interact_pointer_pos() {
                        if response.drag_started_by(egui::PointerButton::Primary) {
                            let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                            if let Some(point) = self.text_point(origin, &visible) {
                                self.selection = Some((point, point));
                            }
                        }
                        if response.dragged_by(egui::PointerButton::Primary) {
                            if let Some(point) = self.text_point(pointer, &visible)
                                && let Some((_, end)) = &mut self.selection
                            {
                                *end = point;
                            }
                            if pointer.y < self.viewport.top() + 18.0 {
                                self.scroll.y -= 12.0;
                                ctx.request_repaint();
                            }
                            if pointer.y > self.viewport.bottom() - 18.0 {
                                self.scroll.y += 12.0;
                                ctx.request_repaint();
                            }
                        }
                        if response.clicked_by(egui::PointerButton::Primary) {
                            self.selection = None;
                            if let Some(link) = self.link_at(pointer, &visible) {
                                self.jump_link(link);
                                ctx.request_repaint();
                            }
                        }
                    }
                    if response.dragged_by(egui::PointerButton::Middle) {
                        self.scroll -= ctx.input(|i| i.pointer.delta());
                    }
                    response.context_menu(|ui| {
                        for action in [
                            Action::CopySelection,
                            Action::HighlightSelection,
                            Action::ListHighlights,
                            Action::DeleteHighlight,
                            Action::CopyFilePath,
                            Action::SearchForward,
                            Action::FitWidth,
                            Action::FitHeight,
                            Action::ToggleDoublePage,
                            Action::RotateClockwise,
                            Action::SetMark,
                            Action::TableOfContents,
                            Action::OpenFile,
                            Action::OpenInBrowser,
                            Action::ToggleToolbar,
                            Action::ToggleTheme,
                            Action::EditConfig,
                        ] {
                            let enabled = !self.config.appearance.double_page
                                || action != Action::RotateClockwise;
                            if ui
                                .add_enabled(enabled, egui::Button::new(action.title()))
                                .clicked()
                            {
                                self.act(action, ctx);
                                ui.close();
                            }
                        }
                    });
                    self.scrollbar(ui, &layout);
                }
                if let Some((a, b)) = self.selection {
                    for page in a.page.min(b.page)..=a.page.max(b.page) {
                        if !self.text.contains_key(&page) && self.text_requested.insert(page) {
                            let _ = self.worker.sender.send(Request::Text {
                                id: self.doc_id,
                                page,
                            });
                        }
                    }
                }
                self.trim_cache();
            });
    }
    pub(super) fn link_at(&self, pointer: Pos2, visible: &[(usize, Rect)]) -> Option<Link> {
        if !self.viewport.contains(pointer) {
            return None;
        }
        let (page, rect) = visible.iter().find(|(_, rect)| rect.contains(pointer))?;
        let point = geometry::unrotate(
            ((pointer - rect.min) / rect.size()).to_pos2(),
            self.page_rotation(*page),
        );
        self.links
            .get(page)?
            .iter()
            .find(|link| link.rect.contains(point))
            .copied()
    }

    fn jump_link(&mut self, link: Link) {
        let layout = self.layout();
        let Some(page) = layout.pages.get(link.page) else {
            return;
        };
        let point = link
            .position
            .map(|point| geometry::rotate(point, self.page_rotation(link.page)))
            .unwrap_or(Pos2::ZERO);
        self.scroll = page.min.to_vec2() + page.size() * point.to_vec2();
    }

    pub(super) fn text_point(&self, pointer: Pos2, visible: &[(usize, Rect)]) -> Option<TextPoint> {
        let (page, rect) = visible.iter().min_by(|(_, a), (_, b)| {
            a.distance_to_pos(pointer)
                .total_cmp(&b.distance_to_pos(pointer))
        })?;
        let p = geometry::unrotate(
            ((pointer - rect.min) / rect.size()).to_pos2(),
            self.page_rotation(*page),
        );
        let glyphs = self.text.get(page)?;
        let index = glyphs
            .iter()
            .enumerate()
            .filter(|(_, g)| g.rect.is_positive() && !g.text.trim().is_empty())
            .min_by(|(_, a), (_, b)| {
                a.rect
                    .distance_to_pos(p)
                    .total_cmp(&b.rect.distance_to_pos(p))
            })?
            .0;
        Some(TextPoint { page: *page, index })
    }
    pub(super) fn scrollbar(&mut self, ui: &mut egui::Ui, layout: &Layout) {
        if layout.height <= self.viewport.height() {
            return;
        }
        let track = Rect::from_min_size(
            pos2(self.viewport.right() - 10.0, self.viewport.top()),
            vec2(10.0, self.viewport.height()),
        );
        let height = (self.viewport.height() / layout.height * track.height()).max(24.0);
        let max = (layout.height - 1.0).max(1.0);
        let top = self.scroll.y / max * (track.height() - height);
        let thumb = Rect::from_min_size(track.min + vec2(2.0, top), vec2(6.0, height));
        let response = ui.interact(
            track,
            ui.id().with("vertical-scrollbar"),
            egui::Sense::click_and_drag(),
        );
        ui.painter().rect_filled(
            thumb,
            0.0,
            if response.hovered() {
                self.config.appearance.palette().foreground
            } else {
                self.config.appearance.palette().muted
            },
        );
        if (response.clicked() || response.dragged())
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.scroll.y = ((pos.y - track.top() - height * 0.5) / (track.height() - height))
                .clamp(0.0, 1.0)
                * max;
        }
    }
    pub(super) fn trim_cache(&mut self) {
        let limit = self.config.rendering.cache_mb * 1024 * 1024;
        let mut bytes = self.textures.values().map(|c| c.bytes).sum::<usize>();
        while bytes > limit && self.textures.len() > 1 {
            let oldest = self
                .textures
                .iter()
                .filter(|(_, v)| v.touched != self.frame)
                .min_by_key(|(_, v)| v.touched)
                .map(|(k, _)| *k);
            let Some(key) = oldest else {
                break;
            };
            bytes -= self.textures.remove(&key).unwrap().bytes;
        }
    }
    pub(super) fn screenshot(&mut self, ctx: &egui::Context) {
        if self.launch.screenshot.is_none() {
            return;
        }
        for event in ctx.input(|i| i.events.clone()) {
            if let Event::Screenshot { image, .. } = event {
                let path = self.launch.screenshot.as_ref().unwrap();
                let rgba = image
                    .pixels
                    .iter()
                    .flat_map(|c| c.to_array())
                    .collect::<Vec<_>>();
                if let Err(e) = image::save_buffer(
                    path,
                    &rgba,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                ) {
                    eprintln!("Screenshot failed: {e}");
                } else {
                    println!("Screenshot: {}", path.display());
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if !self.screenshot_requested
            && !self.loading
            && self.frame > 10
            && self.started.elapsed() >= Duration::from_millis(750)
            && (self.sizes.is_empty() || !self.textures.is_empty())
            && self.requested.is_empty()
        {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        if self.started.elapsed() > Duration::from_secs(40) {
            eprintln!("Screenshot timed out");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(40));
    }
}

fn tool(ui: &mut egui::Ui, icon: &str, title: &str, shortcut: &str) -> bool {
    ui.add_sized(
        [26.0, 26.0],
        egui::Button::new(egui::RichText::new(icon).size(18.0)).frame(false),
    )
    .on_hover_text(if shortcut.is_empty() {
        title.to_owned()
    } else {
        format!("{title}  {shortcut}")
    })
    .clicked()
}
fn paint_page(painter: &egui::Painter, rect: Rect, texture: egui::TextureId, rotation: u8) {
    let mut mesh = egui::Mesh::with_texture(texture);
    for p in [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ] {
        let uv = geometry::unrotate(((p - rect.min) / rect.size()).to_pos2(), rotation);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}
