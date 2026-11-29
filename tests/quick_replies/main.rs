use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};
use taverne::format::quick_reply::{QuickReply, Set, VERSION};
use taverne::store::data_dir::{DataDir, Kind};
use taverne::store::presets::folder::Folder;
use taverne::store::settings::file::Settings;
use taverne::store::settings::quick_replies::{
    self as stored, CHAT_METADATA, Config, SetLink, Switches,
};

/// A set SillyTavern wrote that carries every key `QuickReply.toJSON` writes,
/// one reply with each flag on and one with each flag off and no icon.
const EVERY_FIELD: &str = include_str!("Every Field.json");

/// The only quick reply set SillyTavern 1.19.0 ships, which it wrote before
/// the extension was rewritten: `quickReplySlots` and no `version`, copied from
/// its `default/content/presets/quick-replies`.
const SHIPPED: &str = include_str!("Default.json");

/// A fixture as SillyTavern's own save wrote it. The files in the repository
/// end in a newline that `JSON.stringify(set, null, 4)` does not write.
fn wrote(fixture: &str) -> &str {
    fixture
        .strip_suffix('\n')
        .expect("a fixture ends in a newline")
}

fn parsed(fixture: &str) -> Map<String, Value> {
    serde_json::from_str(fixture).expect("a fixture is a JSON object")
}

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(root.join("data")).expect("a scratch folder");
        Self { root }
    }

    fn open(&self) -> DataDir {
        DataDir::open(&self.root.join("data")).expect("the data folder opens")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// The text of the set file `name`, which only a save can have put there.
fn written(data: &DataDir, name: &str) -> String {
    let path = data.path(Kind::QuickReplies).join(format!("{name}.json"));
    fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is there", path.display()))
}

/// Saves `fields` as the set `name` and answers the bytes that landed.
fn saved(data: &DataDir, name: &str, fields: &Map<String, Value>) -> String {
    Folder::new(data, Kind::QuickReplies)
        .save(name, fields)
        .expect("the set is written");
    written(data, name)
}

#[test]
fn reads_every_field_a_set_carries() {
    let set = Set::from_fields(&parsed(EVERY_FIELD));

    assert_eq!(set.name, "Every Field");
    assert_eq!(set.color, "rgba(128, 0, 255, 0.8)");
    assert_eq!(set.id_index, 2);
    assert_eq!(set.replies.len(), 2);
    assert_eq!(
        [
            set.disable_send,
            set.place_before_input,
            set.inject_input,
            set.only_border_color,
        ],
        [true; 4],
        "a flag of the set did not come through"
    );
}

#[test]
fn reads_every_field_a_reply_carries() {
    let set = Set::from_fields(&parsed(EVERY_FIELD));
    let reply = &set.replies[0];

    assert_eq!(reply.id, Some(1));
    assert_eq!(reply.icon.as_deref(), Some("fa-solid fa-rocket"));
    assert_eq!(reply.label, "Launch");
    assert_eq!(reply.title, "Send the launch script");
    assert_eq!(reply.message, "/echo Launching |");
    assert_eq!(reply.automation_id, "launch");
    assert_eq!(
        [
            reply.show_label,
            reply.prevent_auto_execute,
            reply.is_hidden
        ],
        [true, false, false]
    );
    assert_eq!(
        [
            reply.execute_on_startup,
            reply.execute_on_user,
            reply.execute_on_ai,
            reply.execute_on_chat_change,
            reply.execute_on_group_member_draft,
            reply.execute_on_new_chat,
            reply.execute_before_generation,
        ],
        [true; 7],
        "an automatic run of the reply did not come through"
    );
    assert_eq!(reply.context_list.len(), 1);
    assert_eq!(reply.context_list[0].set, "Other");
    assert!(reply.context_list[0].is_chained);
}

#[test]
fn reads_a_reply_that_carries_no_icon() {
    let set = Set::from_fields(&parsed(EVERY_FIELD));
    let reply = &set.replies[1];

    assert_eq!(reply.id, Some(2));
    assert_eq!(reply.icon, None, "a reply with no icon read one");
    assert_eq!(reply.label, "Quiet");
    assert!(reply.is_hidden);
    assert!(reply.prevent_auto_execute);
    assert!(reply.context_list.is_empty());
}

/// A set read and written back lands as the same file, byte for byte, so
/// SillyTavern reading it sees no change of taverne's making.
#[test]
fn writes_a_set_with_every_field_back_unchanged() {
    let scratch = Scratch::new("every-field");
    let data = scratch.open();
    let read = parsed(EVERY_FIELD);

    let as_read = saved(&data, "Every Field", &read);
    let as_shaped = saved(&data, "Every Field", &Set::from_fields(&read).to_fields());

    assert_eq!(as_read, wrote(EVERY_FIELD));
    assert_eq!(as_shaped, wrote(EVERY_FIELD));
}

/// SillyTavern's own save writes the keys of `QuickReplySet.toJSON` and drops
/// every other, so a key it does not know is lost the next time it saves a set.
/// taverne keeps each one where the file had it.
#[test]
fn keeps_a_key_sillytavern_does_not_know_where_the_file_had_it() {
    let scratch = Scratch::new("unknown");
    let data = scratch.open();
    let read = parsed(
        r#"{
            "version": 2,
            "mystery": {"kept": [1, 2]},
            "name": "Mine",
            "qrList": [
                {"id": 1, "riddle": "kept", "label": "Go", "contextList": [
                    {"set": "Other", "secret": true}
                ]}
            ]
        }"#,
    );

    let back = Set::from_fields(&read).to_fields();

    let keys: Vec<&str> = back.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "version",
            "mystery",
            "name",
            "qrList",
            "disableSend",
            "placeBeforeInput",
            "injectInput",
            "color",
            "onlyBorderColor",
            "idIndex",
        ],
        "a key moved, or one the file lacked was not added at the end"
    );
    assert_eq!(back["mystery"], json!({"kept": [1, 2]}));
    let reply = &back["qrList"][0];
    assert_eq!(reply["riddle"], json!("kept"));
    assert_eq!(reply["contextList"][0]["secret"], json!(true));

    let path = data.path(Kind::QuickReplies).join("Mine.json");
    saved(&data, "Mine", &back);
    assert!(path.is_file(), "the set was not written");
}

