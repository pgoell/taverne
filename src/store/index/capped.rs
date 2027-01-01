use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior};

use super::IndexError;
use crate::store::data_dir::{DataDir, Held};

/// The first shared-memory page of SQLite's WAL index
/// (<https://www.sqlite.org/walformat.html#the_wal_index_file>).
const WAL_INDEX_PAGE: u64 = 32 * 1024;

/// What the write-ahead log adds to each page it holds
/// (<https://www.sqlite.org/fileformat2.html#the_write_ahead_log>).
const FRAME_HEADER: u64 = 24;

pub(super) fn open(
    data: &DataDir,
    path: &Path,
    migrate: fn(&Connection, i64) -> rusqlite::Result<()>,
) -> Result<Connection, IndexError> {
    let mut held = data.hold_quota();
    if let Some(quota) = &mut held
        && !path.exists()
        && quota.room_for_store()?.unwrap_or_default() < WAL_INDEX_PAGE
    {
        return Err(quota.exceeded().into());
    }
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    let version = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    capped(held, &mut db, |db| Ok(migrate(db, version)?))?;
    Ok(db)
}

/// Runs `work` in one transaction on the store `db` has open under
/// `_taverne`, so that the store grows no further than the data folder's disk
/// quota leaves room for. A refused write is rolled back whole, and a
/// committed one never answers that the quota is spent. A full store can still
/// be emptied and reused within the pages it already has.
///
/// The write-ahead log counts against the quota too, and SQLite keeps it at
/// its largest size. If a reader prevents truncation, the log must fit in the
/// store's budget with this write in it
/// (<https://www.sqlite.org/pragma.html#pragma_wal_checkpoint>). A reader that
/// comes while `work` runs can hold the log of that one write past the budget;
/// the next write then finds it there.
pub(super) fn capped<T>(
    held: Option<Held<'_>>,
    db: &mut Connection,
    work: impl FnOnce(&Connection) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    let Some(mut quota) = held else {
        let transaction = begin(db)?;
        let done = work(&transaction)?;
        transaction.commit()?;
        return Ok(done);
    };
    let unpinned = empty_log(db)? && log_can_be_emptied(db)?;
    let room = quota.room_for_store()?;
    if !unpinned && room.is_none() {
        return Err(quota.exceeded().into());
    }
    let pragma = |name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    let page_size = pragma("page_size")?;
    let room = i64::try_from(room.unwrap_or_default()).unwrap_or(i64::MAX);
    let pages = pragma("page_count")?.saturating_add(room / page_size);
    db.pragma_update(None, "max_page_count", pages)?;
    let transaction = begin(db)?;
    let done = work(&transaction)
        .and_then(|done| {
            if !unpinned {
                transaction.cache_flush()?;
                let commit = page_size.unsigned_abs() + FRAME_HEADER;
                if quota.room_for_store()?.is_none_or(|room| room < commit) {
                    return Err(quota.exceeded().into());
                }
            }
            transaction.commit()?;
            Ok(done)
        })
        .map_err(|error| match error {
            IndexError::Sqlite(rusqlite::Error::SqliteFailure(failure, _))
                if failure.code == ErrorCode::DiskFull =>
            {
                quota.exceeded().into()
            }
            other => other,
        })?;
    if unpinned {
        let _next_write_tries_again = empty_log(db);
    }
    Ok(done)
}

fn begin(db: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    db.transaction_with_behavior(TransactionBehavior::Immediate)
}

/// Whether no reader pins the log. A reader that began while the log was empty
/// shows only once the log holds a frame to copy back
/// (<https://www.sqlite.org/walformat.html#wal_locks>), so this commits page 1
/// unchanged to give it one.
fn log_can_be_emptied(db: &mut Connection) -> rusqlite::Result<bool> {
    let transaction = begin(db)?;
    let version: i64 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    transaction.pragma_update(None, "user_version", version)?;
    transaction.commit()?;
    empty_log(db)
}

fn empty_log(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
        let busy: i64 = row.get(0)?;
        let log: i64 = row.get(1)?;
        let checkpointed: i64 = row.get(2)?;
        Ok(busy == 0 && log == 0 && checkpointed == 0)
    })
}
