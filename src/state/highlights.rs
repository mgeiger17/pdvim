use super::*;
use crate::pdf::Glyph;
use anyhow::ensure;
use eframe::egui::{Rect, pos2};

#[derive(Clone, Debug, PartialEq)]
pub struct HighlightSpan {
    pub page: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub anchor: Rect,
}

impl HighlightSpan {
    pub fn matching_glyphs<'a>(&self, glyphs: &'a [Glyph]) -> Option<&'a [Glyph]> {
        let selected = glyphs.get(self.start..self.end)?;
        selected
            .iter()
            .flat_map(|glyph| glyph.text.chars())
            .eq(self.text.chars())
            .then_some(selected)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub id: i64,
    pub spans: Vec<HighlightSpan>,
}

impl Highlight {
    pub fn text(&self) -> String {
        self.spans
            .iter()
            .map(|span| span.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn read_highlights(db: &Connection, path: &Path) -> Result<Vec<Highlight>> {
    let mut query = db.prepare(
        "SELECT h.id,s.page,s.start,s.end,s.text,s.x0,s.y0,s.x1,s.y1
         FROM highlights h JOIN highlight_spans s ON s.highlight_id=h.id
         WHERE h.path=?1 ORDER BY h.id,s.page",
    )?;
    let entries = query.query_map([path.to_string_lossy()], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            HighlightSpan {
                page: row.get::<_, i64>(1)?.max(0) as usize,
                start: row.get::<_, i64>(2)?.max(0) as usize,
                end: row.get::<_, i64>(3)?.max(0) as usize,
                text: row.get(4)?,
                anchor: Rect::from_min_max(
                    pos2(row.get(5)?, row.get(6)?),
                    pos2(row.get(7)?, row.get(8)?),
                ),
            },
        ))
    })?;
    let mut result: Vec<Highlight> = Vec::new();
    for entry in entries {
        let (id, span) = entry?;
        if let Some(last) = result.last_mut().filter(|last| last.id == id) {
            last.spans.push(span);
        } else {
            result.push(Highlight {
                id,
                spans: vec![span],
            });
        }
    }
    result.sort_by_key(|highlight| {
        let first = &highlight.spans[0];
        (first.page, first.start, highlight.id)
    });
    Ok(result)
}

impl Store {
    pub fn highlights(&self, path: &Path) -> Result<Vec<Highlight>> {
        read_highlights(&self.db, path)
    }

    pub fn add_highlight(&mut self, path: &Path, spans: &[HighlightSpan]) -> Result<i64> {
        ensure!(!spans.is_empty(), "No text selected");
        ensure!(
            spans.iter().all(|span| span.start < span.end
                && !span.text.trim().is_empty()
                && span.anchor.is_finite()
                && span.anchor.is_positive())
                && spans.windows(2).all(|pair| pair[0].page < pair[1].page),
            "Invalid highlight selection"
        );
        let transaction = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(existing) = read_highlights(&transaction, path)?
            .into_iter()
            .find(|highlight| highlight.spans == spans)
        {
            return Ok(existing.id);
        }
        transaction.execute(
            "INSERT INTO highlights (path) VALUES (?1)",
            [path.to_string_lossy()],
        )?;
        let id = transaction.last_insert_rowid();
        for span in spans {
            transaction.execute(
                "INSERT INTO highlight_spans VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    id,
                    span.page as i64,
                    span.start as i64,
                    span.end as i64,
                    span.text,
                    span.anchor.min.x,
                    span.anchor.min.y,
                    span.anchor.max.x,
                    span.anchor.max.y
                ],
            )?;
        }
        transaction.commit()?;
        Ok(id)
    }

    pub fn delete_highlight(&self, path: &Path, id: i64) -> Result<bool> {
        Ok(self.db.execute(
            "DELETE FROM highlights WHERE path=?1 AND id=?2",
            params![path.to_string_lossy(), id],
        )? != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(page: usize, text: &str) -> HighlightSpan {
        HighlightSpan {
            page,
            start: 0,
            end: text.chars().count(),
            text: text.into(),
            anchor: Rect::from_min_max(pos2(0.1, 0.2), pos2(0.2, 0.3)),
        }
    }

    #[test]
    fn highlights_are_document_scoped_persistent_deduplicated_and_shared() {
        let dir = crate::test_support::TestDir::new();
        let mut first = Store::open(&dir.0).unwrap();
        let mut second = Store::open(&dir.0).unwrap();
        let a = Path::new("/tmp/a.pdf");
        let b = Path::new("/tmp/b.pdf");
        let spans = vec![span(0, "First"), span(1, "Second")];
        let id = first.add_highlight(a, &spans).unwrap();
        assert_eq!(second.add_highlight(a, &spans).unwrap(), id);
        let other = second.add_highlight(b, &spans).unwrap();
        assert_ne!(id, other);
        assert_eq!(first.highlights(a).unwrap()[0].text(), "First\nSecond");
        assert!(!first.delete_highlight(b, id).unwrap());
        drop(first);
        drop(second);
        let reopened = Store::open(&dir.0).unwrap();
        assert_eq!(reopened.highlights(a).unwrap(), [Highlight { id, spans }]);
        assert!(reopened.delete_highlight(a, id).unwrap());
        assert!(reopened.highlights(a).unwrap().is_empty());
        assert_eq!(reopened.highlights(b).unwrap().len(), 1);
        let remaining: i64 = reopened
            .db
            .query_row(
                "SELECT COUNT(*) FROM highlight_spans WHERE highlight_id=?1",
                [id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn highlight_order_follows_the_document_and_invalid_spans_do_not_write() {
        let mut store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();
        let path = Path::new("/tmp/a.pdf");
        store.add_highlight(path, &[span(2, "Third")]).unwrap();
        store.add_highlight(path, &[span(0, "First")]).unwrap();
        assert_eq!(store.highlights(path).unwrap()[0].text(), "First");
        for spans in [
            vec![],
            vec![span(0, " ")],
            vec![span(1, "Later"), span(0, "Earlier")],
        ] {
            assert!(store.add_highlight(path, &spans).is_err());
        }
        assert_eq!(store.highlights(path).unwrap().len(), 2);
    }

    #[test]
    fn changed_or_shortened_text_is_not_highlighted_at_old_indices() {
        let span = span(0, "Hi");
        let mut glyphs: Vec<_> = ["H", "i"]
            .map(|text| Glyph {
                text: text.into(),
                rect: span.anchor,
            })
            .into();
        assert!(span.matching_glyphs(&glyphs).is_some());
        glyphs[1].text = "o".into();
        assert!(span.matching_glyphs(&glyphs).is_none());
        assert!(span.matching_glyphs(&glyphs[..1]).is_none());
    }
}
