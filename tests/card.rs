use serde_json::json;
use taverne::card::{self, CardError};

const PIXEL: &[u8] = include_bytes!("pixel.png");

#[test]
fn a_png_without_a_card_says_so() {
    assert!(matches!(card::read(PIXEL), Err(CardError::NoCard)));
}

#[test]
fn a_written_card_reads_back_as_v3_with_its_unknown_keys() {
    let stored = card::write(
        PIXEL,
        &json!({"spec": "chara_card_v2", "name": "Ada", "x-own": [1]}),
    )
    .unwrap();
    assert_eq!(
        card::read(&stored).unwrap(),
        json!({"spec": "chara_card_v3", "name": "Ada", "x-own": [1], "spec_version": "3.0"})
    );
}

#[test]
fn writing_again_replaces_the_card_and_keeps_the_image() {
    let first = card::write(PIXEL, &json!({"name": "Ada"})).unwrap();
    let second = card::write(&first, &json!({"name": "Bob"})).unwrap();
    assert_eq!(card::read(&second).unwrap()["name"], "Bob");
    assert_eq!(second.len(), first.len());
    assert_eq!(second[..PIXEL.len() - 12], PIXEL[..PIXEL.len() - 12]);
}

#[test]
fn the_chara_chunk_keeps_the_spec_it_was_given() {
    let stored = card::write(PIXEL, &json!({"spec": "chara_card_v2"})).unwrap();
    let chara = base64_of("{\"spec\":\"chara_card_v2\"}");
    assert!(
        stored
            .windows(chara.len())
            .any(|window| window == chara.as_bytes())
    );
}

#[test]
fn a_damaged_file_is_refused() {
    let mut damaged = PIXEL.to_vec();
    damaged[20] ^= 1;
    assert!(matches!(card::read(&damaged), Err(CardError::Checksum)));
    assert!(matches!(
        card::read(&PIXEL[..40]),
        Err(CardError::Truncated)
    ));
    assert!(matches!(card::read(b"GIF89a"), Err(CardError::NotPng)));
}

fn base64_of(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}
