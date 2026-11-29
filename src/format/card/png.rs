use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use super::Card;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, thiserror::Error)]
pub enum CardError {
    #[error("not a PNG file")]
    NotPng,
    #[error("the PNG ends inside a chunk")]
    Truncated,
    #[error("a PNG chunk fails its checksum")]
    Checksum,
    #[error("the PNG holds no character card")]
    NoCard,
    #[error("the card is not base64: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("the card is not JSON: {0}")]
    Json(#[from] serde_json::Error),
}

struct Chunk<'a> {
    kind: [u8; 4],
    data: &'a [u8],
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

    fn encode(&self, out: &mut Vec<u8>) {
        let mut checksum = crc32fast::Hasher::new();
        checksum.update(&self.kind);
        checksum.update(self.data);
        out.extend_from_slice(
            &u32::try_from(self.data.len())
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        out.extend_from_slice(&self.kind);
        out.extend_from_slice(self.data);
        out.extend_from_slice(&checksum.finalize().to_be_bytes());
    }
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
        found.push(Chunk { kind, data });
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

/// Returns the PNG with `card` in place of any card it held. Writes a `chara`
/// chunk holding the V2 card and a `ccv3` chunk marked as a V3 card, as
/// SillyTavern does. Every other chunk stays as it is.
pub fn write(png: &[u8], card: &Card) -> Result<Vec<u8>, CardError> {
    let mut kept = chunks(png)?;
    kept.retain(|chunk| chunk.card_keyword().is_none());
    let end = kept.pop().ok_or(CardError::Truncated)?;

    let v2 = card.to_fields();
    let mut v3 = v2.clone();
    v3.insert("spec".to_owned(), "chara_card_v3".into());
    v3.insert("spec_version".to_owned(), "3.0".into());
    let chara = text_chunk("chara", &Value::Object(v2));
    let ccv3 = text_chunk("ccv3", &Value::Object(v3));

    let mut out = SIGNATURE.to_vec();
    for chunk in &kept {
        chunk.encode(&mut out);
    }
    for data in [&chara, &ccv3] {
        Chunk {
            kind: *b"tEXt",
            data,
        }
        .encode(&mut out);
    }
    end.encode(&mut out);
    Ok(out)
}
