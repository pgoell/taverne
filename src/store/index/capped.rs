use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode};

use super::IndexError;
use crate::store::data_dir::{DataDir, Held};

/// The first shared-memory page of SQLite's WAL index
/// (<https://www.sqlite.org/walformat.html#the_wal_index_file>).
const WAL_INDEX_PAGE: u64 = 32 * 1024;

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
    capped(held, &mut db, |db| {
        let tx = db.transaction()?;
        migrate(&tx, version)?;
        tx.commit()?;
        Ok(())
    })?;
    Ok(db)
}

/// Runs `work`, a write to the store `db` has open under `_taverne`, so that
/// the store grows no further than the data folder's disk quota leaves room
/// for. SQLite rolls back writes past the page limit. A full store can
/// still be emptied and reused within the pages it already has.
///
/// The write-ahead log counts against the quota too, and SQLite keeps it at
/// its largest size. If a reader prevents truncation, the remaining log
/// must fit in the store's budget too
/// (<https://www.sqlite.org/pragma.html#pragma_wal_checkpoint>).
pub(super) fn capped<T>(
    held: Option<Held<'_>>,
    db: &mut Connection,
    work: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    let Some(mut quota) = held else {
        return work(db);
    };
    let truncated = empty_log(db)?;
    let room = quota.room_for_store()?;
    if !truncated && room.is_none() {
        return Err(quota.exceeded().into());
    }
    let pragma = |name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    let room = i64::try_from(room.unwrap_or_default()).unwrap_or(i64::MAX);
    let pages = pragma("page_count")?.saturating_add(room / pragma("page_size")?);
    db.pragma_update(None, "max_page_count", pages)?;
    let done = work(db);
    let truncated = empty_log(db);
    let result = done.map_err(|error| match error {
        IndexError::Sqlite(rusqlite::Error::SqliteFailure(failure, _))
            if failure.code == ErrorCode::DiskFull =>
        {
            quota.exceeded().into()
        }
        other => other,
    })?;
    if !truncated? && quota.room_for_store()?.is_none() {
        return Err(quota.exceeded().into());
    }
    Ok(result)
}

fn empty_log(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
        let busy: i64 = row.get(0)?;
        let log: i64 = row.get(1)?;
        let checkpointed: i64 = row.get(2)?;
        Ok(busy == 0 && log == 0 && checkpointed == 0)
    })
}
