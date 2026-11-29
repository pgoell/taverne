use std::collections::BTreeSet;

use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::engine::evaluate;

use crate::{check_calls, check_with, fixture};

/// What SillyTavern 1.19.0's `{{pick}}` answers for a chat id, a reroll seed
/// and a text, as `(chat id, reroll seed, text, text resolved)`.
///
/// The values come from the script the pull request quotes, which runs the
/// macro's own handler over seedrandom 3.0.5 and the `getStringHash` of
/// `public/scripts/utils.js`. Three things the seed is built from show up here:
/// the chat id, the reroll seed, and the call's own place in the text, which is
/// why one text with two identical calls answers twice over. That place is
/// counted in UTF-16 code units, as JavaScript counts a string, so the row
/// with an emoji in front of the call only passes if taverne counts the same.
const PICKS: &[(&str, u64, &str, &str)] = &[
    (
        "chat-1",
        0,
        "{{pick::blonde::brown::red::black::blue}}",
        "black",
    ),
    (
        "chat-1",
        0,
        "Her hair is {{pick::blonde::brown::red::black::blue}} today, {{pick::blonde::brown::red::black::blue}} tomorrow.",
        "Her hair is blue today, black tomorrow.",
    ),
    (
        "Seraphina - 2024-07-12@01h31m37s",
        0,
        "{{pick a, b, c}}",
        "a",
    ),
    (
        "chat-1",
        3,
        "{{pick::blonde::brown::red::black::blue}}",
        "brown",
    ),
    (
        "chat-1",
        0,
        "A 😀 day: {{pick::blonde::brown::red::black::blue}}",
        "A 😀 day: brown",
    ),
    ("", 0, "{{pick::yes::no}}", "yes"),
];

/// Every list form, and the items the call may answer with.
const LISTS: &[(&str, &[&str])] = &[
    ("{{random::a::b::c}}", &["a", "b", "c"]),
    ("{{random a, b, c}}", &["a", "b", "c"]),
    ("{{random:a::b::c}}", &["a", "b", "c"]),
    ("{{random::one}}", &["one"]),
    ("{{random one}}", &["one"]),
    (r"{{random a\, b, c}}", &["a, b", "c"]),
    ("{{pick::a::b::c}}", &["a", "b", "c"]),
    ("{{pick a, b, c}}", &["a", "b", "c"]),
];

/// How many seeds a test that needs every item to show up draws on.
const SEEDS: u64 = 500;

fn with_seed(seed: u64) -> Context {
    Context {
        random_seed: seed,
        ..fixture()
    }
}

/// The answers a call gives across [`SEEDS`] seeds.
fn answers(input: &str) -> BTreeSet<String> {
    (0..SEEDS)
        .map(|seed| evaluate(input, &with_seed(seed), &mut Variables::default()))
        .collect()
}

