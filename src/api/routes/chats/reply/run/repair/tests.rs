use super::repair_reply;

fn complete(text: &str) -> String {
    repair_reply(text, true)
}

#[test]
fn closes_unclosed_colour_tag_after_dialogue_quote() {
    assert_eq!(
        complete(r#"<salmon>"Oh, sure. Blame me." She dropped her arms."#),
        r#"<salmon>"Oh, sure. Blame me."</salmon> She dropped her arms."#
    );
}

#[test]
fn closes_first_colour_tag_before_second_in_same_paragraph() {
    assert_eq!(
        complete(r#"<salmon>"Oh, sure." She dropped her arms. <salmon>"Hina told you."</salmon>"#),
        r#"<salmon>"Oh, sure."</salmon> She dropped her arms. <salmon>"Hina told you."</salmon>"#
    );
}

#[test]
fn rewrites_repeated_opener_and_mismatched_closers() {
    assert_eq!(
        complete(r#"<salmon>"Hi."<salmon> She turned."#),
        r#"<salmon>"Hi."</salmon> She turned."#
    );
    assert_eq!(
        complete(r#"<orange:shout>"Get out!"</orange>"#),
        r#"<orange:shout>"Get out!"</orange:shout>"#
    );
    assert_eq!(
        complete(r#"<orange:shout>"Get out!"</>"#),
        r#"<orange:shout>"Get out!"</orange:shout>"#
    );
    assert_eq!(
        complete(r#"< orange : shout >"Hey!"</ orange >"#),
        r#"<orange:shout>"Hey!"</orange:shout>"#
    );
    assert_eq!(
        complete(r#"<salmon>"Hey."</salmon"#),
        r#"<salmon>"Hey."</salmon>"#
    );
}

#[test]
fn wraps_preceding_quote_for_orphan_closer_and_keeps_valid_multi_quote_colour_tag() {
    assert_eq!(
        complete(r#"She sighed. "Fine."</salmon>"#),
        r#"She sighed. <salmon>"Fine."</salmon>"#
    );
    assert_eq!(
        complete(r#"<salmon>"First." "Second."</salmon>"#),
        r#"<salmon>"First." "Second."</salmon>"#
    );
    assert_eq!(
        complete(r#"<font color="salmon">"Hey." She walked away."#),
        r#"<font color="salmon">"Hey."</font> She walked away."#
    );
}

#[test]
fn repairs_quotes_emphasis_and_fences_without_touching_code() {
    assert_eq!(
        complete(r#"* She sighs. * ** bold **"#),
        r#"*She sighs.* **bold**"#
    );
    assert_eq!(complete("2 * 3 * 4"), "2 * 3 * 4");
    assert_eq!(
        complete("* first item\n* second item"),
        "* first item\n* second item"
    );
    assert_eq!(
        complete("**She glared.* and *he blinked.**"),
        "**She glared.** and *he blinked.*"
    );
    assert_eq!(complete(r#"*"Hello!"*she said"#), r#"*"Hello!"* she said"#);
    assert_eq!(
        complete(r#"*She glances over. "Are you coming?""#),
        r#"*She glances over.* "Are you coming?""#
    );
    assert_eq!(
        complete(r#"""Hello."" She smiled."#),
        r#""Hello." She smiled."#
    );
    assert_eq!(
        complete(r#"<salmon>Hey there." She turned."#),
        r#"<salmon>"Hey there."</salmon> She turned."#
    );
    assert_eq!(
        complete("```markdown\n*She smiles.* \"Hi.\"\n```"),
        "*She smiles.* \"Hi.\""
    );
    assert_eq!(
        complete("```html\n<salmon>\"Hi.\"</red>\n```"),
        "```html\n<salmon>\"Hi.\"</red>\n```"
    );
    assert_eq!(complete("```js\nconst x = 1;"), "```js\nconst x = 1;\n```");
    assert_eq!(
        complete(r#"Use `<salmon>"Hi."` as a tag."#),
        r#"Use `<salmon>"Hi."` as a tag."#
    );
}

#[test]
fn preserves_non_colour_font_closers_and_unmatched_colour_closers() {
    let font = r#"<font face="Georgia">She smiled.</font> Then left."#;
    assert_eq!(complete(font), font);
    let multiline = "First.\n\nSecond.</salmon>";
    assert_eq!(complete(multiline), multiline);
}

#[test]
fn keeps_details_intact_across_fenced_code_and_style_blocks() {
    let with_fence = "<details>\n<summary>Code</summary>\n\n```js\nx\n```\n\n</details>";
    assert_eq!(complete(with_fence), with_fence);
    let with_style =
        "<details>\n<summary>S</summary>\n<style>.a{color:red}</style>\nBody\n</details>";
    assert_eq!(complete(with_style), with_style);
    let unclosed_with_fence = "<details>\n<summary>Code</summary>\n\n```js\nx\n```";
    assert_eq!(
        complete(unclosed_with_fence),
        format!("{unclosed_with_fence}\n</details>")
    );
}

#[test]
fn incomplete_reply_leaves_trailing_open_constructs_open_for_continue() {
    let details = "<details>\n<summary>S</summary>\nBody so far";
    assert_eq!(repair_reply(details, false), details);
    let fence = "Here:\n```js\nconst x = 1;";
    assert_eq!(repair_reply(fence, false), fence);
    let speech = r#"<salmon>"Wait a"#;
    assert_eq!(repair_reply(speech, false), speech);
    let comment = "<!-- partial";
    assert_eq!(repair_reply(comment, false), comment);
    let style = "<style>.a { color: red;";
    assert_eq!(repair_reply(style, false), style);
    assert_eq!(
        repair_reply(r#"<salmon>"Hi." She walked"#, false),
        r#"<salmon>"Hi."</salmon> She walked"#
    );
}

#[test]
fn repairs_comments_styles_summaries_attributes_and_containers() {
    assert_eq!(
        complete("<!-- GFX_START\nShe smiled."),
        "<!-- GFX_START -->\nShe smiled."
    );
    assert_eq!(
        complete("<style>.a { color: red; }\n\nShe smiled."),
        "<style>.a { color: red; }</style>\n\nShe smiled."
    );
    assert_eq!(complete("<style>She smiled."), "She smiled.");
    assert_eq!(
        complete("<details>\n<summary>Notes\n- item\n</details>"),
        "<details>\n<summary>Notes</summary>\n- item\n</details>"
    );
    assert_eq!(
        complete(r#"<span style="color: orange>"Hi!"</span>"#),
        r#"<span style="color: orange">"Hi!"</span>"#
    );
    assert_eq!(
        complete(r#"&lt;salmon&gt;"Hi."&lt;/salmon&gt;"#),
        r#"<salmon>"Hi."</salmon>"#
    );
    assert_eq!(
        complete("<internal_states>\n<details>\n<summary>Turn 1</summary>\n- ok"),
        "<internal_states>\n<details>\n<summary>Turn 1</summary>\n- ok\n</details>\n</internal_states>"
    );
    let css = r#"<style>.a::before { content: ""; } * { margin: 0; }</style>"#;
    assert_eq!(complete(css), css);
}

#[test]
fn closes_a_summary_whose_next_line_is_not_ascii() {
    assert_eq!(
        complete("<details><summary>Stats\nééééé</details>"),
        "<details><summary>Stats</summary>\nééééé</details>"
    );
}
