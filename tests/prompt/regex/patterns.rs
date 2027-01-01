//! Find patterns in JavaScript's syntax, each with what
//! `text.replace(new RegExp(body, flags), ...)` gives in a browser.

use std::time::{Duration, Instant};

use serde_json::json;
use taverne::prompt::macros::context::Context;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::regex::pattern::{CAPTURE_LIMIT, Pattern};
use taverne::prompt::regex::script::{Placement, Script};
use taverne::prompt::regex::scripts::{At, MAX_OUTPUT_BYTES, Scripts, Stage};

fn replaced(find: &str, replace: &str, text: &str) -> String {
    let scripts = Scripts::new(vec![Script::from_value(&json!({
        "findRegex": find,
        "replaceString": replace,
        "placement": [2],
    }))]);
    let at = At {
        placement: Placement::AiOutput,
        stage: Stage::Stored,
        depth: None,
        edit: false,
        character: None,
    };
    scripts.apply(text, &at, &Context::default(), &mut Variables::default())
}

#[test]
fn javascript_syntax_runs_as_a_browser_runs_it() {
    let cases: &[(&str, &str, &str, &str, &str)] = &[
        ("lookbehind", r"/(?<=<b>)x/g", "y", "<b>x x", "<b>y x"),
        ("variable lookbehind", r"/(?<=a+)b/", "!", "aaab", "aaa!"),
        ("negative lookbehind", r"/(?<!a)b/g", "!", "ab cb", "ab c!"),
        ("lookahead", r"/a(?=b)/g", "!", "ab ac", "!b ac"),
        ("backreference", r"/(\w)\1/g", "[$1]", "aabcc", "[a]b[c]"),
        (
            "named group",
            r"/(?<word>\w+) \k<word>/",
            "<$<word>>",
            "so so far",
            "<so> far",
        ),
        ("unset group's backreference", r"/(a)?\1b/", "!", "b", "!"),
        ("forward backreference", r"/\1(a)/", "!", "a", "!"),
        ("no flags: first only", r"/o/", "0", "foo", "f0o"),
        ("g: every match", r"/o/g", "0", "foo", "f00"),
        ("i", r"/HELLO/i", "hi", "Hello there", "hi there"),
        ("dot stops at a line break", r"/a.b/", "!", "a\nb", "a\nb"),
        (
            "dot stops at a carriage return",
            r"/a.b/",
            "!",
            "a\rb",
            "a\rb",
        ),
        ("s", r"/a.b/s", "!", "a\nb", "!"),
        ("without m, $ is the end", r"/b$/g", "!", "b\nb", "b\n!"),
        ("m", r"/^b$/gm", "!", "a\nb\nc", "a\n!\nc"),
        ("u", r"/\u{1F600}/u", "smile", "\u{1F600}!", "smile!"),
        ("u with a property", r"/\p{Lu}/gu", "_", "aBcD", "a_c_"),
        ("surrogate pair", r"/😀/", "smile", "\u{1F600}", "smile"),
        (
            "empty matches step one by one",
            r"/a*/g",
            "-",
            "baaa",
            "-b--",
        ),
        ("\\d is ASCII", r"/\d/g", "#", "\u{663}1", "\u{663}#"),
        (
            "\\w is ASCII",
            r"/\w+/",
            "#",
            "\u{e9}t\u{e9}",
            "\u{e9}#\u{e9}",
        ),
        (
            "\\b is ASCII",
            r"/\bb/g",
            "!",
            "\u{e9}b ab b",
            "\u{e9}! ab !",
        ),
        (
            "\\s takes a no-break space",
            r"/\s/g",
            "_",
            "a\u{a0}b c",
            "a_b_c",
        ),
        ("[^] is anything", r"/a[^]b/", "!", "a\nb", "!"),
        ("[] is nothing", r"/a[]/", "!", "a", "a"),
        ("class with escapes", r"/[\d\-x]+/", "#", "a1-x2b", "a#b"),
        ("negated class", r"/[^a-c]/g", "_", "abcd", "abc_"),
        ("a lone brace is a literal", r"/a{/", "!", "a{", "!"),
        ("a quantifier", r"/a{2}/", "!", "aaa", "!a"),
        ("octal escape", r"/\101/", "!", "A", "!"),
        ("identity escape", r"/\a/", "!", "a", "!"),
        ("escaped slash", r"/a\/b/", "!", "a/b", "!"),
        ("control escape", r"/\cJ/", "!", "a\nb", "a!b"),
        ("lazy", r"/<.+?>/", "", "<a><b>", "<b>"),
        ("group modifier", r"/(?i:a)b/g", "!", "Ab AB", "! AB"),
        ("bare pattern", "o+", "0", "foo", "f0"),
        ("bare pattern with slashes", "/o", "0", "/o", "0"),
        (
            "unknown flag makes a bare pattern",
            r"/o/GI",
            "0",
            "/o/GI o",
            "0 o",
        ),
        ("a flag JavaScript refuses", r"/o/x", "0", "foo", "foo"),
        ("an escape u refuses", r"/\a/u", "!", "a", "a"),
        ("unbalanced parenthesis", r"/(a/", "!", "a", "a"),
    ];
    for (label, find, replace, text, expected) in cases {
        assert_eq!(&replaced(find, replace, text), expected, "{label}");
    }
}