/// A set written before the extension was rewritten is read as `loadSets`
/// migrates it, and saved as the version 2 file SillyTavern's own save writes.
#[test]
fn migrates_the_set_sillytavern_ships() {
    let scratch = Scratch::new("shipped");
    let data = scratch.open();

    let set = Set::from_fields(&parsed(SHIPPED));

    assert_eq!(set.name, "Default");
    assert_eq!(set.id_index, 0);
    assert_eq!(set.color, "transparent");
    let replies: Vec<(Option<i64>, &str, &str)> = set
        .replies
        .iter()
        .map(|reply| (reply.id, reply.label.as_str(), reply.message.as_str()))
        .collect();
    assert_eq!(
        replies,
        [
            (Some(1), "HELP", "/?"),
            (Some(2), "New Chat", "/newchat"),
            (Some(3), "Match UI to Background", "/bgcol"),
        ]
    );
    assert!(
        set.replies.iter().all(|reply| reply.prevent_auto_execute),
        "a migrated reply came out set to run by itself"
    );

    let back = saved(&data, "Default", &set.to_fields());

    for gone in ["quickReplySlots", "numberOfSlots", "selectedPreset"] {
        assert!(
            !back.contains(gone),
            "{gone} survived the migration:\n{back}"
        );
    }
    let again = saved(
        &data,
        "Default",
        &Set::from_fields(&parsed(&back)).to_fields(),
    );
    assert_eq!(
        again, back,
        "the migrated set does not write back unchanged once it is version 2"
    );
}

/// A set taverne starts off is written with the keys `QuickReplySet.toJSON`
/// writes, in that order, holding what a `new QuickReplySet()` holds.
#[test]
fn starts_a_set_off_as_sillytavern_does() {
    let scratch = Scratch::new("fresh");
    let data = scratch.open();
    let mut fresh = Set::new("Fresh");
    fresh.replies.push(QuickReply::default());

    let back = saved(&data, "Fresh", &fresh.to_fields());

    let want = r#"{
    "version": 2,
    "name": "Fresh",
    "disableSend": false,
    "placeBeforeInput": false,
    "injectInput": false,
    "color": "transparent",
    "onlyBorderColor": false,
    "qrList": [
        {
            "showLabel": false,
            "label": "",
            "title": "",
            "message": "",
            "contextList": [],
            "preventAutoExecute": true,
            "isHidden": false,
            "executeOnStartup": false,
            "executeOnUser": false,
            "executeOnAi": false,
            "executeOnChatChange": false,
            "executeOnGroupMemberDraft": false,
            "executeOnNewChat": false,
            "executeBeforeGeneration": false,
            "automationId": ""
        }
    ],
    "idIndex": 0
}"#;
    assert_eq!(back, want);
    assert_eq!(VERSION, 2);
}

