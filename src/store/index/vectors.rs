use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior, params, params_from_iter};

use super::IndexError;
use crate::store::data_dir::DataDir;

/// Bumped whenever [`SCHEMA`] changes; a store of another version is emptied,
/// and the next query fills it again.
const VERSION: i64 = 1;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS item (
        model TEXT NOT NULL,
        collection TEXT NOT NULL,
        hash INTEGER NOT NULL,
        idx INTEGER NOT NULL,
        text TEXT NOT NULL,
        vector BLOB NOT NULL
    );
    CREATE INDEX IF NOT EXISTS item_hash ON item (model, collection, hash);
    CREATE INDEX IF NOT EXISTS item_collection ON item (collection);
";

/// How long a write waits for another one to finish before it gives up.
const BUSY: Duration = Duration::from_secs(5);

/// One piece of text a collection holds: a message, a chunk of one, a chunk
/// of a file or a lorebook entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// What the item is known by in its collection. Every chunk of one message
    /// shares the message's hash, so a query finds the message.
    pub hash: i64,
    /// Where the item stands among its collection's: a chunk's place in its
    /// file, an entry's id in its book.
    pub index: i64,
    pub text: String,
}

/// An item a query found, and how close it came.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub collection: String,
    pub item: Item,
    /// The cosine similarity of the item's embedding to the query's.
    pub score: f32,
}

/// The embeddings of taverne's vector storage, in a SQLite file beside the
/// index. Each item belongs to a collection and was embedded by one model, and
/// only the items of the model asked for are ever read, so a change of model
/// starts its collections empty rather than mixing embeddings that cannot be
/// compared.
///
/// The store and its clones keep one connection open, and each call opens
/// the file afresh when it is no longer the file that connection has, so
/// deleting it while the server runs is safe: the next call starts an empty
/// store, which the next query fills.
#[derive(Clone, Debug)]
pub struct Vectors {
    path: PathBuf,
    max_vectors: Option<usize>,
    open: Arc<Mutex<Option<Open>>>,
}

#[derive(Debug)]
struct Open {
    db: Connection,
    file: (u64, u64),
}

impl Vectors {
    pub fn new(data: &DataDir) -> Self {
        Self {
            path: data.vectors(),
            max_vectors: data.max_vectors(),
            open: Arc::default(),
        }
    }

