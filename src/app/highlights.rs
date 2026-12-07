use super::*;

impl Pdvim {
    pub(super) fn refresh_highlights(&mut self) -> bool {
        self.highlights.clear();
        self.highlight_rects.clear();
        let Some(path) = &self.path else { return true };
        match self.store.highlights(path) {
            Ok(highlights) => self.highlights = highlights,
            Err(error) => {
                self.notify(format!("Cannot load highlights: {error}"));
                return false;
            }
        }
        for page in self.text.keys().copied().collect::<Vec<_>>() {
            self.update_highlight_page(page);
        }
        true
    }

    pub(super) fn update_highlight_page(&mut self, page: usize) {
        let Some(glyphs) = self.text.get(&page) else {
            return;
        };
        // Validate only when page text or saved highlights change, not while scrolling.
        let rects = self
            .highlights
            .iter()
            .flat_map(|highlight| &highlight.spans)
            .filter(|span| span.page == page)
            .filter_map(|span| span.matching_glyphs(glyphs))
            .flatten()
            .filter(|glyph| glyph.rect.is_positive())
            .map(|glyph| glyph.rect)
            .collect();
        self.highlight_rects.insert(page, rects);
    }

    fn selected_highlight_spans(&self) -> anyhow::Result<Vec<HighlightSpan>> {
        let (a, b) = self
            .selection
            .ok_or_else(|| anyhow::anyhow!("No text selected"))?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let mut spans = Vec::new();
        for page in a.page..=b.page {
            let glyphs = self
                .text
                .get(&page)
                .ok_or_else(|| anyhow::anyhow!("Selected text is still loading"))?;
            let start = if page == a.page { a.index } else { 0 };
            let end = if page == b.page {
                b.index + 1
            } else {
                glyphs.len()
            };
            let selected = glyphs
                .get(start..end)
                .ok_or_else(|| anyhow::anyhow!("Selection is no longer available"))?;
            let text: String = selected.iter().map(|glyph| glyph.text.as_str()).collect();
            if !text.trim().is_empty()
                && let Some(glyph) = selected.iter().find(|glyph| glyph.rect.is_positive())
            {
                spans.push(HighlightSpan {
                    page,
                    start,
                    end,
                    text,
                    anchor: glyph.rect,
                });
            }
        }
        anyhow::ensure!(!spans.is_empty(), "No text selected");
        Ok(spans)
    }

    pub(super) fn highlight_selection(&mut self) {
        let Some(path) = self.path.clone().filter(|_| !self.loading) else {
            self.notify("No PDF ready");
            return;
        };
        let result = self
            .selected_highlight_spans()
            .and_then(|spans| self.store.add_highlight(&path, &spans));
        match result {
            Ok(_) => {
                self.selection = None;
                if self.refresh_highlights() {
                    self.notify("Highlight saved");
                }
            }
            Err(error) => self.notify(error.to_string()),
        }
    }

    pub(super) fn show_highlights(&mut self, delete: bool) {
        if self.path.is_none() {
            self.notify("No PDF open");
            return;
        }
        if !self.refresh_highlights() {
            return;
        }
        let rows = self
            .highlights
            .iter()
            .map(|highlight| {
                let text = highlight
                    .text()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                Row {
                    label: if delete {
                        format!("{}  {text}", highlight.id)
                    } else {
                        text
                    },
                    detail: String::new(),
                    target: Target::Highlight {
                        id: highlight.id,
                        page: highlight.spans[0].page,
                    },
                }
            })
            .collect();
        self.picker = Some(Picker::new(
            if delete {
                Kind::DeleteHighlight
            } else {
                Kind::Highlights
            },
            if delete {
                "Delete Highlight"
            } else {
                "Document Highlights"
            },
            rows,
        ));
    }

    pub(super) fn select_highlight(&mut self, id: i64, delete: bool) {
        self.picker = None;
        let Some(path) = self.path.clone() else {
            return;
        };
        if delete {
            match self.store.delete_highlight(&path, id) {
                Ok(deleted) => {
                    if self.refresh_highlights() {
                        self.notify(if deleted {
                            "Highlight deleted"
                        } else {
                            "Highlight no longer exists"
                        });
                    }
                }
                Err(error) => self.notify(format!("Cannot delete highlight: {error}")),
            }
            return;
        }
        if !self.refresh_highlights() {
            return;
        }
        let Some(highlight) = self.highlights.iter().find(|highlight| highlight.id == id) else {
            self.notify("Highlight no longer exists");
            return;
        };
        let span = &highlight.spans[0];
        let layout = self.layout();
        let Some(page) = layout.pages.get(span.page) else {
            self.notify("Highlight page is no longer available");
            return;
        };
        let anchor = self
            .text
            .get(&span.page)
            .and_then(|glyphs| span.matching_glyphs(glyphs))
            .and_then(|glyphs| glyphs.iter().find(|glyph| glyph.rect.is_positive()))
            .map_or(span.anchor, |glyph| glyph.rect);
        let rect = geometry::screen_rect(anchor, *page, self.page_rotation(span.page));
        self.scroll.y = (rect.top() - self.viewport.height() * 0.25).max(0.0);
        self.scroll.x = (rect.center().x - self.viewport.width() * 0.5).max(0.0);
    }
}