#[test]
fn reads_the_switches_sillytavern_starts_the_bar_off_with() {
    let empty = Settings::parse("{}").expect("empty settings parse");

    assert_eq!(stored::switches(&empty), Switches::default());
    assert!(
        stored::switches(&empty).show_popout_button,
        "the popout button is shown unless the settings turn it off"
    );
    assert!(stored::config(&empty).set_list.is_empty());
}

#[test]
fn writes_the_switches_and_the_set_list_every_chat_shows() {
    let mut settings = Settings::parse("{}").expect("empty settings parse");

    stored::set_switches(
        &mut settings,
        Switches {
            is_enabled: true,
            is_combined: true,
            is_popout: false,
            show_popout_button: false,
        },
    );
    let mut config = stored::config(&settings);
    config.set_list = vec![SetLink::new("Default", true), SetLink::new("Hidden", false)];
    stored::set_config(&mut settings, &config);

    let read: Value = serde_json::from_str(&settings.render()).expect("the settings are JSON");
    assert_eq!(
        read["extension_settings"]["quickReplyV2"],
        json!({
            "isEnabled": true,
            "isCombined": true,
            "isPopout": false,
            "showPopoutButton": false,
            "config": {"setList": [
                {"set": "Default", "isVisible": true},
                {"set": "Hidden", "isVisible": false},
            ]},
        })
    );
    assert!(stored::switches(&settings).is_enabled);
    let back = stored::config(&settings);
    assert_eq!(back.set_list.len(), 2);
    assert_eq!(back.set_list[1].set, "Hidden");
    assert!(!back.set_list[1].is_visible);
}

/// `QuickReplySettings.toJSON` leaves out a character that shows no set of its
/// own, so the settings do not fill up with an entry per character opened.
#[test]
fn takes_a_character_out_of_the_settings_when_it_shows_no_set() {
    let mut settings = Settings::parse("{}").expect("empty settings parse");
    let shown = Config::from_value(Some(&json!({"setList": [{"set": "Default"}]})));

    stored::set_character_config(&mut settings, "Ada.png", &shown);
    assert_eq!(
        stored::character_config(&settings, "Ada.png").set_list[0].set,
        "Default"
    );

    stored::set_character_config(&mut settings, "Ada.png", &Config::default());

    let read: Value = serde_json::from_str(&settings.render()).expect("the settings are JSON");
    assert_eq!(
        read["extension_settings"]["quickReplyV2"]["characterConfigs"],
        json!({}),
        "the character kept an empty set list"
    );
    assert!(
        stored::character_config(&settings, "Ada.png")
            .set_list
            .is_empty()
    );
}

/// The set lists sit among keys taverne knows nothing about, in the settings
/// and in a chat's own metadata alike. Writing a list leaves every one of them
/// where it was.
#[test]
fn keeps_a_key_the_settings_and_a_chat_carry_beside_a_set_list() {
    let mut settings = Settings::parse(
        r#"{
            "username": "Ada",
            "extension_settings": {
                "quickReplyV2": {
                    "isEnabled": true,
                    "config": {"scope": "global", "setList": [{"set": "Old"}]},
                    "mystery": "kept"
                }
            }
        }"#,
    )
    .expect("the settings parse");

    let mut config = stored::config(&settings);
    config.set_list = vec![SetLink::new("New", true)];
    stored::set_config(&mut settings, &config);

    let read: Value = serde_json::from_str(&settings.render()).expect("the settings are JSON");
    let quick = &read["extension_settings"]["quickReplyV2"];
    assert_eq!(quick["mystery"], json!("kept"));
    assert_eq!(read["username"], json!("Ada"));
    assert_eq!(
        quick["config"],
        json!({"scope": "global", "setList": [{"set": "New", "isVisible": true}]}),
        "the config lost a key SillyTavern's own save drops"
    );
    assert_eq!(CHAT_METADATA, "quickReply");
}
