use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use super::{Card, CardError};

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

struct Chunk<'a> {
    kind: [u8; 4],
    data: &'a [u8],
    raw: &'a [u8],
}

impl Chunk<'_> {
    fn card_keyword(&self) -> Option<&'static str> {
        if &self.kind != b"tEXt" {
            return None;
        }
        let keyword = self.data.split(|&byte| byte == 0).next()?;
        ["ccv3", "chara"]
            .into_iter()
            .find(|name| keyword.eq_ignore_ascii_case(name.as_bytes()))
    }

    fn text(&self) -> &[u8] {
        let end_of_keyword = self.data.iter().position(|&byte| byte == 0);
        end_of_keyword.map_or(&[], |zero| &self.data[zero + 1..])
    }
}

fn encode(kind: [u8; 4], data: &[u8], out: &mut Vec<u8>) {
    let mut checksum = crc32fast::Hasher::new();
    checksum.update(&kind);
    checksum.update(data);
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&checksum.finalize().to_be_bytes());
}

fn chunks(png: &[u8]) -> Result<Vec<Chunk<'_>>, CardError> {
    let mut rest = png.strip_prefix(SIGNATURE).ok_or(CardError::NotPng)?;
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (header, body) = rest.split_at_checked(8).ok_or(CardError::Truncated)?;
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = [header[4], header[5], header[6], header[7]];
        let (data, after) = body.split_at_checked(length).ok_or(CardError::Truncated)?;
        let (stored, after) = after.split_at_checked(4).ok_or(CardError::Truncated)?;
        let mut checksum = crc32fast::Hasher::new();
        checksum.update(&kind);
        checksum.update(data);
        if checksum.finalize().to_be_bytes() != stored {
            return Err(CardError::Checksum);
        }
        let (raw, _) = rest.split_at(rest.len() - after.len());
        found.push(Chunk { kind, data, raw });
        rest = after;
    }
    Ok(found)
}

/// Reads the character card from a PNG. As in SillyTavern, the `ccv3` chunk
/// wins over `chara`, and only `tEXt` chunks count.
pub fn read(png: &[u8]) -> Result<Card, CardError> {
    let chunks = chunks(png)?;
    let card = ["ccv3", "chara"]
        .into_iter()
        .find_map(|name| {
            chunks
                .iter()
                .find(|chunk| chunk.card_keyword() == Some(name))
        })
        .ok_or(CardError::NoCard)?;
    let raw: Value = serde_json::from_slice(&STANDARD.decode(card.text())?)?;
    Ok(Card::from_value(&raw))
}

fn text_chunk(keyword: &str, card: &Value) -> Vec<u8> {
    let mut data = keyword.as_bytes().to_vec();
    data.push(0);
    data.extend_from_slice(STANDARD.encode(card.to_string()).as_bytes());
    data
}

/// Checks that `chunks` are a whole picture's, whatever its size: a card's own
/// picture is copied, never decoded, so no pixel limit applies to it
/// (<https://www.w3.org/TR/png-3/#5ChunkOrdering>).
fn check_structure(chunks: &[Chunk<'_>]) -> Result<(), CardError> {
    let [header, body @ .., end] = chunks else {
        return Err(CardError::Truncated);
    };
    let framed = &header.kind == b"IHDR"
        && &end.kind == b"IEND"
        && !body
            .iter()
            .any(|chunk| matches!(&chunk.kind, b"IHDR" | b"IEND"));
    let pictured = body
        .iter()
        .any(|chunk| &chunk.kind == b"IDAT" && !chunk.data.is_empty());
    if !framed || !pictured {
        return Err(CardError::Truncated);
    }
    match header.data {
        [a, b, c, d, e, f, g, h, _, _, _, _, _]
            if [*a, *b, *c, *d] != [0; 4] && [*e, *f, *g, *h] != [0; 4] =>
        {
            Ok(())
        }
        _ => Err(CardError::Invalid(
            "the PNG header or dimensions are invalid",
        )),
    }
}

/// Returns the PNG with `card` in place of any card it held. Writes a `chara`
/// chunk holding the V2 card and a `ccv3` chunk marked as a V3 card, as
/// SillyTavern does. Every other chunk stays as it is.
pub fn write(png: &[u8], card: &Card) -> Result<Vec<u8>, CardError> {
    let mut kept = chunks(png)?;
    check_structure(&kept)?;
    kept.retain(|chunk| chunk.card_keyword().is_none());
    let end = kept.pop().ok_or(CardError::Truncated)?;

    let v2 = card.to_fields();
    let mut v3 = v2.clone();
    v3.insert("spec".to_owned(), "chara_card_v3".into());
    v3.insert("spec_version".to_owned(), "3.0".into());
    let chara = text_chunk("chara", &Value::Object(v2));
    let ccv3 = text_chunk("ccv3", &Value::Object(v3));

    let mut out = Vec::with_capacity(png.len() + chara.len() + ccv3.len() + 24);
    out.extend_from_slice(SIGNATURE);
    for chunk in &kept {
        out.extend_from_slice(chunk.raw);
    }
    for data in [&chara, &ccv3] {
        encode(*b"tEXt", data, &mut out);
    }
    out.extend_from_slice(end.raw);
    Ok(out)
}
