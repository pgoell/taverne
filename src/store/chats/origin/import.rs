use std::time::{Duration, UNIX_EPOCH};

use crate::format::chat::Timestamp;
use crate::format::import::{self, Names, Source};
use crate::store::characters::humanized_time;
use crate::store::chats::{ChatError, Chats, Folder};
use crate::store::data_dir::safe_name;

impl Chats {
    /// Imports the chats `text` holds into `chats/<card>`, as SillyTavern's
    /// `/api/chats/import` does
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L771>),
    /// and answers the names the new chats got: `<card_name> - <now> imported`,
    /// with `<now>` as `humanizedDateTime` writes it. The names pass through
    /// the file name filter first, falling back on `User` and `Character`, so
    /// the messages carry them that way too. Where SillyTavern writes two
    /// chats of one file over each other, the second here gets ` (1)` behind
    /// its name.
    ///
    /// Fails with [`ChatError::Import`], and writes nothing, when the file is
    /// no chat SillyTavern imports.
    pub fn import(
        &self,
        card: &str,
        card_name: &str,
        text: &str,
        source: Source,
        names: Names<'_>,
        now: Timestamp,
    ) -> Result<Vec<String>, ChatError> {
        let user = safe_name(names.user).unwrap_or_else(|| "User".to_owned());
        let character = safe_name(names.character).unwrap_or_else(|| "Character".to_owned());
        let names = Names {
            user: &user,
            character: &character,
        };
        let bodies = import::convert(text, source, names, now)?;
        let card_name = safe_name(card_name).unwrap_or_else(|| "Character".to_owned());
        let base = format!("{card_name} - {} imported", humanized(now));
        self.put_all(Folder::Card(card), &base, &bodies)
    }

    /// Imports `text` as a new chat of the `group chats` folder, named for
    /// `now`, as SillyTavern's `/api/chats/group/import` does, which copies
    /// the file without reading it
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L751>).
    /// Answers the chat's name.
    pub(in crate::store::chats) fn import_group(
        &self,
        text: &str,
        now: Timestamp,
    ) -> Result<String, ChatError> {
        let _writing = self.writing();
        let (name, _revision) = self.put_new(Folder::Group, &humanized(now), text)?;
        Ok(name)
    }

    /// Writes each body as a new chat named `base`, or `base (<n>)` when that
    /// is taken, as `getUniqueName` numbers a name.
    fn put_all(
        &self,
        folder: Folder<'_>,
        base: &str,
        bodies: &[String],
    ) -> Result<Vec<String>, ChatError> {
        let _writing = self.writing();
        let mut taken = self.names(folder)?;
        let mut made = Vec::new();
        for body in bodies {
            let name = (0..)
                .map(|turn| match turn {
                    0 => base.to_owned(),
                    _ => format!("{base} ({turn})"),
                })
                .find(|name| !taken.contains(name))
                .unwrap_or_else(|| base.to_owned());
            let (name, _revision) = self.put_new(folder, &name, body)?;
            taken.push(name.clone());
            made.push(name);
        }
        Ok(made)
    }
}

fn humanized(now: Timestamp) -> String {
    let millis = u64::try_from(now.unix_millis()).unwrap_or_default();
    humanized_time(UNIX_EPOCH + Duration::from_millis(millis))
}
