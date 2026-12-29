use super::repair_reply;

#[test]
fn closes_unclosed_colour_tag_after_dialogue_quote() {
    assert_eq!(
        repair_reply(r#"<salmon>"Oh, sure. Blame me." She dropped her arms."#),
        r#"<salmon>"Oh, sure. Blame me."</salmon> She dropped her arms."#
    );
}

#[test]
fn closes_first_colour_tag_before_second_in_same_paragraph() {
    assert_eq!(
        repair_reply(
            r#"<salmon>"Oh, sure." She dropped her arms. <salmon>"Hina told you."</salmon>"#
        ),
        r#"<salmon>"Oh, sure."</salmon> She dropped her arms. <salmon>"Hina told you."</salmon>"#
    );
}

#[test]
fn rewrites_repeated_opener_and_mismatched_closers() {
    assert_eq!(
        repair_reply(r#"<salmon>"Hi."<salmon> She turned."#),
        r#"<salmon>"Hi."</salmon> She turned."#
    );
    assert_eq!(
        repair_reply(r#"<orange:shout>"Get out!"</orange>"#),
        r#"<orange:shout>"Get out!"</orange:shout>"#
    );
    assert_eq!(
        repair_reply(r#"<orange:shout>"Get out!"</>"#),
        r#"<orange:shout>"Get out!"</orange:shout>"#
    );
    assert_eq!(
        repair_reply(r#"< orange : shout >"Hey!"</ orange >"#),
        r#"<orange:shout>"Hey!"</orange:shout>"#
    );
    assert_eq!(
        repair_reply(r#"<salmon>"Hey."</salmon"#),
        r#"<salmon>"Hey."</salmon>"#
    );
}

#[test]
fn wraps_preceding_quote_for_orphan_closer_and_keeps_valid_multi_quote_colour_tag() {
    assert_eq!(
        repair_reply(r#"She sighed. "Fine."</salmon>"#),
        r#"She sighed. <salmon>"Fine."</salmon>"#
    );
    assert_eq!(
        repair_reply(r#"<salmon>"First." "Second."</salmon>"#),
        r#"<salmon>"First." "Second."</salmon>"#
    );
    assert_eq!(
        repair_reply(r#"<font color="salmon">"Hey." She walked away."#),
        r#"<font color="salmon">"Hey."</font> She walked away."#
    );
}

#[test]
fn repairs_quotes_emphasis_and_fences_without_touching_code() {
    assert_eq!(
        repair_reply(r#"* She sighs. * ** bold **"#),
        r#"*She sighs.* **bold**"#
    );
    assert_eq!(repair_reply("2 * 3 * 4"), "2 * 3 * 4");
    assert_eq!(
        repair_reply("* first item\n* second item"),
        "* first item\n* second item"
    );
    assert_eq!(
        repair_reply("**She glared.* and *he blinked.**"),
        "**She glared.** and *he blinked.*"
    );
    assert_eq!(
        repair_reply(r#"*"Hello!"*she said"#),
        r#"*"Hello!"* she said"#
    );
    assert_eq!(
        repair_reply(r#"*She glances over. "Are you coming?""#),
        r#"*She glances over.* "Are you coming?""#
    );
    assert_eq!(
        repair_reply(r#"""Hello."" She smiled."#),
        r#""Hello." She smiled."#
    );
    assert_eq!(
        repair_reply(r#"<salmon>Hey there." She turned."#),
        r#"<salmon>"Hey there."</salmon> She turned."#
    );
    assert_eq!(
        repair_reply("```markdown\n*She smiles.* \"Hi.\"\n```"),
        "*She smiles.* \"Hi.\""
    );
    assert_eq!(
        repair_reply("```html\n<salmon>\"Hi.\"</red>\n```"),
        "```html\n<salmon>\"Hi.\"</red>\n```"
    );
    assert_eq!(
        repair_reply("```js\nconst x = 1;"),
        "```js\nconst x = 1;\n```"
    );
    assert_eq!(
        repair_reply(r#"Use `<salmon>"Hi."` as a tag."#),
        r#"Use `<salmon>"Hi."` as a tag."#
    );
}

#[test]
fn repairs_comments_styles_summaries_attributes_and_containers() {
    assert_eq!(
        repair_reply("<!-- GFX_START\nShe smiled."),
        "<!-- GFX_START -->\nShe smiled."
    );
    assert_eq!(
        repair_reply("<style>.a { color: red; }\n\nShe smiled."),
        "<style>.a { color: red; }</style>\n\nShe smiled."
    );
    assert_eq!(repair_reply("<style>She smiled."), "She smiled.");
    assert_eq!(
        repair_reply("<details>\n<summary>Notes\n- item\n</details>"),
        "<details>\n<summary>Notes</summary>\n- item\n</details>"
    );
    assert_eq!(
        repair_reply(r#"<span style="color: orange>"Hi!"</span>"#),
        r#"<span style="color: orange">"Hi!"</span>"#
    );
    assert_eq!(
        repair_reply(r#"&lt;salmon&gt;"Hi."&lt;/salmon&gt;"#),
        r#"<salmon>"Hi."</salmon>"#
    );
    assert_eq!(
        repair_reply("<internal_states>\n<details>\n<summary>Turn 1</summary>\n- ok"),
        "<internal_states>\n<details>\n<summary>Turn 1</summary>\n- ok\n</details>\n</internal_states>"
    );
    let css = r#"<style>.a::before { content: ""; } * { margin: 0; }</style>"#;
    assert_eq!(repair_reply(css), css);
}
