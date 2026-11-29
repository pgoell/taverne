use taverne::prompt::macros::context::Context;

use crate::{check, check_with, fixture};

/// The grammar, measured against SillyTavern 1.19.0's own engine the same way
/// as the table in `lookups.rs`.
const GRAMMAR: &[(&str, &str, &str)] = &[
    (
        "a name is matched ignoring case",
        "{{USER}} {{UsEr}} {{user}}",
        "Ada Ada Ada",
    ),
    (
        "an unknown macro stays in the text",
        "a {{nope}} b",
        "a {{nope}} b",
    ),
    (
        "an unknown macro keeps its arguments",
        "{{nope::a::b::c}}",
        "{{nope::a::b::c}}",
    ),
    (
        "an unknown macro has its nested macros resolved",
        "{{nope::{{user}}}}",
        "{{nope::Ada}}",
    ),
    (
        "an unclosed opener stays in the text",
        "a {{user b",
        "a {{user b",
    ),
    (
        "an unclosed opener still resolves the macros inside it",
        "{{foo::{{user}}",
        "{{foo::Ada",
    ),
    (
        "an unclosed opener at the end of the text",
        "{{user}} {{foo",
        "Ada {{foo",
    ),
    (
        "the double colon argument form",
        "{{nope::first::second}}",
        "{{nope::first::second}}",
    ),
    ("the space argument form", "a{{newline 3}}b", "a\n\n\nb"),
    (
        "the space argument form does not split on double colons",
        "{{nope a::b}}",
        "{{nope a::b}}",
    ),
    (
        "a single colon introduces one argument",
        "{{nope:a::b}}",
        "{{nope:a::b}}",
    ),
    (
        "a space may precede the double colon form",
        "a{{newline ::2}}b",
        "a\n\nb",
    ),
    (
        "whitespace around an argument is dropped",
        "a{{newline::   2   }}b",
        "a\n\nb",
    ),
    (
        "whitespace inside an argument is kept",
        "{{nope::  a b  ::  c  }}",
        "{{nope::  a b  ::  c  }}",
    ),
    (
        "whitespace around flags and the name is dropped",
        "{{ user }}/{{ ! ? user }}",
        "Ada/Ada",
    ),
    (
        "a macro nested in an argument is resolved first",
        "a{{newline::{{noop}}2}}b",
        "a\n\nb",
    ),
    (
        "macros nest three deep",
        "{{nope::{{nope2::{{user}}}}}}",
        "{{nope::{{nope2::Ada}}}}",
    ),
    (
        "a nested macro may sit between text",
        "{{nope::a{{user}}b}}",
        "{{nope::aAdab}}",
    ),
    (
        "what a macro returns is not scanned again",
        "{{description}}",
        "A tinkerer.",
    ),
    (
        "a comment is removed with its argument",
        "a{{// anything at all}}b",
        "ab",
    ),
    (
        "a comment resolves the macros inside it and still returns nothing",
        "a{{// {{user}}}}b",
        "ab",
    ),
    ("a comment needs an argument", "a{{//}}b", "a{{//}}b"),
    (
        "a comment block spans lines",
        "a{{//}}first\nsecond{{///}}b",
        "ab",
    ),
    (
        "a backslash is dropped from an escaped brace",
        "\\{\\{user\\}\\} and \\{x\\}",
        "{{user}} and {x}",
    ),
    (
        "only a doubly escaped opener survives the parser",
        "\\{{user}}",
        "\\Ada",
    ),
    ("a brace before an opener is text", "{{{user}}", "{Ada"),
    (
        "two braces before an opener are text",
        "{{{{user}}",
        "{{Ada",
    ),
    ("a name must start with a letter", "{{1user}}", "{{1user}}"),
    (
        "a name may hold hyphens and underscores",
        "{{no-pe_1}}",
        "{{no-pe_1}}",
    ),
    ("an empty macro stays in the text", "[{{}}]", "[{{}}]"),
    (
        "a variable shorthand is left alone",
        "[{{$flag}}]",
        "[{{$flag}}]",
    ),
    (
        "too many arguments leave the macro in the text",
        "a{{noop::x}}b",
        "a{{noop::x}}b",
    ),
    (
        "an argument of the wrong shape leaves the macro in the text",
        "a{{newline::x}}b",
        "a{{newline::x}}b",
    ),
    (
        "a negative count leaves the macro in the text",
        "a{{newline::-1}}b",
        "a{{newline::-1}}b",
    ),
    ("a zero count writes nothing", "a{{newline::0}}b", "ab"),
    (
        "an empty argument is still an argument",
        "a{{newline::}}b",
        "a{{newline::}}b",
    ),
    (
        "a lone colon is still an argument",
        "a{{noop:}}b",
        "a{{noop:}}b",
    ),
    (
        "trim eats the newlines around it",
        "a\n\n\n{{trim}}\n\n\nb",
        "ab",
    ),
    ("trim is matched ignoring case", "a\n{{TRIM}}\nb", "ab"),
    (
        "trim eats carriage returns with their newlines",
        "a\r\n{{trim}}\r\nb",
        "ab",
    ),
    (
        "trim leaves a lone carriage return",
        "a\r{{trim}}\rb",
        "a\r\rb",
    ),
    (
        "trim eats spaces around it no further than the newlines",
        "a {{trim}} b",
        "a  b",
    ),
    (
        "two trims in a row both go",
        "a\n{{trim}}\n{{trim}}\nb",
        "ab",
    ),
    (
        "an escaped trim is unescaped and then eaten",
        "x\\{\\{trim\\}\\}y",
        "xy",
    ),
    (
        "a trim a macro returned is eaten too",
        "[{{description}}]",
        "[A tinkerer.]",
    ),
    (
        "a trim block returns its trimmed content",
        "[{{trim}}  hi  {{/trim}}]",
        "[hi]",
    ),
    (
        "a trim block takes the first line's indentation off every line",
        "[{{trim}}\n  one\n    two\n{{/trim}}]",
        "[one\n  two]",
    ),
    (
        "the hash flag keeps a block's whitespace",
        "[{{#trim}}  hi  {{/trim}}]",
        "[  hi  ]",
    ),
    (
        "a block resolves the macros inside it",
        "[{{trim}} {{user}} {{/trim}}]",
        "[Ada]",
    ),
    (
        "blocks of the same name nest",
        "[{{trim}}a{{trim}}b{{/trim}}c{{/trim}}]",
        "[abc]",
    ),
    ("an empty block is empty", "[{{trim}}{{/trim}}]", "[]"),
    (
        "a closing tag matches its opener ignoring case",
        "[{{TRIM}}  a  {{/trim}}]",
        "[a]",
    ),
    (
        "a closing tag with no opener stays in the text",
        "[{{/trim}}]",
        "[{{/trim}}]",
    ),
    (
        "a macro that takes no argument keeps both halves of a block",
        "[{{user}}x{{/user}}]",
        "[{{user}}x{{/user}}]",
    ),
    (
        "a block inside an argument is resolved",
        "{{nope::{{trim}} a {{/trim}}}}",
        "{{nope::a}}",
    ),
    (
        "a slash argument makes a comment a closing tag",
        "[{{// /usr}}]",
        "[{{// /usr}}]",
    ),
    (
        "the legacy markers become their macros",
        "<USER> <bot> <Char> <GROUP> <charifnotgroup>",
        "Ada Bob Bob Bob, Cleo Bob, Cleo",
    ),
    ("an empty text stays empty", "", ""),
    ("two macros may touch", "{{user}}{{char}}", "AdaBob"),
    (
        "a single closing brace belongs to the argument",
        "{{nope}x}}",
        "{{nope}x}}",
    ),
    (
        "a stray character in a name leaves the macro in the text",
        "[{{no+pe}}]",
        "[{{no+pe}}]",
    ),
    (
        "a newline may sit inside an argument",
        "{{nope::a\nb}}",
        "{{nope::a\nb}}",
    ),
    (
        "a tab separates the name from its argument",
        "a{{newline\t2}}b",
        "a\n\nb",
    ),
];

