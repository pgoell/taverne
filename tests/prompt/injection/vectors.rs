use taverne::prompt::injection::vectors::chunks::{Cut, delimiters, file, message, split};

#[test]
fn a_text_is_cut_at_the_best_boundary_that_fits_and_neighbours_rejoin_at_the_outer_one() {
    let text = "alpha beta gamma\n\ndelta\nepsilon zeta";

    assert_eq!(
        split(text, 12, &delimiters("")),
        ["alpha beta", "gamma\n\ndelta", "epsilon zeta"]
    );
    assert_eq!(
        split(text, 100, &delimiters("")),
        ["alpha beta gamma\n\ndelta\nepsilon zeta"]
    );
}

#[test]
fn a_word_longer_than_a_chunk_is_cut_into_characters() {
    assert_eq!(split("abcdefg", 3, &delimiters("")), ["abc", "def", "g"]);
}

#[test]
fn a_forced_delimiter_is_tried_first_and_can_be_the_only_one() {
    let text = "one two###three four";

    assert_eq!(
        split(text, 12, &delimiters("###")),
        ["one two", "three four"]
    );
    let only = Cut {
        size: 5,
        forced: "###",
        only_forced: true,
        ..Cut::default()
    };
    assert_eq!(file(text, only), ["one two", "three four"]);
}

#[test]
fn a_file_under_its_size_stays_whole_and_an_overlap_borrows_from_its_neighbours() {
    assert_eq!(file("one two three", Cut::default()), ["one two three"]);
    let overlapping = Cut {
        size: 10,
        overlap_percent: 40,
        ..Cut::default()
    };
    assert_eq!(
        file("aaaa bbbb cccc", overlapping),
        ["aaaa bb", "aa bbbb cc", "bb cccc"]
    );
}

#[test]
fn a_message_is_cut_only_when_a_chunk_size_is_set() {
    assert_eq!(message("short and sweet", 0, ""), ["short and sweet"]);
    assert_eq!(message("short and sweet", 9, ""), ["short and", "sweet"]);
}

#[test]
fn an_overlap_keeps_whole_sentences_of_its_neighbours() {
    let overlapping = Cut {
        size: 20,
        overlap_percent: 50,
        ..Cut::default()
    };

    assert_eq!(
        file("Ab cd. Ef gh\n\nIj. Kl mn", overlapping),
        ["Ab cd. Ef gh", "Ef gh Ij.", "gh Ij. Kl mn"]
    );
}
