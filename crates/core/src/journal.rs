use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{Action, Item, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Done,
    Skipped,
    Failed,
    Restoring,
    Restored,
    Purged,
}

impl State {
    const ALL: [(State, &str); 7] = [
        (State::Pending, "pending"),
        (State::Done, "done"),
        (State::Skipped, "skipped"),
        (State::Failed, "failed"),
        (State::Restoring, "restoring"),
        (State::Restored, "restored"),
        (State::Purged, "purged"),
    ];

    fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(s, _)| *s == self)
            .map_or("failed", |(_, n)| n)
    }

    fn parse(name: &str) -> State {
        Self::ALL
            .iter()
            .find(|(_, n)| *n == name)
            .map_or(State::Failed, |(s, _)| *s)
    }
}

const ACTIONS: [(Action, &str); 5] = [
    (Action::Delete, "delete"),
    (Action::Quarantine, "quarantine"),
    (Action::Move, "move"),
    (Action::Copy, "copy"),
    (Action::Command, "command"),
];

pub(crate) fn action_name(action: Action) -> &'static str {
    ACTIONS
        .iter()
        .find(|(a, _)| *a == action)
        .map_or("delete", |(_, n)| n)
}

/// An unknown name reads as a delete, which is never restored or acted on.
fn parse_action(name: &str) -> Action {
    ACTIONS
        .iter()
        .find(|(_, n)| *n == name)
        .map_or(Action::Delete, |(a, _)| *a)
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: i64,
    pub plan: String,
    pub action: Action,
    pub source: PathBuf,
    /// Where the item went: quarantine slot, move or copy destination.
    pub stored: Option<PathBuf>,
    /// Alternative restore destination, while or after restoring.
    pub target: Option<PathBuf>,
    pub size: u64,
    pub state: State,
    pub detail: Option<String>,
    pub created: u64,
}

/// Written before and after every action, so an interruption can be explained.
pub struct Journal {
    db: Connection,
    dir: PathBuf,
}

impl Journal {
    /// `dir` also holds the quarantine for items on the same disk.
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(|e| crate::Error::Io(dir.into(), e))?;
        let dir = std::fs::canonicalize(dir).map_err(|e| crate::Error::Io(dir.into(), e))?;
        let db = Connection::open(dir.join("journal.sqlite"))?;
        db.execute_batch(
            "PRAGMA busy_timeout = 5000;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             CREATE TABLE IF NOT EXISTS entry (
                 id INTEGER PRIMARY KEY,
                 plan TEXT NOT NULL,
                 action TEXT NOT NULL,
                 source TEXT NOT NULL,
                 stored TEXT,
                 target TEXT,
                 size INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 detail TEXT,
                 created INTEGER NOT NULL
             );",
        )?;
        Ok(Self { db, dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn begin(&self, plan: &str, item: &Item) -> Result<i64> {
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let stored = item.destination.as_deref().map(Path::to_string_lossy);
        self.db.execute(
            "INSERT INTO entry (plan, action, source, stored, size, state, created) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6)",
            params![
                plan,
                action_name(item.action),
                item.path.to_string_lossy(),
                stored,
                item.fingerprint.size as i64,
                created as i64
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub(crate) fn begin_command(&self, plan: &str, id: &str) -> Result<i64> {
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.db.execute(
            "INSERT INTO entry (plan, action, source, size, state, created) VALUES (?1, 'command', ?2, 0, 'pending', ?3)",
            params![plan, id, created as i64],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub(crate) fn set_stored(&self, id: i64, stored: &Path) -> Result<()> {
        self.db.execute(
            "UPDATE entry SET stored = ?2 WHERE id = ?1",
            params![id, stored.to_string_lossy()],
        )?;
        Ok(())
    }

    pub(crate) fn set_target(&self, id: i64, target: &Path) -> Result<()> {
        self.db.execute(
            "UPDATE entry SET target = ?2 WHERE id = ?1",
            params![id, target.to_string_lossy()],
        )?;
        Ok(())
    }

    pub(crate) fn set_state(&self, id: i64, state: State, detail: Option<&str>) -> Result<()> {
        self.db.execute(
            "UPDATE entry SET state = ?2, detail = ?3 WHERE id = ?1",
            params![id, state.name(), detail],
        )?;
        Ok(())
    }

    fn entry(row: &Row) -> rusqlite::Result<Entry> {
        let path = |i| -> rusqlite::Result<Option<PathBuf>> {
            Ok(row.get::<_, Option<String>>(i)?.map(PathBuf::from))
        };
        Ok(Entry {
            id: row.get(0)?,
            plan: row.get(1)?,
            action: parse_action(&row.get::<_, String>(2)?),
            source: path(3)?.unwrap_or_default(),
            stored: path(4)?,
            target: path(5)?,
            size: row.get::<_, i64>(6)? as u64,
            state: State::parse(&row.get::<_, String>(7)?),
            detail: row.get(8)?,
            created: row.get::<_, i64>(9)? as u64,
        })
    }

    /// Newest first.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        let mut query = self.db.prepare("SELECT * FROM entry ORDER BY id DESC")?;
        let rows = query.query_map([], Self::entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, id: i64) -> Result<Option<Entry>> {
        let mut query = self.db.prepare("SELECT * FROM entry WHERE id = ?1")?;
        Ok(query.query_row([id], Self::entry).optional()?)
    }
}
