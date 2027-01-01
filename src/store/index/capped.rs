use rusqlite::{Connection, ErrorCode};

use super::IndexError;
use crate::store::data_dir::{DataDir, DataDirError};

/// Runs `work`, a write to the store `db` has open under `_taverne`, so that
/// the store grows no further than the data folder's disk quota leaves room
/// for. A write past that is rolled back and fails as
/// [`DataDirError::QuotaExceeded`]; one that fits in pages the store already
/// has goes through, so a full store can still be emptied and used again.
///
/// The write-ahead log counts against the quota too, and SQLite keeps it at
/// its largest size, so it is emptied before the measuring and after the write
/// (<https://www.sqlite.org/pragma.html#pragma_wal_checkpoint>).
pub(super) fn capped<T>(
    data: &DataDir,
    db: &mut Connection,
    work: impl FnOnce(&mut Connection) -> Result<T, IndexError>,
) -> Result<T, IndexError> {
    let Some(mut quota) = data.hold_quota() else {
        return work(db);
    };
    empty_log(db)?;
    let pragma = |name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    let room = i64::try_from(quota.room_for_store()?).unwrap_or(i64::MAX);
    let pages = pragma("page_count")?.saturating_add(room / pragma("page_size")?);
    db.pragma_update(None, "max_page_count", pages)?;
    let done = work(db);
    drop(empty_log(db));
    done.map_err(|error| match error {
        IndexError::Sqlite(rusqlite::Error::SqliteFailure(failure, _))
            if failure.code == ErrorCode::DiskFull =>
        {
            DataDirError::QuotaExceeded {
                limit: quota.limit(),
            }
            .into()
        }
        other => other,
    })
}

fn empty_log(db: &Connection) -> rusqlite::Result<()> {
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
}