    /// Runs `work` against this store on Tokio's blocking thread pool so
    /// SQLite I/O and cosine scans do not stall async worker threads.
    pub async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(Self) -> Result<T, IndexError> + Send + 'static,
    ) -> Result<T, IndexError> {
        let store = self.clone();
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || work(store))
            .await
            .map_err(|source| IndexError::Io {
                path,
                source: io::Error::other(source),
            })?
    }

    /// The hashes `collection` holds for `model`.
    pub fn hashes(&self, model: &str, collection: &str) -> Result<HashSet<i64>, IndexError> {
        self.with(|db| {
            let mut statement = db.prepare_cached(
                "SELECT DISTINCT hash FROM item WHERE model = ?1 AND collection = ?2",
            )?;
            let hashes = statement
                .query_map(params![model, collection], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            Ok(hashes)
        })
    }

    /// Adds `items` with their embeddings to `collection`.
    pub fn insert(
        &self,
        model: &str,
        collection: &str,
        items: &[(Item, Vec<f32>)],
    ) -> Result<(), IndexError> {
        self.with(|db| {
            let transaction = if self.max_vectors.is_some() {
                db.transaction_with_behavior(TransactionBehavior::Immediate)?
            } else {
                db.transaction()?
            };
            if let Some(limit) = self.max_vectors {
                let existing = usize::try_from(transaction.query_row(
                    "SELECT COUNT(*) FROM item",
                    [],
                    |row| row.get::<_, i64>(0),
                )?)
                .unwrap_or(usize::MAX);
                if existing.saturating_add(items.len()) > limit {
                    return Err(IndexError::VectorLimitExceeded { limit });
                }
            }
            {
                let mut statement = transaction.prepare_cached(
                    "INSERT INTO item (model, collection, hash, idx, text, vector)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?;
                for (item, vector) in items {
                    statement.execute(params![
                        model,
                        collection,
                        item.hash,
                        item.index,
                        item.text,
                        bytes(vector),
                    ])?;
                }
            }
            transaction.commit()?;
            Ok(())
        })
    }

    /// Takes the items of `hashes` out of `collection`.
    pub fn remove(&self, model: &str, collection: &str, hashes: &[i64]) -> Result<(), IndexError> {
        self.with(|db| {
            let transaction = db.transaction()?;
            {
                let mut statement = transaction.prepare_cached(
                    "DELETE FROM item WHERE model = ?1 AND collection = ?2 AND hash = ?3",
                )?;
                for hash in hashes {
                    statement.execute(params![model, collection, hash])?;
                }
            }
            transaction.commit()?;
            Ok(())
        })
    }

    /// Empties `collection` for every model, as when the file it was made of
    /// is deleted.
    pub fn purge(&self, collection: &str) -> Result<(), IndexError> {
        self.with(|db| {
            db.execute("DELETE FROM item WHERE collection = ?1", [collection])?;
            Ok(())
        })
    }

    /// All embeddings stored for `model` and `collection`, keyed by item text
    /// (with the newest inserted row winning when an item was re-embedded).
    pub fn collection_vectors(
        &self,
        model: &str,
        collection: &str,
    ) -> Result<HashMap<String, Vec<f32>>, IndexError> {
        self.with(|db| {
            let mut statement = db.prepare_cached(
                "SELECT text, vector FROM item WHERE model = ?1 AND collection = ?2 ORDER BY rowid ASC",
            )?;
            let mut rows = statement.query(params![model, collection])?;
            let mut out = HashMap::new();
            while let Some(row) = rows.next()? {
                let text: String = row.get(0)?;
                out.insert(text, floats(row.get_ref(1)?.as_blob().map_err(rusqlite::Error::from)?));
            }
            Ok(out)
        })
    }

    /// The `top` items of `collections` closest to `vector`, closest first,
    /// leaving out any that scores under `threshold`. The collections are
    /// weighed together, as SillyTavern's multi-collection query does, so
    /// one collection may take every place; of items that score the same,
    /// the one stored first comes first.
    pub fn query(
        &self,
        model: &str,
        collections: &[String],
        vector: &[f32],
        top: usize,
        threshold: f32,
    ) -> Result<Vec<Found>, IndexError> {
        if collections.is_empty() || top == 0 {
            return Ok(Vec::new());
        }
        let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
        self.with(|db| {
            let marks = vec!["?"; collections.len()].join(", ");
            let mut statement = db.prepare_cached(&format!(
                "SELECT collection, hash, idx, text, vector FROM item
                 WHERE model = ? AND collection IN ({marks})"
            ))?;
            let arguments = std::iter::once(model).chain(collections.iter().map(String::as_str));
            let mut found: Vec<Found> = Vec::with_capacity(top);
            let mut rows = statement.query(params_from_iter(arguments))?;
            while let Some(row) = rows.next()? {
                let score = cosine_to(
                    vector,
                    norm,
                    row.get_ref(4)?.as_blob().map_err(rusqlite::Error::from)?,
                );
                if score < threshold || !make_room(&mut found, top, score) {
                    continue;
                }
                found.push(Found {
                    collection: row.get(0)?,
                    item: Item {
                        hash: row.get(1)?,
                        index: row.get(2)?,
                        text: row.get(3)?,
                    },
                    score,
                });
            }
            found.sort_by(|a, b| b.score.total_cmp(&a.score));
            Ok(found)
        })
    }

    /// Runs `work` on the kept connection, opened again first when the file
    /// is no longer the one it has, and dropped when `work` fails, so that a
    /// file spoiled in place is replaced by the next call.
    fn with<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
    ) -> Result<T, IndexError> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let current = fs::metadata(&self.path).ok().map(|meta| identity(&meta));
        let kept = match open.take() {
            Some(kept) if Some(kept.file) == current => kept,
            _ => {
                let db = self.reopen()?;
                let file = fs::metadata(&self.path).map_err(|source| IndexError::Io {
                    path: self.path.clone(),
                    source,
                })?;
                Open {
                    db,
                    file: identity(&file),
                }
            }
        };
        let done = work(&mut open.insert(kept).db);
        if done.is_err() {
            *open = None;
        }
        done
    }

    fn reopen(&self) -> Result<Connection, IndexError> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(|source| IndexError::Io {
                path: folder.to_path_buf(),
                source,
            })?;
        }
        match ready(&self.path) {
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == rusqlite::ErrorCode::NotADatabase =>
            {
                fs::remove_file(&self.path).map_err(|source| IndexError::Io {
                    path: self.path.clone(),
                    source,
                })?;
                Ok(ready(&self.path)?)
            }
            opened => Ok(opened?),
        }
    }
}

fn ready(path: &std::path::Path) -> Result<Connection, rusqlite::Error> {
    let db = Connection::open(path)?;
    db.busy_timeout(BUSY)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != VERSION {
        db.execute_batch("DROP TABLE IF EXISTS item;")?;
        db.pragma_update(None, "user_version", VERSION)?;
    }
    db.execute_batch(SCHEMA)?;
    Ok(db)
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

fn bytes(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    let (fours, _) = bytes.as_chunks::<4>();
    fours.iter().map(|four| f32::from_le_bytes(*four)).collect()
}

/// Whether an item scoring `score` belongs among the `top` of `found`, which
/// holds them in the order they were stored; the weakest, the last stored of
/// those that score least, goes to make room for it.
fn make_room(found: &mut Vec<Found>, top: usize, score: f32) -> bool {
    if found.len() < top {
        return true;
    }
    let weakest = found
        .iter()
        .enumerate()
        .max_by(|a, b| b.1.score.total_cmp(&a.1.score))
        .filter(|(_, weakest)| score.total_cmp(&weakest.score).is_gt())
        .map(|(at, _)| at);
    weakest.map(|at| found.remove(at)).is_some()
}

/// The cosine similarity of `a`, whose norm is `norm`, to the embedding
/// `stored` holds, as [`cosine`] scores them.
fn cosine_to(a: &[f32], norm: f32, stored: &[u8]) -> f32 {
    let (fours, _) = stored.as_chunks::<4>();
    if a.len() != fours.len() {
        return 0.0;
    }
    let (mut dot, mut squares) = (0.0f32, 0.0f32);
    for (x, four) in a.iter().zip(fours) {
        let y = f32::from_le_bytes(*four);
        dot += x * y;
        squares += y * y;
    }
    let norms = norm * squares.sqrt();
    if norms == 0.0 { 0.0 } else { dot / norms }
}

/// The cosine similarity of two embeddings, or zero when they differ in
/// length or either is all zeros.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norms =
        a.iter().map(|x| x * x).sum::<f32>().sqrt() * b.iter().map(|y| y * y).sum::<f32>().sqrt();
    if norms == 0.0 { 0.0 } else { dot / norms }
}
