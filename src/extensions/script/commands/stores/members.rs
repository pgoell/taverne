//! The commands over a group's members, as SillyTavern's `member-*` commands
//! of `public/scripts/slash-commands.js` work
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/slash-commands.js#L1881>).
//!
//! SillyTavern works on the group the user has open, so its commands answer
//! the empty string outside a group chat. A run here has no open group, so
//! `group=` names one by its id or its name, and a call without it answers the
//! empty string as SillyTavern's does.

use serde_json::Value;

use super::site;
use crate::extensions::script::commands::{Act, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value as Piped;
use crate::format::card::Card;
use crate::store::chats::Group;

/// The group's own list of members, `members`.
const MEMBERS: &str = "members";
/// The members a group does not draft for replies, `disabled_members`.
const DISABLED: &str = "disabled_members";

/// Which way `/member-up` and `/member-down` move a member.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Move {
    Up,
    Down,
}

impl Move {
    /// The place the member swaps with, or `None` at the end it is already at.
    fn swapped(self, at: usize, held: usize) -> Option<usize> {
        match self {
            Self::Up => at.checked_sub(1),
            Self::Down => (at + 1 < held).then_some(at + 1),
        }
    }
}

/// One member of a group: where it stands and which card it is.
struct Member {
    /// The member's place in the group's list, which `/member-get field=index`
    /// answers.
    index: usize,
    /// The member's avatar key, `Ada.png`.
    avatar: String,
}

const GROUP: Arg = Arg::text("group").needed();

/// The eight commands over a group's members.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["member-add", "addmember", "memberadd"],
        shape: Shape::WHOLE,
        named: &[GROUP],
        act: Act::Now(add),
    },
    Command {
        names: &["member-remove", "removemember", "memberremove"],
        shape: Shape::WHOLE,
        named: &[GROUP],
        act: Act::Now(remove),
    },
    Command {
        names: &["member-enable", "enable", "enablemember", "memberenable"],
        shape: Shape::WHOLE,
        named: &[GROUP],
        act: Act::Now(enable),
    },
    Command {
        names: &[
            "member-disable",
            "disable",
            "disablemember",
            "memberdisable",
        ],
        shape: Shape::WHOLE,
        named: &[GROUP],
        act: Act::Now(disable),
    },
    Command {
        names: &["member-up", "upmember", "memberup"],
        shape: Shape::WHOLE,
        named: &[GROUP],
        act: Act::Now(up),
    },
    Command {
        names: &["member-down", "downmember", "memberdown"],
        shape: Shape::WHOLE,
        named: &[GROUP],
        act: Act::Now(down),
    },
    Command {
        names: &["member-get", "getmember", "memberget"],
        shape: Shape::WHOLE,
        named: &[
            GROUP,
            Arg::text("field").among(&["name", "index", "id", "avatar"]),
        ],
        act: Act::Now(get),
    },
    Command {
        names: &["member-count", "countmember", "membercount"],
        shape: Shape::NONE,
        named: &[GROUP],
        act: Act::Now(count),
    },
];

/// `/member-add group=Crew Ada`: puts the character at the end of the group's
/// list, and answers its name. A character that is a member already is left
/// where it is and answers the empty string.
fn add(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(group) = group(call)? else {
        return Ok(Piped::default());
    };
    let name = call.text();
    if name.trim().is_empty() {
        return Err(Error::refused("/member-add needs a character"));
    }
    let Some(found) = site::character(call, Some(&name), &[])? else {
        return Ok(Piped::default());
    };
    let avatar = site::avatar(&found.stem);
    if group.members().contains(&avatar.as_str()) {
        return Ok(Piped::default());
    }
    let mut members = owned(group.members());
    members.push(avatar);
    save(call, &group, MEMBERS, members)?;
    Ok(Piped::Text(found.card.name))
}

/// `/member-remove group=Crew 0`: takes the member out of the group's list.
fn remove(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some((group, member)) = member(call)? else {
        return Ok(Piped::default());
    };
    let mut members = owned(group.members());
    members.remove(member.index);
    save(call, &group, MEMBERS, members)?;
    Ok(Piped::default())
}

/// `/member-enable group=Crew Ada`: lets the member be drafted for replies
/// again, `disabled_members` without it.
fn enable(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some((group, member)) = member(call)? else {
        return Ok(Piped::default());
    };
    let mut muted = owned(group.muted());
    muted.retain(|held| held != &member.avatar);
    save(call, &group, DISABLED, muted)?;
    Ok(Piped::default())
}

/// `/member-disable group=Crew Ada`: stops the member being drafted for
/// replies, `disabled_members` with it.
fn disable(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some((group, member)) = member(call)? else {
        return Ok(Piped::default());
    };
    let mut muted = owned(group.muted());
    if !muted.contains(&member.avatar) {
        muted.push(member.avatar.clone());
    }
    save(call, &group, DISABLED, muted)?;
    Ok(Piped::default())
}

/// `/member-up group=Crew Ada`: swaps the member with the one above it.
fn up(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    moved(call, Move::Up)
}

/// `/member-down group=Crew Ada`: swaps the member with the one below it.
fn down(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    moved(call, Move::Down)
}