#[test]
fn the_grammar_holds() {
    check(GRAMMAR);
}

#[test]
fn what_a_macro_returns_is_not_scanned_again() {
    let context = Context {
        description: "{{user}}".to_owned(),
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "a card field that holds a macro",
            "{{description}}",
            "{{user}}",
        )],
    );
}

/// `{{trim}}` reaches past its own braces, so the engine strips it from the
/// finished text rather than resolving it in place. A card field that holds one
/// therefore loses it, even though what a macro returns is never rescanned.
#[test]
fn a_trim_a_macro_returned_is_eaten_too() {
    let context = Context {
        description: "x\n{{trim}}\ny".to_owned(),
        ..fixture()
    };
    check_with(
        &context,
        &[(
            "a card field that holds a trim",
            "[{{description}}]",
            "[xy]",
        )],
    );
}

/// The two places where taverne does not copy SillyTavern 1.19.0.
///
/// A character that cannot follow a name puts SillyTavern's lexer into error
/// recovery, which drops characters one at a time until something lexes again.
/// What that leaves behind is not predictable: it resolves `[{{user/}}]` to
/// `[Ada]`, and swallows the whole of `[{{a{{user}}]` unresolved. taverne keeps
/// the `{{` as text and reads on just after it, so the typo stays visible and a
/// well-formed macro behind it is still resolved.
///
/// The last row is a closing tag for a name nothing is registered under.
/// SillyTavern pairs the tags anyway and writes `[{{nope}}x}}]`, where issue #18
/// asks for the text to stay as it is.
#[test]
fn malformed_input_stays_as_it_was_written() {
    check(&[
        (
            "a stray character inside a known name",
            "[{{user/}}]",
            "[{{user/}}]",
        ),
        ("a stray brace inside a name", "[{{a{{user}}]", "[{{aAda]"),
        (
            "a closing tag for an unknown name",
            "[{{nope}}x{{/nope}}]",
            "[{{nope}}x{{/nope}}]",
        ),
    ]);
}

#[test]
fn many_calls_without_closing_tags_resolve_quickly() {
    let text = "{{getvar::a}}{{if::1}}{{user}}".repeat(20_000);
    let mut variables = taverne::prompt::macros::context::variables::Variables::default();

    let started = std::time::Instant::now();
    let got = taverne::prompt::macros::engine::evaluate(&text, &fixture(), &mut variables);

    assert!(got.contains("Ada"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "60 000 calls took {:?}",
        started.elapsed(),
    );
}

#[test]
fn many_calls_nested_in_arguments_resolve_quickly() {
    let text = "{{reverse::{{user}}}}{{if::1}}{{user}}{{/if}}".repeat(15_000);
    let mut variables = taverne::prompt::macros::context::variables::Variables::default();

    let started = std::time::Instant::now();
    let got = taverne::prompt::macros::engine::evaluate(&text, &fixture(), &mut variables);

    assert!(got.starts_with("adA"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "45 000 nested calls took {:?}",
        started.elapsed(),
    );
}