#[test]
fn a_pattern_that_runs_away_stops_at_the_step_limit() {
    let text = format!("{}c", "a".repeat(40));
    let started = Instant::now();
    assert_eq!(replaced(r"/(a*)*\1b/", "!", &text), text);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_script_that_writes_past_the_output_limit_leaves_the_text() {
    let text = "a".repeat(5000);
    assert_eq!(replaced(r"/(?:)/g", "$2", &text), text);
    assert_eq!(replaced(r"/a/g", "$2", "aa"), "aaaa");
}

#[test]
fn one_match_that_would_pass_the_output_limit_leaves_the_text() {
    let text = "a".repeat(20_000);
    let started = Instant::now();
    assert_eq!(replaced("/^/", &"$2".repeat(100_000), &text), text);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_gap_that_passes_the_output_limit_leaves_the_text() {
    let text = format!("a{}a", "b".repeat(3 << 20));
    assert!(replaced("/a/g", "$2$2", &text) == text);
}

#[test]
fn unfinished_groups_and_braces_are_read_in_one_pass() {
    let started = Instant::now();
    for (label, source) in [
        ("names", "(?<".repeat(50_000)),
        (
            "names before a bracket",
            format!("{}>)", "(?<".repeat(50_000)),
        ),
        ("braces", "{".repeat(50_000)),
        ("quantifiers", "{1,".repeat(50_000)),
    ] {
        drop(Pattern::parse(&source));
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{label} took {:?}",
            started.elapsed()
        );
    }
}

#[test]
fn a_brace_is_a_quantifier_only_where_it_closes_as_one() {
    assert_eq!(replaced("/a{2}/", "!", "aaa"), "!a");
    assert_eq!(replaced("/a{2,}/", "!", "aaa"), "!");
    assert_eq!(replaced("/a{1,2}/", "!", "aaa"), "!a");
    assert_eq!(replaced("/a{,2}/", "!", "a{,2}"), "!");
    assert_eq!(replaced("/a{2/", "!", "a{2"), "!");
    assert_eq!(replaced("/a{2,x}/", "!", "a{2,x}"), "!");
    assert_eq!(replaced("/(?<a>x)(?<a>y)/", "!", "xy"), "xy");
}

/// The search after the first match runs away, which `test` never gets to.
#[test]
fn testing_a_pattern_stops_at_the_first_match() {
    let pattern = Pattern::parse("/a|(?:(?=b)b+)+c/g").unwrap();
    let text = format!("a{}!", "b".repeat(30));

    assert!(pattern.test(&text));
    assert!(!pattern.test(&text[1..]));
    assert_eq!(pattern.replace_in(&text, "x"), None);
}

#[test]
fn a_search_that_finds_too_much_is_given_up() {
    let every = Pattern::parse("/(?:)/g").unwrap();
    assert!(every.groups_in(&"a".repeat(CAPTURE_LIMIT - 1)).is_some());
    assert!(every.groups_in(&"a".repeat(CAPTURE_LIMIT)).is_none());

    let rest = Pattern::parse(r"/(?=([\s\S]*))/g").unwrap();
    assert!(rest.groups_in(&"a".repeat(1_000)).is_some());
    assert!(rest.groups_in(&"a".repeat(10_000)).is_none());
}

/// The text after the last match counts towards the limit, as the text before
/// a match does.
#[test]
fn the_text_around_a_match_counts_towards_the_output_limit() {
    let pattern = Pattern::parse("/a/").unwrap();
    for (before, after) in [(0, MAX_OUTPUT_BYTES - 2), (MAX_OUTPUT_BYTES - 2, 0)] {
        let text = format!("{}a{}", "b".repeat(before), "b".repeat(after));
        let whole = pattern.replace_in(&text, "xy").expect("it just fits");
        assert_eq!(whole.len(), MAX_OUTPUT_BYTES);
        assert_eq!(pattern.replace_in(&text, "xyz"), None);
        assert!(replaced("/a/", "xy", &text) == whole);
        assert!(replaced("/a/", "xyz", &text) == text);
    }
}
