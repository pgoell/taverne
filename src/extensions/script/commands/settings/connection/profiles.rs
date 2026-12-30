use serde_json::Value as Json;

use super::super::{Command, Refused, change, given, refused, settings};
use crate::extensions::script::commands::{Act, Call};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::settings::file::Settings;
use crate::store::settings::profiles::connection;
use crate::store::settings::profiles::profile::{Mode, Profile, Profiles};
use crate::store::settings::secrets::Secrets;

/// What `/profile` answers and takes for no profile at all, SillyTavern's
/// `NONE` in `public/scripts/extensions/connection-manager/index.js`.
const NONE: &str = "<None>";

/// The connection profiles: switching to one, listing them, saving the
/// connection as one, and reading one back.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["profile"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(switch),
    },
    Command {
        names: &["profile-list"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(list),
    },
    Command {
        names: &["profile-create"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(create),
    },
    Command {
        names: &["profile-update"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Now(update),
    },
    Command {
        names: &["profile-get"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(get),
    },
];

/// `/profile Local` switches the connection to that profile, `/profile`
/// answers the one in force, and `/profile <None>` selects none. A name no
/// profile carries answers nothing and changes nothing.
fn switch(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        let held = settings(call)?;
        return Ok(Value::Text(match selected(&held) {
            Some(profile) => profile.name,
            None => NONE.to_owned(),
        }));
    };
    let wanted = wanted.trim().to_owned();
    if wanted == NONE {
        change(call, |settings| {
            Profiles::select(settings, None);
            Ok(())
        })?;
        return Ok(Value::Text(NONE.to_owned()));
    }
    let held = settings(call)?;
    let Some(profile) = by_name(&held, &wanted) else {
        return Ok(Value::default());
    };
    let answered = profile.name.clone();
    apply(call, &profile)?;
    Ok(Value::Text(answered))
}

/// `/profile-list` answers the profile names as a JSON array, in the order
/// the settings hold them.
fn list(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let names: Vec<Json> = Profiles::list(&settings(call)?)
        .into_iter()
        .map(|profile| Json::from(profile.name))
        .collect();
    Ok(Value::Text(Json::Array(names).to_string()))
}

/// `/profile-create Local` saves the connection the settings hold now as a
/// profile of that name and selects it, which is what the connection
/// manager's "Create" button does.
fn create(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(name) = given(call) else {
        return Err(Error::refused("/profile-create needs a name"));
    };
    let name = name.trim().to_owned();
    let made = captured(call, |settings, secrets| {
        let mode = Mode::in_force(settings);
        let profile = connection::capture(settings, secrets, mode, &name);
        let made = Profiles::add(settings, profile);
        Profiles::select(settings, Some(&made.id));
        Ok(made)
    })?;
    Ok(Value::Text(made.name))
}

/// `/profile-update` saves the connection the settings hold now over the
/// profile in force, keeping its name and its id.
fn update(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let name = captured(call, |settings, secrets| {
        let Some(held) = selected(settings) else {
            return Err(Error::refused("no connection profile is selected"));
        };
        let mode = Mode::in_force(settings);
        let mut fresh = connection::capture(settings, secrets, mode, &held.name);
        fresh.id = held.id;
        fresh.exclude = held.exclude;
        if !Profiles::replace(settings, &fresh) {
            return Err(Error::refused("the selected profile is gone"));
        }
        Ok(fresh.name)
    })?;
    Ok(Value::Text(name))
}

/// `/profile-get` answers the profile in force as JSON, and `/profile-get
/// Local` the one of that name. A name no profile carries answers nothing.
fn get(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let held = settings(call)?;
    let found = match given(call) {
        Some(wanted) => by_name(&held, wanted.trim()),
        None => selected(&held),
    };
    let Some(profile) = found else {
        return Ok(Value::default());
    };
    let written = serde_json::to_string(&profile).map_err(refused)?;
    Ok(Value::Text(written))
}

/// The profile the settings select, if they select one the list still holds.
fn selected(settings: &Settings) -> Option<Profile> {
    let id = Profiles::selected(settings)?;
    Profiles::get(settings, &id)
}

/// The profile of that name, the first when two carry it, as SillyTavern's
/// `findProfileByName` answers.
fn by_name(settings: &Settings, wanted: &str) -> Option<Profile> {
    Profiles::list(settings)
        .into_iter()
        .find(|profile| profile.name == wanted)
}

/// Applies `profile` to the settings and the keys of the run's data folder,
/// as the connection manager's own switch does.
///
/// Applying picks which key of a provider is active, so the keys are
/// written as well, the way the apply route writes them.
fn apply(call: &Call<'_, '_>, profile: &Profile) -> Result<(), Error> {
    let data = call.run.state().data();
    Secrets::change(data, |secrets| {
        change(call, |settings| {
            let _skipped = connection::apply(profile, data, settings, secrets);
            Ok(())
        })
        .map_err(Refused)
    })
    .map_err(|Refused(error)| error)
}

/// Hands `change` the settings and the keys as they stand, and writes the
/// settings back when it left them different. The keys are read alone,
/// because saving the connection as a profile only looks at which key is
/// active.
fn captured<T>(
    call: &Call<'_, '_>,
    change: impl FnOnce(&mut Settings, &Secrets) -> Result<T, Error>,
) -> Result<T, Error> {
    let secrets = Secrets::read(call.run.state().data()).map_err(refused)?;
    super::super::change(call, |settings| change(settings, &secrets))
}
