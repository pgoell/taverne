use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::store::data_dir::DataDir;
use crate::store::index::IndexError;
use crate::store::index::capped::capped;

const VERSION: i64 = 3;
const BUSY: Duration = Duration::from_secs(5);

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS event (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        stem TEXT NOT NULL,
        action TEXT NOT NULL,
        session_id TEXT NOT NULL,
        dwell_ms INTEGER,
        scrolled INTEGER NOT NULL DEFAULT 0,
        undone INTEGER NOT NULL DEFAULT 0,
        ts INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS event_stem ON event (stem, undone);
    CREATE INDEX IF NOT EXISTS event_session ON event (session_id, undone, id);
    CREATE INDEX IF NOT EXISTS event_active ON event (undone, id);
    CREATE TABLE IF NOT EXISTS ai_tags (
        stem TEXT PRIMARY KEY,
        profile_hash INTEGER NOT NULL,
        model TEXT NOT NULL,
        tags TEXT NOT NULL,
        summary TEXT NOT NULL DEFAULT '',
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS meta (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
";

/// A user interaction logged from the Discover swipe deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = discover::EventAction)]
pub enum Action {
    Pass,
    Chat,
    Fav,
    Delete,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Chat => "chat",
            Self::Fav => "fav",
            Self::Delete => "delete",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pass" => Some(Self::Pass),
            "chat" => Some(Self::Chat),
            "fav" => Some(Self::Fav),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

/// A new Discover interaction to persist.
#[derive(Clone, Debug)]
pub struct NewEvent {
    pub stem: String,
    pub action: Action,
    pub session_id: String,
    pub dwell_ms: Option<i64>,
    pub scrolled: bool,
    pub ts_ms: i64,
}

/// One persisted non-undone Discover interaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventRecord {
    pub id: i64,
    pub stem: String,
    pub action: Action,
    pub session_id: String,
    pub dwell_ms: Option<i64>,
    pub scrolled: bool,
    pub ts_ms: i64,
}

/// Canonical AI-generated tags and one-line hook cached per card stem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiTagRecord {
    pub stem: String,
    pub profile_hash: i64,
    pub model: String,
    pub tags: Vec<String>,
    pub summary: String,
    pub updated_at_ms: i64,
}

#[derive(Debug)]
struct Open {
    db: Connection,
    file: Option<(u64, u64)>,
}

/// Durable SQLite store for Discover feedback events and AI-generated tags.
/// Unlike the disposable index cache, schema upgrades migrate in place so swipe
/// history is preserved.
#[derive(Clone, Debug)]
pub struct DiscoverStore {
    path: PathBuf,
    data: DataDir,
    db: Arc<Mutex<Option<Open>>>,
}

impl DiscoverStore {
    pub fn new(data: &DataDir) -> Self {
        Self {
            path: data.discover(),
            data: data.clone(),
            db: Arc::default(),
        }
    }

    /// Appends one interaction event and returns its row id for undo.
    pub fn record_event(&self, event: &NewEvent) -> Result<i64, IndexError> {
        self.write(|db| {
            db.execute(
                "INSERT INTO event (stem, action, session_id, dwell_ms, scrolled, undone, ts)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
                params![
                    event.stem,
                    event.action.as_str(),
                    event.session_id,
                    event.dwell_ms,
                    i64::from(event.scrolled),
                    event.ts_ms,
                ],
            )?;
            Ok(db.last_insert_rowid())
        })
    }

    /// Marks event `id` undone so it no longer influences ranking or cooldowns.
    pub fn undo_event(&self, id: i64) -> Result<bool, IndexError> {
        self.write(|db| {
            let changed = db.execute(
                "UPDATE event SET undone = 1 WHERE id = ?1 AND undone = 0",
                params![id],
            )?;
            Ok(changed > 0)
        })
    }

    /// All active (non-undone) events, oldest first.
    pub fn active_events(&self) -> Result<Vec<EventRecord>, IndexError> {
        self.with(|db| {
            let mut statement = db.prepare_cached(
                "SELECT id, stem, action, session_id, dwell_ms, scrolled, ts
                 FROM event WHERE undone = 0 ORDER BY id ASC",
            )?;
            let mut rows = statement.query([])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                let raw_action: String = row.get(2)?;
                let Some(action) = Action::parse(&raw_action) else {
                    continue;
                };
                out.push(EventRecord {
                    id: row.get(0)?,
                    stem: row.get(1)?,
                    action,
                    session_id: row.get(3)?,
                    dwell_ms: row.get(4)?,
                    scrolled: row.get::<_, i64>(5)? != 0,
                    ts_ms: row.get(6)?,
                });
            }
            Ok(out)
        })
    }

    /// Deletes every logged swipe event, resetting learned swipe state.
    pub fn clear_events(&self) -> Result<usize, IndexError> {
        self.write(|db| Ok(db.execute("DELETE FROM event", [])?))
    }

    /// Inserts or replaces AI-generated tags for a batch of cards atomically.
    pub fn upsert_ai_tags(&self, records: &[AiTagRecord]) -> Result<(), IndexError> {
        if records.is_empty() {
            return Ok(());
        }
        self.write(|db| {
            let tx = db.transaction()?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT OR REPLACE INTO ai_tags
                        (stem, profile_hash, model, tags, summary, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?;
                for record in records {
                    let encoded =
                        serde_json::to_string(&record.tags).unwrap_or_else(|_| "[]".into());
                    stmt.execute(params![
                        record.stem,
                        record.profile_hash,
                        record.model,
                        encoded,
                        record.summary,
                        record.updated_at_ms,
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// All cached AI tag records keyed by card stem.
    pub fn all_ai_tags(&self) -> Result<HashMap<String, AiTagRecord>, IndexError> {
        self.with(|db| {
            let mut stmt = db.prepare_cached(
                "SELECT stem, profile_hash, model, tags, summary, updated_at FROM ai_tags",
            )?;
            let mut rows = stmt.query([])?;
            let mut out = HashMap::new();
            while let Some(row) = rows.next()? {
                let stem: String = row.get(0)?;
                let tags_json: String = row.get(3)?;
                let tags = serde_json::from_str(&tags_json).unwrap_or_default();
                out.insert(
                    stem.clone(),
                    AiTagRecord {
                        stem,
                        profile_hash: row.get(1)?,
                        model: row.get(2)?,
                        tags,
                        summary: row.get(4)?,
                        updated_at_ms: row.get(5)?,
                    },
                );
            }
            Ok(out)
        })
    }

    /// Reads a persisted Discover setting value by key.
    pub fn get_meta(&self, key: &str) -> Result<Option<String>, IndexError> {
        self.with(|db| {
            Ok(db
                .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
                    row.get(0)
                })
                .optional()?)
        })
    }

    /// Persists a Discover setting value by key.
    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), IndexError> {
        self.write(|db| {
            db.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
            Ok(())
        })
    }

    /// Removes a persisted Discover setting key.
    pub fn delete_meta(&self, key: &str) -> Result<(), IndexError> {
        self.write(|db| {
            db.execute("DELETE FROM meta WHERE key = ?1", [key])?;
            Ok(())
        })
    }

    fn write<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        self.with(|db| capped(&self.data, db, work))
    }

    fn with<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let mut kept = self.db.lock().unwrap_or_else(PoisonError::into_inner);
        let on_disk = file_identity(&self.path);
        if kept
            .as_ref()
            .is_some_and(|open| open.file.is_some() && open.file != on_disk)
        {
            *kept = None;
        }
        let open = match &mut *kept {
            Some(open) => open,
            empty => empty.insert(self.connect()?),
        };
        let result = work(&mut open.db);
        if result.is_err() {
            *kept = None;
        }
        result
    }

    fn connect(&self) -> Result<Open, IndexError> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(|source| IndexError::Io {
                path: folder.to_path_buf(),
                source,
            })?;
        }
        let db = open_migrated(&self.path)?;
        Ok(Open {
            db,
            file: file_identity(&self.path),
        })
    }
}

fn file_identity(path: &Path) -> Option<(u64, u64)> {
    fs::metadata(path).ok().map(|meta| identity(&meta))
}

#[cfg(unix)]
fn identity(file: &fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (file.dev(), file.ino())
}

#[cfg(not(unix))]
fn identity(_file: &fs::Metadata) -> (u64, u64) {
    (0, 0)
}

fn open_migrated(path: &Path) -> Result<Connection, rusqlite::Error> {
    let db = Connection::open(path)?;
    db.busy_timeout(BUSY)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < VERSION {
        db.execute_batch(SCHEMA)?;
        db.pragma_update(None, "user_version", VERSION)?;
    }
    Ok(db)
}
