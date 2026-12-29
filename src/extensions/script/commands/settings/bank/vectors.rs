use serde_json::Value as Json;

use super::super::{Command, change, given, refused, settings, switch as flag};
use super::{Shelf, every, url_of};
use crate::extensions::script::commands::{Act, Call};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{Value, from_json, number, written};
use crate::prompt::injection::vectors::bank::{BankFile, disabled};
use crate::prompt::injection::vectors::recall::{Memory, file_collection};
use crate::prompt::injection::vectors::settings::{Files, Settings as Vectors, Source, view};
use crate::provider::chat::openrouter::embeddings::Embeddings;
use crate::store::data_dir::attachments::Attachments;
use crate::store::index::vectors::{Found, Vectors as Store};

/// Where `settings.json` keeps the vector storage settings.
const VECTORS: &str = "vectors";

/// The vector storage: embedding the Data Bank, dropping what was embedded,
/// searching it, and the settings that say how much a query brings back.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["db-ingest", "databank-ingest", "data-bank-ingest"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(|call| Box::pin(ingest(call))),
    },
    Command {
        names: &["db-purge", "databank-purge", "data-bank-purge"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(|call| Box::pin(purge(call))),
    },
    Command {
        names: &["db-search", "databank-search", "data-bank-search"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(|call| Box::pin(search(call))),
    },
    Command {
        names: &["vector-threshold"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(threshold),
    },
    Command {
        names: &["vector-query"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(query),
    },
    Command {
        names: &["vector-max-entries"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(max_entries),
    },
    Command {
        names: &["vector-chats-state"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(chats_state),
    },
    Command {
        names: &["vector-files-state"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(files_state),
    },
    Command {
        names: &["vector-worldinfo-state"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(lore_state),
    },
];

/// `/db-ingest` embeds every file of the Data Bank that the storage does not
/// hold yet. It answers nothing.
async fn ingest(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let _collections = embedded(call, None).await?;
    Ok(Value::default())
}

/// `/db-purge` drops what the storage holds of every file of the Data Bank,
/// so that the next query embeds them afresh. It answers nothing.
async fn purge(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    for entry in every(call)? {
        forget(call, &url_of(&entry)).await;
    }
    Ok(Value::default())
}

/// `/db-search a lost sword` answers the URLs of the files of the Data Bank
/// whose text comes closest, as a JSON array, and `return=chunks` the text of
/// the chunks themselves. `threshold=` and `count=` stand in for the
/// settings' own, and `source=` searches one shelf alone.
async fn search(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let wanted = call.text();
    if wanted.trim().is_empty() {
        return Err(Error::refused("/db-search needs something to search for"));
    }
    let held = settings(call)?;
    let read = Vectors::read(&held);
    let files = Files::read(&held);
    let threshold = clamped(call.named.text("threshold").as_deref())
        .unwrap_or_else(|| f64::from(read.score_threshold));
    let count = counted(call.named.text("count").as_deref()).unwrap_or(files.chunk_count);
    let shelf = Shelf::asked(call);
    let bank = banked(call, shelf)?;
    let collections = embedded(call, shelf).await?;
    let parts = Parts::of(call, &read.source)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the store keeps the scores as f32, so the threshold is compared as one"
    )]
    let found = call
        .run
        .sink()
        .pause(
            parts
                .memory(&read)
                .search(&collections, &wanted, count, threshold as f32),
        )
        .await
        .map_err(refused)?;
    if call.named.text("return").as_deref() == Some("chunks") {
        let mut text = String::new();
        for collection in &collections {
            let mut chunks: Vec<&Found> = found
                .iter()
                .filter(|hit| &hit.collection == collection)
                .collect();
            chunks.sort_by_key(|hit| hit.item.index);
            for chunk in chunks {
                text.push_str(&chunk.item.text);
                text.push('\n');
            }
            if !text.is_empty() {
                text.push('\n');
            }
        }
        return Ok(Value::Text(text));
    }
    let urls: Vec<Json> = bank
        .iter()
        .filter(|file| {
            found
                .iter()
                .any(|hit| hit.collection == file_collection(&file.url))
        })
        .map(|file| Json::String(file.url.clone()))
        .collect();
    Ok(Value::Text(Json::Array(urls).to_string()))
}

/// `/vector-threshold 0.3` sets how close a chunk has to come to be brought
/// back, and with nothing answers what it is. A number outside `[0, 1]`
/// answers nothing and leaves it, as SillyTavern's does after its warning.
fn threshold(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    amount(call, "score_threshold", |value| {
        (0.0..=1.0).contains(&value)
    })
}

/// `/vector-query 3` sets how many of the newest messages a query is made
/// of, and with nothing answers how many it is.
fn query(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    amount(call, "query", |value| value > 0.0)
}

/// `/vector-max-entries 5` sets how many lorebook entries a query may
/// activate, and with nothing answers how many it may.
fn max_entries(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    amount(call, "max_entries", |value| value > 0.0)
}

/// `/vector-chats-state on` switches the chat memory on or off, and with
/// nothing answers whether it is on.
fn chats_state(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    flag(
        call,
        &["extension_settings", VECTORS, "enabled_chats"],
        false,
    )
}

/// `/vector-files-state on` switches the Data Bank's chunks on or off, and
/// with nothing answers whether they are on.
fn files_state(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    flag(
        call,
        &["extension_settings", VECTORS, "enabled_files"],
        false,
    )
}

/// `/vector-worldinfo-state on` switches vectorized world info on or off, and
/// with nothing answers whether it is on.
fn lore_state(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    flag(
        call,
        &["extension_settings", VECTORS, "enabled_world_info"],
        false,
    )
}

/// Reads or sets the number `extension_settings.vectors` keeps under `key`,
/// which is what the four `/vector-` settings commands do. A number `allows`
/// turns down is left alone and answers nothing, as SillyTavern's warning
/// leaves it.
fn amount(
    call: &mut Call<'_, '_>,
    key: &str,
    allows: impl Fn(f64) -> bool,
) -> Result<Value, Error> {
    let path = ["extension_settings", VECTORS, key];
    let Some(wanted) = given(call) else {
        let held = view(&settings(call)?);
        return Ok(Value::Text(
            held.get(key).map(from_json).unwrap_or_default(),
        ));
    };
    let Some(value) = number(&wanted).filter(|value| value.is_finite() && allows(*value)) else {
        return Ok(Value::default());
    };
    change(call, |settings| {
        settings.set(&path, Json::from(value));
        Ok(())
    })?;
    Ok(Value::Text(written(value)))
}

/// The Data Bank's files, on the shelf given or on all three, without the
/// ones that are switched off, which is `getDataBankAttachments(false)`.
fn banked(call: &Call<'_, '_>, shelf: Option<Shelf>) -> Result<Vec<BankFile>, Error> {
    let entries = match shelf {
        Some(shelf) => shelf.entries(call)?,
        None => every(call)?,
    };
    let off = disabled(&settings(call)?);
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let url = entry["url"].as_str()?.to_owned();
            Some(BankFile {
                url,
                name: entry["name"].as_str().unwrap_or_default().to_owned(),
                size: entry["size"]
                    .as_u64()
                    .and_then(|size| usize::try_from(size).ok())
                    .unwrap_or_default(),
            })
        })
        .filter(|file| !off.contains(&file.url))
        .collect())
}

/// Embeds the chunks the storage lacks and answers the collection of each
/// file, which is what `ingestDataBankAttachments` does.
async fn embedded(call: &mut Call<'_, '_>, shelf: Option<Shelf>) -> Result<Vec<String>, Error> {
    let held = settings(call)?;
    let read = Vectors::read(&held);
    let files = Files::read(&held);
    let bank = banked(call, shelf)?;
    let parts = Parts::of(call, &read.source)?;
    call.run
        .sink()
        .pause(parts.memory(&read).ingest(&bank, &files))
        .await
        .map_err(refused)
}

/// Every part [`Memory`] borrows, held where a command can lend them: who
/// embeds, where the chunks lie, and where the files are read from.
struct Parts {
    embeddings: Embeddings,
    store: Store,
    files: Attachments,
}

impl Parts {
    fn of(call: &Call<'_, '_>, source: &Source) -> Result<Self, Error> {
        let data = call.run.state().data();
        Ok(Self {
            embeddings: call
                .run
                .state()
                .embeddings(source)
                .map_err(Error::refused)?,
            store: Store::new(data),
            files: Attachments::new(data.clone()),
        })
    }

    fn memory<'a>(&'a self, settings: &'a Vectors) -> Memory<'a> {
        Memory {
            settings,
            embeddings: &self.embeddings,
            store: &self.store,
            files: &self.files,
        }
    }
}

/// Takes the chunks of the file at `url` out of the storage. The store is
/// rebuilt from the files, so a failure is logged rather than answered.
pub(super) async fn forget(call: &Call<'_, '_>, url: &str) {
    let collection = file_collection(url);
    if let Err(error) = Store::new(call.run.state().data())
        .run(move |store| store.purge(&collection))
        .await
    {
        tracing::warn!(%url, %error, "a file's chunks stay in the vector storage");
    }
}

/// A score as `/db-search` takes one: a number held to `[0, 1]`, and `None`
/// for text that is no number, which is SillyTavern's `clamp`.
fn clamped(given: Option<&str>) -> Option<f64> {
    let value = number(given?.trim())?;
    (!value.is_nan()).then(|| value.clamp(0.0, 1.0))
}

/// A count as `/db-search` takes one: a whole number of 1 or more, and `None`
/// for anything else, which falls back to the settings' own.
fn counted(given: Option<&str>) -> Option<usize> {
    let value = number(given?.trim())?;
    if !value.is_finite() || value.fract() != 0.0 || value < 1.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is a whole number of 1 or more"
    )]
    Some(value as usize)
}
