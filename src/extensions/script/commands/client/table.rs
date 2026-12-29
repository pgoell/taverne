use super::{ask, quiet, tell, wrap};
use crate::extensions::script::commands::{Act, Arg, Command, Kind};
use crate::extensions::script::parse::Shape;

/// The booleans SillyTavern's `isTrueBoolean` and `isFalseBoolean` read.
const SWITCH: &[&str] = &["true", "false"];

/// What `/echo` writes a toast with.
const TOAST: &[Arg] = &[
    Arg::text("title"),
    Arg::text("severity").among(&["info", "warning", "error", "success"]),
    Arg::text("timeout").of(Kind::Number),
    Arg::text("extendedTimeout").of(Kind::Number),
    Arg::text("preventDuplicates").of(Kind::Bool).among(SWITCH),
    Arg::text("awaitDismissal").of(Kind::Bool).among(SWITCH),
    Arg::text("cssClass"),
    Arg::text("color"),
    Arg::text("escapeHtml").of(Kind::Bool).among(SWITCH),
    Arg::text("onClick").of(Kind::Closure),
    Arg::text("raw").of(Kind::Bool).among(SWITCH),
];

/// What `/loader-show` and `/loader-wrap` put on the overlay.
const OVERLAY: &[Arg] = &[
    Arg::text("blocking").of(Kind::Bool).among(SWITCH),
    Arg::text("toast").of(Kind::Bool).among(SWITCH),
    Arg::text("message"),
    Arg::text("title"),
    Arg::text("slug"),
    Arg::text("stopTooltip"),
    Arg::text("onStop").of(Kind::Closure),
];

/// A command that names an overlay the client handed out.
const HANDLE: &[Arg] = &[Arg::text("handle")];

/// The 34 commands a browser runs, in the order
/// `docs/stscript/commands/client.md` lists them.
///
/// [`ask`] is the act of the nine that suspend the run, [`tell`] of the three
/// that hand on the text they were given, [`wrap`] of `/loader-wrap`, and
/// [`quiet`] of the rest, which only change what is on screen.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["?", "help"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["beep", "ding"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["bgcol"],
        shape: Shape::NONE,
        named: &[
            Arg::text("force").of(Kind::Bool).among(SWITCH),
            Arg::text("name"),
            Arg::text("bg"),
        ],
        act: Act::Later(quiet),
    },
    Command {
        names: &["buttons"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("labels").of(Kind::List).needed(),
            Arg::text("multiple").of(Kind::Bool).among(SWITCH),
        ],
        act: Act::Later(ask),
    },
    Command {
        names: &["chat-jump", "chat-scrollto", "floor-teleport"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["chat-manager", "chat-history", "manage-chats"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["chat-reload"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["chat-render"],
        shape: Shape::WHOLE,
        named: &[Arg::text("scroll").of(Kind::Bool).among(SWITCH)],
        act: Act::Later(quiet),
    },
    Command {
        names: &["checkpoint-exit"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["checkpoint-go"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["clipboard-get"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(ask),
    },
    Command {
        names: &["clipboard-set"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["closechat"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["css-var"],
        shape: Shape::WHOLE,
        named: &[Arg::text("varname").needed(), Arg::text("to")],
        act: Act::Later(quiet),
    },
    Command {
        names: &["db", "databank", "data-bank"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["del", "delete", "delmode"],
        shape: Shape::WHOLE,
        named: &[Arg::text("toolcalls").of(Kind::Bool).among(SWITCH)],
        act: Act::Later(quiet),
    },
    Command {
        names: &["echo"],
        shape: Shape {
            raw_quotes: true,
            ..Shape::WHOLE
        },
        named: TOAST,
        act: Act::Later(tell),
    },
    Command {
        names: &["go", "char"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(tell),
    },
    Command {
        names: &["input", "prompt"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("default"),
            Arg::text("large").of(Kind::Bool).among(SWITCH),
            Arg::text("wide").of(Kind::Bool).among(SWITCH),
            Arg::text("okButton"),
            Arg::text("rows").of(Kind::Number),
            Arg::text("placeholder"),
            Arg::text("tooltip"),
            Arg::text("onSuccess").of(Kind::Closure),
            Arg::text("onCancel").of(Kind::Closure),
        ],
        act: Act::Later(ask),
    },
    Command {
        names: &["is-mobile"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(ask),
    },
    Command {
        names: &["loader-hide"],
        shape: Shape::NONE,
        named: HANDLE,
        act: Act::Later(ask),
    },
    Command {
        names: &["loader-show"],
        shape: Shape::WHOLE,
        named: OVERLAY,
        act: Act::Later(ask),
    },
    Command {
        names: &["loader-stop"],
        shape: Shape::NONE,
        named: HANDLE,
        act: Act::Later(ask),
    },
    Command {
        names: &["loader-wrap"],
        shape: Shape::WHOLE,
        named: OVERLAY,
        act: Act::Later(wrap),
    },
    Command {
        names: &["member-peek", "peek", "memberpeek", "peekmember"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["pick-icon"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(ask),
    },
    Command {
        names: &["pm-render"],
        shape: Shape::NONE,
        named: &[Arg::text("refresh").of(Kind::Bool).among(SWITCH)],
        act: Act::Later(quiet),
    },
    Command {
        names: &["popup"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("scroll").of(Kind::Bool).among(SWITCH),
            Arg::text("large").of(Kind::Bool).among(SWITCH),
            Arg::text("wide").of(Kind::Bool).among(SWITCH),
            Arg::text("wider").of(Kind::Bool).among(SWITCH),
            Arg::text("transparent").of(Kind::Bool).among(SWITCH),
            Arg::text("okButton"),
            Arg::text("cancelButton"),
            Arg::text("result").of(Kind::Bool).among(SWITCH),
            Arg::text("tooltip"),
        ],
        act: Act::Later(ask),
    },
    Command {
        names: &["reasoning-collapse", "collapse-reasoning"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["reasoning-expand", "expand-reasoning"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["reasoning-toggle", "toggle-reasoning"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["setinput"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["show-gallery", "sg"],
        shape: Shape::NONE,
        named: &[],
        act: Act::Later(quiet),
    },
    Command {
        names: &["expression-set", "sprite", "emote"],
        shape: Shape::WHOLE,
        named: &[Arg::text("type")],
        act: Act::Later(tell),
    },
    Command {
        names: &["speak", "narrate", "tts"],
        shape: Shape::WHOLE,
        named: &[Arg::text("voice")],
        act: Act::Later(tell),
    },
    Command {
        names: &["theme"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Later(tell),
    },
];