/// `reorderGroupMember`: the member swaps with its neighbour, and stays where
/// it is at the end it is already at.
fn moved(call: &mut Call<'_, '_>, way: Move) -> Result<Piped, Error> {
    let Some((group, member)) = member(call)? else {
        return Ok(Piped::default());
    };
    let mut members = owned(group.members());
    let Some(with) = way.swapped(member.index, members.len()) else {
        return Ok(Piped::default());
    };
    members.swap(member.index, with);
    save(call, &group, MEMBERS, members)?;
    Ok(Piped::default())
}

/// `/member-get group=Crew field=name 0`: the member's name, its place in the
/// group's list, its place in the character list or its avatar key.
///
/// `index` is the place in the group's list and `id` the place in the
/// character list, which is what SillyTavern's `chid` is. SillyTavern's own
/// `findGroupMemberId` answers the character list's index for both when it
/// was given a name; this answers the two apart, as `/member-get`'s own help
/// describes them.
fn get(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let field = call
        .named
        .text("field")
        .unwrap_or_else(|| "name".to_owned());
    let field = field.trim();
    if !["name", "index", "id", "avatar"].contains(&field) {
        return Err(Error::refused(
            "/member-get takes field=name, field=index, field=id or field=avatar",
        ));
    }
    let Some((_, member)) = member(call)? else {
        return Ok(Piped::default());
    };
    let store = site::characters(call);
    let answer = match field {
        "avatar" => member.avatar.clone(),
        "index" => member.index.to_string(),
        "id" => store
            .list()
            .map_err(site::refused)?
            .iter()
            .position(|found| site::avatar(&found.stem) == member.avatar)
            .map(|at| at.to_string())
            .unwrap_or_default(),
        _ => site::member_card(&store, &member.avatar)
            .map(|card| card.name)
            .unwrap_or_default(),
    };
    Ok(Piped::Text(answer))
}

/// `/member-count group=Crew`: how many members the group has.
fn count(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(group) = group(call)? else {
        return Ok(Piped::default());
    };
    Ok(Piped::Text(group.members().len().to_string()))
}

/// The group a `group=` argument names.
fn group(call: &Call<'_, '_>) -> Result<Option<Group>, Error> {
    let Some(named) = call.named.text("group") else {
        return Ok(None);
    };
    site::group(call, &named)
}

/// The member the unnamed argument names, `findGroupMemberId`: a whole number
/// is a place in the group's list, and anything else is matched against the
/// members' avatar keys and names.
///
/// SillyTavern searches the names with Fuse, whose ranking a server cannot
/// reproduce; this takes an avatar key, then a whole name without regard to
/// case, then a whole nickname, the chat's own character first, then the first
/// name that holds the text.
fn member(call: &Call<'_, '_>) -> Result<Option<(Group, Member)>, Error> {
    let Some(group) = group(call)? else {
        return Ok(None);
    };
    let wanted = call.text();
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return Err(Error::refused("a member's index, name or avatar is needed"));
    }
    let members = owned(group.members());
    if let Ok(index) = wanted.parse::<usize>() {
        let Some(avatar) = members.get(index).cloned() else {
            return Ok(None);
        };
        return Ok(Some((group, Member { index, avatar })));
    }
    let store = site::characters(call);
    let named: Vec<(Member, Card)> = members
        .into_iter()
        .enumerate()
        .map(|(index, avatar)| {
            let card = site::member_card(&store, &avatar).unwrap_or_default();
            (Member { index, avatar }, card)
        })
        .collect();
    let own = call.run.site().card.as_deref().map(site::avatar);
    let found = named
        .iter()
        .position(|(member, _)| {
            member.avatar == wanted || member.avatar.strip_suffix(".png") == Some(wanted)
        })
        .or_else(|| {
            named
                .iter()
                .position(|(_, card)| site::same_name(&card.name, wanted))
        })
        .or_else(|| {
            (0..named.len())
                .filter(|&at| site::same_name(named[at].1.chat_name(), wanted))
                .min_by_key(|&at| own.as_ref() != Some(&named[at].0.avatar))
        })
        .or_else(|| {
            named.iter().position(|(_, card)| {
                card.name.to_lowercase().contains(&wanted.to_lowercase()) && !card.name.is_empty()
            })
        });
    Ok(found
        .and_then(|at| named.into_iter().nth(at))
        .map(|(member, _)| (group, member)))
}

/// Writes one list of the group back through the groups store, which is what
/// puts the change on the feed.
fn save(
    call: &mut Call<'_, '_>,
    group: &Group,
    key: &str,
    names: Vec<String>,
) -> Result<(), Error> {
    let mut fields = group.clone().into_fields();
    fields.insert(
        key.to_owned(),
        Value::Array(names.into_iter().map(Value::from).collect()),
    );
    let written =
        Group::from_fields(fields).ok_or_else(|| Error::refused("the group has no id"))?;
    site::groups(call).save(&written).map_err(site::refused)
}

fn owned(names: Vec<&str>) -> Vec<String> {
    names.into_iter().map(str::to_owned).collect()
}
