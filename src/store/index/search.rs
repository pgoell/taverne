use std::collections::HashMap;

use rusqlite::{Connection, Rows, params};

use super::refresh::Known;
use super::{Hit, IndexError, Owner, stem};
use crate::store::chats::Groups;
use crate::store::data_dir::DataDir;

pub(super) fn search_in(
    db: &Connection,
    data: &DataDir,
    known: &Known,
    words: &str,
    wanted_owner: Option<&Owner>,
    wanted_chat: Option<&str>,
    limit: usize,
) -> Result<Vec<Hit>, IndexError> {
    let Some(query) = fts_query(words) else {
        return Ok(Vec::new());
    };
    let mut owners = None;
    if wanted_owner.is_none() && wanted_chat.is_none() {
        let mut found = db.prepare_cached(
            "SELECT chat.in_group, chat.card, chat.file, message.rowid, message.text
             FROM message JOIN chat ON chat.id = message.rowid >> 32
             WHERE message MATCH ?1 ORDER BY message.rowid DESC",
        )?;
        let mut rows = found.query(params![query])?;
        return collect_hits(data, &mut rows, &mut owners, limit);
    }
    if let Some(Owner::Group(_)) = wanted_owner {
        owners = Some(group_of_chat(data)?);
    }
    let chats = known.chat_ids(|group, card, file| {
        let chat = stem(file, ".jsonl");
        wanted_chat.is_none_or(|wanted| chat == wanted)
            && match wanted_owner {
                None => true,
                Some(Owner::Card(wanted)) => !group && card == wanted,
                Some(Owner::Group(wanted)) => {
                    group
                        && owners
                            .as_ref()
                            .and_then(|map| map.get(&chat))
                            .is_some_and(|id| id == wanted)
                }
            }
    });
    let mut found = db.prepare_cached(
        "SELECT chat.in_group, chat.card, chat.file, message.rowid, message.text
         FROM message JOIN chat ON chat.id = ?2
         WHERE message MATCH ?1 AND message.rowid BETWEEN ?2 << 32 AND (?2 << 32) | 4294967295
         ORDER BY message.rowid DESC",
    )?;
    let mut hits = Vec::new();
    for id in chats {
        if hits.len() >= limit {
            break;
        }
        let mut rows = found.query(params![query, id])?;
        hits.extend(collect_hits(
            data,
            &mut rows,
            &mut owners,
            limit - hits.len(),
        )?);
    }
    Ok(hits)
}

/// The hits `rows` holds, at most `limit` of them, each with its owner. A
/// group chat that no group names is left out.
fn collect_hits(
    data: &DataDir,
    rows: &mut Rows<'_>,
    owners: &mut Option<HashMap<String, String>>,
    limit: usize,
) -> Result<Vec<Hit>, IndexError> {
    let mut hits = Vec::new();
    while hits.len() < limit {
        let Some(row) = rows.next()? else {
            break;
        };
        let chat = stem(&row.get::<_, String>(2)?, ".jsonl");
        let owner = if row.get(0)? {
            if owners.is_none() {
                *owners = Some(group_of_chat(data)?);
            }
            let Some(id) = owners.as_ref().and_then(|map| map.get(&chat)) else {
                continue;
            };
            Owner::Group(id.clone())
        } else {
            Owner::Card(row.get(1)?)
        };
        hits.push(Hit {
            owner,
            chat,
            message: usize::try_from(row.get::<_, i64>(3)? & 0xffff_ffff).unwrap_or_default(),
            text: row.get(4)?,
        });
    }
    Ok(hits)
}

/// Which group each group chat belongs to: the first group, by file name,
/// whose `chats` names it.
fn group_of_chat(data: &DataDir) -> Result<HashMap<String, String>, IndexError> {
    let mut owners = HashMap::new();
    for group in Groups::new(data.clone()).stored()? {
        for chat in group.chats() {
            owners
                .entry(chat.to_owned())
                .or_insert_with(|| group.id().to_owned());
        }
    }
    Ok(owners)
}

/// `words` as an FTS5 query that wants every word: each one a quoted string,
/// with its own quotes doubled, so that nothing in it reads as syntax
/// (<https://www.sqlite.org/fts5.html#full_text_query_syntax>).
fn fts_query(words: &str) -> Option<String> {
    let quoted: Vec<String> = words
        .split_whitespace()
        .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
        .collect();
    (!quoted.is_empty()).then(|| quoted.join(" "))
}
