use crate::geometry::Position;
use crate::input_history::{HistoryKind, LIMIT};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
mod highlights;
pub use highlights::{Highlight, HighlightSpan};

pub struct Store {
    db: Connection,
}
#[derive(Clone, Debug)]
pub struct Recent {
    pub path: PathBuf,
    pub title: String,
    pub visits: u64,
}
#[derive(Clone, Debug)]
pub struct Mark {
    pub key: char,
    pub path: PathBuf,
    pub title: String,
    pub position: Position,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        Self::from_connection(Connection::open(dir.join("state.db"))?)
    }
    fn from_connection(mut db: Connection) -> Result<Self> {
        db.busy_timeout(Duration::from_secs(3))?;
        // Keep the legacy table name so existing state and older windows remain compatible.
        db.execute_batch("PRAGMA journal_mode=WAL;
            PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS documents (
                path TEXT PRIMARY KEY, title TEXT NOT NULL, accessed INTEGER NOT NULL,
                page INTEGER NOT NULL DEFAULT 0, fraction REAL NOT NULL DEFAULT 0,
                horizontal REAL NOT NULL DEFAULT 0, zoom REAL NOT NULL DEFAULT 1, rotation INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS bookmarks (
                key TEXT PRIMARY KEY, path TEXT NOT NULL, title TEXT NOT NULL,
                page INTEGER NOT NULL, fraction REAL NOT NULL, horizontal REAL NOT NULL,
                zoom REAL NOT NULL, rotation INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS input_history (
                sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL, entry TEXT NOT NULL,
                UNIQUE(kind, entry)
            );
            CREATE TABLE IF NOT EXISTS highlights (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS highlights_path ON highlights(path);
            CREATE TABLE IF NOT EXISTS highlight_spans (
                highlight_id INTEGER NOT NULL REFERENCES highlights(id) ON DELETE CASCADE,
                page INTEGER NOT NULL, start INTEGER NOT NULL, end INTEGER NOT NULL,
                text TEXT NOT NULL,
                x0 REAL NOT NULL, y0 REAL NOT NULL, x1 REAL NOT NULL, y1 REAL NOT NULL,
                PRIMARY KEY(highlight_id, page)
            );")?;
        // Serialize schema inspection and migration across independent windows.
        let transaction = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let has_visits = transaction
            .prepare("PRAGMA table_info(documents)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .iter()
            .any(|column| column == "visits");
        if !has_visits {
            transaction.execute_batch(
                "ALTER TABLE documents ADD COLUMN visits INTEGER NOT NULL DEFAULT 1;",
            )?;
        }
        transaction.commit()?;
        Ok(Self { db })
    }
    pub fn visit(&self, path: &Path, title: &str) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros() as i64;
        self.db.execute(
            "INSERT INTO documents (path,title,accessed) VALUES (?1,?2,?3)
            ON CONFLICT(path) DO UPDATE SET title=excluded.title, accessed=excluded.accessed, visits=MIN(documents.visits + 1, 1000000000)",
            params![path.to_string_lossy(), title, now],
        )?;
        Ok(())
    }
    pub(crate) fn input_history(&self, kind: HistoryKind) -> Result<Vec<String>> {
        let mut query = self.db.prepare(
            "SELECT entry FROM input_history WHERE kind=?1 ORDER BY sequence DESC LIMIT ?2",
        )?;
        Ok(query
            .query_map(params![kind.id(), LIMIT as i64], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub(crate) fn remember_input(&mut self, kind: HistoryKind, entry: &str) -> Result<()> {
        if entry.trim().is_empty() {
            return Ok(());
        }
        let transaction = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute(
            "INSERT OR REPLACE INTO input_history (kind, entry) VALUES (?1, ?2)",
            params![kind.id(), entry],
        )?;
        transaction.execute(
            "DELETE FROM input_history WHERE kind=?1 AND sequence NOT IN (
                SELECT sequence FROM input_history WHERE kind=?1
                ORDER BY sequence DESC LIMIT ?2
            )",
            params![kind.id(), LIMIT as i64],
        )?;
        transaction.commit()?;
        Ok(())
    }
    pub fn save_position(&self, path: &Path, p: Position) -> Result<()> {
        self.db.execute("UPDATE documents SET page=?2,fraction=?3,horizontal=?4,zoom=?5,rotation=?6 WHERE path=?1",
            params![path.to_string_lossy(),p.page as i64,p.fraction,p.horizontal,p.zoom,p.rotation])?;
        Ok(())
    }
    pub fn position(&self, path: &Path) -> Result<Option<Position>> {
        Ok(self
            .db
            .query_row(
                "SELECT page,fraction,horizontal,zoom,rotation FROM documents WHERE path=?1",
                [path.to_string_lossy()],
                |r| read_position(r, 0),
            )
            .optional()?)
    }
    pub fn recent(&self) -> Result<Vec<Recent>> {
        let mut q = self
            .db
            .prepare("SELECT path,title,visits FROM documents ORDER BY accessed DESC, path")?;
        Ok(q.query_map([], |r| {
            Ok(Recent {
                path: PathBuf::from(r.get::<_, String>(0)?),
                title: r.get(1)?,
                visits: r.get::<_, i64>(2)?.max(1) as u64,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn set_mark(&self, b: &Mark) -> Result<()> {
        let p = b.position;
        self.db.execute("INSERT INTO bookmarks VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(key) DO UPDATE SET path=excluded.path,title=excluded.title,page=excluded.page,
            fraction=excluded.fraction,horizontal=excluded.horizontal,zoom=excluded.zoom,rotation=excluded.rotation",
            params![b.key.to_string(),b.path.to_string_lossy(),b.title,p.page as i64,p.fraction,p.horizontal,p.zoom,p.rotation])?;
        Ok(())
    }
    pub fn marks(&self) -> Result<Vec<Mark>> {
        let mut q = self.db.prepare("SELECT key,path,title,page,fraction,horizontal,zoom,rotation FROM bookmarks ORDER BY key")?;
        Ok(q.query_map([], |r| {
            Ok(Mark {
                key: r.get::<_, String>(0)?.chars().next().unwrap_or('?'),
                path: PathBuf::from(r.get::<_, String>(1)?),
                title: r.get(2)?,
                position: read_position(r, 3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn delete_mark(&self, key: char) -> Result<bool> {
        Ok(self
            .db
            .execute("DELETE FROM bookmarks WHERE key=?1", [key.to_string()])?
            != 0)
    }
}
fn read_position(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<Position> {
    Ok(Position {
        page: r.get::<_, i64>(i)?.max(0) as usize,
        fraction: r.get::<_, f32>(i + 1)?.clamp(0.0, 1.0),
        horizontal: r.get::<_, f32>(i + 2)?.max(0.0),
        zoom: r.get::<_, f32>(i + 3)?.clamp(0.1, 8.0),
        rotation: r.get::<_, u8>(i + 4)? % 4,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_marks_survive_rename_and_restart() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE bookmarks (
            key TEXT PRIMARY KEY, path TEXT NOT NULL, title TEXT NOT NULL,
            page INTEGER NOT NULL, fraction REAL NOT NULL, horizontal REAL NOT NULL,
            zoom REAL NOT NULL, rotation INTEGER NOT NULL);
            INSERT INTO bookmarks VALUES ('a', '/tmp/old.pdf', 'Old', 4, 0.25, 12, 1.5, 2);",
        )
        .unwrap();
        let store = Store::from_connection(db).unwrap();
        let mark = store.marks().unwrap().remove(0);
        assert_eq!(mark.key, 'a');
        assert_eq!(mark.path, Path::new("/tmp/old.pdf"));
        assert_eq!(mark.title, "Old");
        assert_eq!(
            mark.position,
            Position {
                page: 4,
                fraction: 0.25,
                horizontal: 12.0,
                zoom: 1.5,
                rotation: 2,
            }
        );
        let store = Store::from_connection(store.db).unwrap();
        assert_eq!(store.marks().unwrap()[0].position, mark.position);
        store.delete_mark('a').unwrap();
        assert!(store.marks().unwrap().is_empty());
    }

    #[test]
    fn input_history_is_bounded_deduplicated_and_shared_across_windows_and_restarts() {
        let dir = crate::test_support::TestDir::new();
        let mut first = Store::open(&dir.0).unwrap();
        let mut second = Store::open(&dir.0).unwrap();
        for index in 0..12 {
            let store = if index % 2 == 0 {
                &mut first
            } else {
                &mut second
            };
            store
                .remember_input(HistoryKind::Search, &format!("query {index}"))
                .unwrap();
        }
        second
            .remember_input(HistoryKind::Search, "query 5")
            .unwrap();
        first
            .remember_input(HistoryKind::Commands, "Fit Width")
            .unwrap();
        first.remember_input(HistoryKind::Files, "lecture").unwrap();
        first.remember_input(HistoryKind::Search, " \t ").unwrap();
        let entries = first.input_history(HistoryKind::Search).unwrap();
        assert_eq!(entries.len(), LIMIT);
        assert_eq!(entries[0], "query 5");
        assert_eq!(entries[1], "query 11");
        assert_eq!(entries[9], "query 2");
        assert_eq!(
            entries.iter().filter(|entry| *entry == "query 5").count(),
            1
        );
        assert_eq!(entries, second.input_history(HistoryKind::Search).unwrap());
        drop(first);
        drop(second);
        let reopened = Store::open(&dir.0).unwrap();
        assert_eq!(
            entries,
            reopened.input_history(HistoryKind::Search).unwrap()
        );
        assert_eq!(
            reopened.input_history(HistoryKind::Commands).unwrap(),
            ["Fit Width"]
        );
        assert_eq!(
            reopened.input_history(HistoryKind::Files).unwrap(),
            ["lecture"]
        );
    }

    #[test]
    fn state_round_trip_and_global_marks() {
        let s = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();
        let p = Path::new("/tmp/a.pdf");
        let position = Position {
            page: 3,
            fraction: 0.25,
            zoom: 2.0,
            ..Default::default()
        };
        s.visit(p, "A").unwrap();
        s.save_position(p, position).unwrap();
        s.visit(p, "A").unwrap();
        assert_eq!(s.position(p).unwrap(), Some(position));
        assert_eq!(s.recent().unwrap()[0].visits, 2);
        let mut b = Mark {
            key: 'a',
            path: p.into(),
            title: "A".into(),
            position,
        };
        s.set_mark(&b).unwrap();
        b.path = "/tmp/b.pdf".into();
        s.set_mark(&b).unwrap();
        let marks = s.marks().unwrap();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].path, b.path);
        assert!(s.delete_mark('a').unwrap());
        assert!(!s.delete_mark('a').unwrap());
    }

    #[test]
    fn legacy_history_migration_preserves_positions_and_counts_only_opens() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE documents (
            path TEXT PRIMARY KEY, title TEXT NOT NULL, accessed INTEGER NOT NULL,
            page INTEGER NOT NULL DEFAULT 0, fraction REAL NOT NULL DEFAULT 0,
            horizontal REAL NOT NULL DEFAULT 0, zoom REAL NOT NULL DEFAULT 1,
            rotation INTEGER NOT NULL DEFAULT 0);
            INSERT INTO documents (path,title,accessed,page) VALUES ('/tmp/old.pdf','Old',1,4);",
        )
        .unwrap();
        let store = Store::from_connection(db).unwrap();
        let path = Path::new("/tmp/old.pdf");
        assert_eq!(store.recent().unwrap()[0].visits, 1);
        assert_eq!(store.position(path).unwrap().unwrap().page, 4);
        store.save_position(path, Position::default()).unwrap();
        assert_eq!(store.recent().unwrap()[0].visits, 1);
        store.visit(path, "New title").unwrap();
        let store = Store::from_connection(store.db).unwrap();
        assert_eq!(store.recent().unwrap()[0].visits, 2);
        assert_eq!(store.recent().unwrap()[0].title, "New title");
    }

    #[test]
    fn independent_connections_share_marks_without_lost_updates() {
        let dir = crate::test_support::TestDir::new();
        let first = Store::open(&dir.0).unwrap();
        let second = Store::open(&dir.0).unwrap();
        for (store, key) in [(&first, 'a'), (&second, 'b')] {
            store
                .set_mark(&Mark {
                    key,
                    path: "/tmp/shared.pdf".into(),
                    title: "Shared".into(),
                    position: Position::default(),
                })
                .unwrap();
        }
        assert_eq!(first.marks().unwrap().len(), 2);
        assert_eq!(second.marks().unwrap().len(), 2);
        first.delete_mark('a').unwrap();
        assert_eq!(second.marks().unwrap()[0].key, 'b');
    }
}
