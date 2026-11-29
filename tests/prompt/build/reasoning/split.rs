use taverne::prompt::build::reasoning::split::{Piece, Split};
use taverne::prompt::build::reasoning::template::Template;

/// The reasoning and the text that `chunks` split into.
fn run(mut split: Split, chunks: &[&str]) -> (String, String) {
    let mut reasoning = String::new();
    let mut text = String::new();
    let mut pieces: Vec<Piece> = chunks.iter().flat_map(|chunk| split.push(chunk)).collect();
    pieces.extend(split.finish());
    for piece in pieces {
        match piece {
            Piece::Reasoning(more) => {
                assert!(text.is_empty(), "reasoning after text: {chunks:?}");
                reasoning.push_str(&more);
            }
            Piece::Text(more) => text.push_str(&more),
        }
    }
    (reasoning, text)
}

/// Every way to cut `reply` in up to three pieces, at char boundaries.
fn cuts(reply: &str) -> Vec<Vec<&str>> {
    let bounds: Vec<usize> = (0..=reply.len())
        .filter(|&at| reply.is_char_boundary(at))
        .collect();
    let mut out = vec![vec![reply]];
    for (n, &first) in bounds.iter().enumerate() {
        for &second in &bounds[n..] {
            out.push(vec![
                &reply[..first],
                &reply[first..second],
                &reply[second..],
            ]);
        }
    }
    let chars: Vec<&str> = reply
        .char_indices()
        .map(|(at, found)| &reply[at..at + found.len_utf8()])
        .collect();
    out.push(chars);
    out
}

fn deepseek() -> Template {
    Template::default()
}

fn assert_split(template: &Template, reply: &str, reasoning: &str, text: &str) {
    for chunks in cuts(reply) {
        let split = Split::new(template).expect("the template has both markers");
        assert_eq!(
            run(split, &chunks),
            (reasoning.to_owned(), text.to_owned()),
            "cut as {chunks:?}"
        );
    }
}

#[test]
fn reasoning_comes_apart_from_the_text_wherever_the_stream_is_cut() {
    assert_split(
        &deepseek(),
        "<think>\nweighing it up\n</think>\n\nHello there.",
        "weighing it up",
        "Hello there.",
    );
}

#[test]
fn whitespace_before_the_prefix_and_around_the_reasoning_is_trimmed() {
    assert_split(
        &deepseek(),
        " \n<think>\n\n  a  \n b \n\n</think>  Hi ",
        "a  \n b",
        "Hi ",
    );
}

#[test]
fn a_reply_that_opens_no_reasoning_passes_as_it_came() {
    assert_split(
        &deepseek(),
        "No thoughts, just <think>\n here.",
        "",
        "No thoughts, just <think>\n here.",
    );
    assert_split(&deepseek(), "<thinking>aloud", "", "<thinking>aloud");
    assert_split(&deepseek(), "  <thi", "", "  <thi");
}

#[test]
fn a_reply_cut_off_while_it_thinks_is_all_reasoning() {
    assert_split(
        &deepseek(),
        "<think>\nhalf a thought\n</thi",
        "half a thought\n</thi",
        "",
    );
}

#[test]
fn half_a_suffix_inside_the_reasoning_stays_reasoning() {
    assert_split(
        &deepseek(),
        "<think>\nü </thi ö\n</think\n</think>\nÄ",
        "ü </thi ö\n</think",
        "Ä",
    );
}

#[test]
fn markers_of_several_bytes_a_character_split_at_character_boundaries() {
    let template = Template {
        name: "Brackets".to_owned(),
        prefix: "«考".to_owned(),
        suffix: "考»".to_owned(),
        separator: String::new(),
    };
    assert_split(&template, "«考思考考»答え", "思考", "答え");
}

#[test]
fn continuing_open_reasoning_reads_it_as_reasoning_until_the_suffix() {
    for chunks in cuts(" more of it\n</think>\nThe answer.") {
        let split = Split::thinking(&deepseek()).expect("both markers");
        assert_eq!(
            run(split, &chunks),
            (" more of it".to_owned(), "The answer.".to_owned()),
            "cut as {chunks:?}"
        );
    }
}

#[test]
fn a_template_without_both_markers_splits_nothing() {
    let blank = Template {
        prefix: String::new(),
        ..deepseek()
    };
    assert!(Split::new(&blank).is_none());
}
