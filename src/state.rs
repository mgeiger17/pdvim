use crate::geometry::Position;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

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
pub struct Bookmark {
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
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS documents (
                path TEXT PRIMARY KEY, title TEXT NOT NULL, accessed INTEGER NOT NULL,
                page INTEGER NOT NULL DEFAULT 0, fraction REAL NOT NULL DEFAULT 0,
                horizontal REAL NOT NULL DEFAULT 0, zoom REAL NOT NULL DEFAULT 1, rotation INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS bookmarks (
                key TEXT PRIMARY KEY, path TEXT NOT NULL, title TEXT NOT NULL,
                page INTEGER NOT NULL, fraction REAL NOT NULL, horizontal REAL NOT NULL,
                zoom REAL NOT NULL, rotation INTEGER NOT NULL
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
    pub fn set_bookmark(&self, b: &Bookmark) -> Result<()> {
        let p = b.position;
        self.db.execute("INSERT INTO bookmarks VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(key) DO UPDATE SET path=excluded.path,title=excluded.title,page=excluded.page,
            fraction=excluded.fraction,horizontal=excluded.horizontal,zoom=excluded.zoom,rotation=excluded.rotation",
            params![b.key.to_string(),b.path.to_string_lossy(),b.title,p.page as i64,p.fraction,p.horizontal,p.zoom,p.rotation])?;
        Ok(())
    }
    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        let mut q = self.db.prepare("SELECT key,path,title,page,fraction,horizontal,zoom,rotation FROM bookmarks ORDER BY key")?;
        Ok(q.query_map([], |r| {
            Ok(Bookmark {
                key: r.get::<_, String>(0)?.chars().next().unwrap_or('?'),
                path: PathBuf::from(r.get::<_, String>(1)?),
                title: r.get(2)?,
                position: read_position(r, 3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn delete_bookmark(&self, key: char) -> Result<bool> {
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
    fn state_round_trip_and_global_bookmarks() {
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
        let mut b = Bookmark {
            key: 'a',
            path: p.into(),
            title: "A".into(),
            position,
        };
        s.set_bookmark(&b).unwrap();
        b.path = "/tmp/b.pdf".into();
        s.set_bookmark(&b).unwrap();
        let bookmarks = s.bookmarks().unwrap();
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].path, b.path);
        assert!(s.delete_bookmark('a').unwrap());
        assert!(!s.delete_bookmark('a').unwrap());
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
    fn independent_connections_share_bookmarks_without_lost_updates() {
        let dir = crate::test_support::TestDir::new();
        let first = Store::open(&dir.0).unwrap();
        let second = Store::open(&dir.0).unwrap();
        for (store, key) in [(&first, 'a'), (&second, 'b')] {
            store
                .set_bookmark(&Bookmark {
                    key,
                    path: "/tmp/shared.pdf".into(),
                    title: "Shared".into(),
                    position: Position::default(),
                })
                .unwrap();
        }
        assert_eq!(first.bookmarks().unwrap().len(), 2);
        assert_eq!(second.bookmarks().unwrap().len(), 2);
        first.delete_bookmark('a').unwrap();
        assert_eq!(second.bookmarks().unwrap()[0].key, 'b');
    }
}