#[test]
fn pick_lands_where_silly_tavern_lands() {
    let wrong: Vec<String> = PICKS
        .iter()
        .filter_map(|&(chat_id, reroll, input, want)| {
            let context = Context {
                chat_id: chat_id.to_owned(),
                pick_reroll_seed: reroll,
                ..fixture()
            };
            let got = evaluate(input, &context, &mut Variables::default());
            (got != want).then(|| {
                format!("chat {chat_id:?}, reroll {reroll}\n  {input:?}\n  want {want:?}\n  got  {got:?}")
            })
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        PICKS.len(),
        wrong.join("\n")
    );
}

/// A pick seeds on the hash of the text as it arrived and on its own place in
/// the text the engine has already rewritten, so a legacy marker before it
/// moves it twice over: `<USER>` is three characters shorter than the
/// `{{user}}` it becomes, and `{{time_UTC-7}}` one character shorter than
/// `{{time::UTC-7}}`. Both rows were recorded with SillyTavern's own two
/// pre-processors applied first.
#[test]
fn a_rewritten_marker_moves_a_pick() {
    check_calls(
        &fixture(),
        &[
            (
                "In Denver {{time_UTC-7}}: {{pick::blonde::brown::red::black::blue}}",
                "In Denver 3:13 PM: brown",
            ),
            (
                "<USER> picks {{pick::blonde::brown::red::black::blue}}",
                "Ada picks blue",
            ),
        ],
    );
}

/// `{{pick}}` reads no entropy, so the same text in the same chat answers the
/// same however often it runs, and the seed the chat carries moves it.
#[test]
fn pick_holds_its_answer_for_a_chat() {
    let context = Context {
        chat_id: "chat-1".to_owned(),
        ..fixture()
    };
    let input = "{{pick::blonde::brown::red::black::blue}}";
    assert_eq!(
        evaluate(input, &context, &mut Variables::default()),
        "black"
    );
    assert_eq!(
        evaluate(input, &context, &mut Variables::default()),
        "black"
    );
    assert_eq!(
        answers(input),
        BTreeSet::from(["black".to_owned()]),
        "{{{{pick}}}} ignores the random seed"
    );
}

/// Both forms of a list reach every item, so none of them is stuck behind a
/// mis-split.
#[test]
fn random_and_pick_answer_with_one_of_the_list() {
    let wrong: Vec<String> = LISTS
        .iter()
        .filter_map(|&(input, list)| {
            let want: BTreeSet<String> = list.iter().map(|&item| item.to_owned()).collect();
            let got = answers(input);
            (!got.is_subset(&want)).then(|| format!("{input:?}\n  from {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} rows differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// `{{random}}` draws again on every run, so over enough seeds every item of
/// the list shows up.
#[test]
fn random_reaches_every_item() {
    assert_eq!(
        answers("{{random::a::b::c}}"),
        ["a", "b", "c"]
            .iter()
            .map(|&item| item.to_owned())
            .collect()
    );
    assert_eq!(
        answers(r"{{random a\, b, c}}"),
        ["a, b", "c"].iter().map(|&item| item.to_owned()).collect()
    );
}

/// Two `{{random}}` calls in one text draw one after the other rather than
/// both reading the same value, so some seed answers them differently.
#[test]
fn two_random_calls_in_one_text_draw_apart() {
    let input = "{{random::a::b::c}}/{{random::a::b::c}}";
    let apart = (0..SEEDS).any(|seed| {
        let answer = evaluate(input, &with_seed(seed), &mut Variables::default());
        let (first, second) = answer
            .split_once('/')
            .expect("the call keeps its separator");
        first != second
    });
    assert!(apart, "both calls answered alike for every seed");
}

/// A list with nothing in it is empty rather than left in the text, which is
/// what SillyTavern answers for it.
#[test]
fn an_empty_list_is_empty() {
    check_with(
        &fixture(),
        &[("{{random}} and {{pick}}", "[{{random}}{{pick}}]", "[]")],
    );
}

/// Every dice formula droll reads, with the lowest and highest total it can
/// give. A formula it refuses is empty, which is what `{{roll}}` answers after
/// logging its warning.
const FORMULAS: &[(&str, i64, i64)] = &[
    ("1d6", 1, 6),
    ("d6", 1, 6),
    ("6", 1, 6),
    ("3d6+4", 7, 22),
    ("2d10-3", -1, 17),
    ("1D20", 1, 20),
    ("1d1", 1, 1),
    ("10d10+100", 110, 200),
];

#[test]
fn roll_stays_between_the_formula_s_ends() {
    let wrong: Vec<String> = FORMULAS
        .iter()
        .flat_map(|&(formula, low, high)| {
            (0..SEEDS).filter_map(move |seed| {
                let input = format!("{{{{roll::{formula}}}}}");
                let got = evaluate(&input, &with_seed(seed), &mut Variables::default());
                let total: i64 = got.parse().unwrap_or(i64::MIN);
                (!(low..=high).contains(&total))
                    .then(|| format!("{formula} with seed {seed} gave {got:?}"))
            })
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} throws are out of range:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Every face of a die shows up, so a roll is neither stuck nor off by one at
/// either end.
#[test]
fn a_die_reaches_every_face() {
    assert_eq!(
        answers("{{roll::1d6}}"),
        ["1", "2", "3", "4", "5", "6"]
            .iter()
            .map(|&face| face.to_owned())
            .collect()
    );
}

/// Several dice add up, which shows in a total no single die could reach.
#[test]
fn several_dice_add_up() {
    let totals = answers("{{roll::3d6}}");
    assert!(totals.contains("18") || totals.contains("17"), "{totals:?}");
    assert!(totals.len() > 6, "{totals:?}");
}

#[test]
fn a_formula_droll_refuses_is_empty() {
    check_calls(
        &fixture(),
        &[
            ("[{{roll::0}}]", "[]"),
            ("[{{roll::1d0}}]", "[]"),
            ("[{{roll::d}}]", "[]"),
            ("[{{roll::2d}}]", "[]"),
            ("[{{roll::abc}}]", "[]"),
            ("[{{roll::1d6+}}]", "[]"),
            ("[{{roll::-3}}]", "[]"),
            ("[{{roll::1d6+2.5}}]", "[]"),
            ("[{{roll::01d6}}]", "[]"),
            ("[{{roll::4000000000d6}}]", "[]"),
        ],
    );
}

/// Every form the parser allows for one argument reaches the formula, and the
/// name matches whatever its case.
#[test]
fn roll_takes_its_formula_in_every_form() {
    let faces = ["1", "2", "3", "4", "5", "6"];
    for input in [
        "{{roll::1d6}}",
        "{{roll 1d6}}",
        "{{roll: 1d6}}",
        "{{ROLL::1d6}}",
        "{{roll::6}}",
    ] {
        let got = evaluate(input, &fixture(), &mut Variables::default());
        assert!(faces.contains(&got.as_str()), "{input} gave {got:?}");
    }
}

/// `{{roll}}` needs its formula, so a call without one stays in the text.
#[test]
fn a_roll_with_no_formula_stays_in_the_text() {
    check_calls(&fixture(), &[("{{roll}}", "{{roll}}")]);
}
