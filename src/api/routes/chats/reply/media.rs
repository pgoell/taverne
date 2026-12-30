//! The attachments of a turn's messages in its prompt: each file's text ahead
//! of its message's, as SillyTavern's `appendFileContent` in
//! `public/scripts/chats.js` puts it, and each picture, video or sound sent
//! with its message where the preset and the model allow it, else left out
//! and said so.

use std::borrow::Cow;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use utoipa::ToSchema;

use super::turn::chat::preset::Inlining;
use crate::api::state::Shared;
use crate::format::chat::{Chat, Media, MediaKind};
use crate::prompt::build::chat_completion::message::{Message, Source};
use crate::provider::backend::{Inputs, Medium};
use crate::store::data_dir::attachments::Attachments;

/// The media of one message of the prompt, waiting to be sent with it.
#[derive(Clone, Debug)]
pub(super) struct Pending {
    /// Its index in the prompt.
    at: usize,
    /// Its index in the chat.
    message: usize,
    media: Vec<Media>,
}

/// An attachment the prompt goes without, and why.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[schema(as = reply::LeftOut)]
pub struct LeftOut {
    /// The index in the chat of the message that carries it.
    pub message: usize,
    pub url: String,
    pub reason: String,
}

/// `chat` with the text of each file a message carries ahead of the message's
/// own, a blank line between each. A file that cannot be read is left out.
pub(super) fn with_files<'a>(
    shared: &Shared,
    chat: &'a Chat,
    left_out: &mut Vec<LeftOut>,
) -> Cow<'a, Chat> {
    let store = Attachments::new(shared.data().clone());
    let mut copy = Cow::Borrowed(chat);
    for (index, message) in chat.messages().enumerate() {
        if message.hidden() {
            continue;
        }
        let mut texts = Vec::new();
        for file in message.attachments().files {
            match file.text.map_or_else(|| store.text(&file.url), Ok) {
                Ok(text) => texts.push(text),
                Err(error) => left_out.push(LeftOut {
                    message: index,
                    url: file.url,
                    reason: error.to_string(),
                }),
            }
        }
        if !texts.is_empty() {
            texts.push(message.text().to_owned());
            let _ = copy.to_mut().edit(index, &texts.join("\n\n"));
        }
    }
    copy
}

/// The media each message of `prompt` that came from `chat` carries, where
/// the message sends its media at all.
pub(super) fn pending(prompt: &[Message], chat: &Chat) -> Vec<Pending> {
    prompt
        .iter()
        .enumerate()
        .filter_map(|(at, message)| {
            let Source::ChatMessage(index) = message.source else {
                return None;
            };
            let attached = chat.message(index)?.attachments();
            (attached.inline && !attached.media.is_empty()).then_some(Pending {
                at,
                message: index,
                media: attached.media,
            })
        })
        .collect()
}

/// Sends each pending medium with its message of `request`, or leaves it out
/// with the reason: the preset does not send its kind, the model takes no
/// such input, or the file cannot be read.
pub(super) async fn attach(
    shared: &Shared,
    pending: Vec<Pending>,
    inlining: Inlining,
    request: &mut crate::provider::backend::Request,
    left_out: &mut Vec<LeftOut>,
) {
    if pending.is_empty() {
        return;
    }
    let store = Attachments::new(shared.data().clone());
    let mut inputs: Option<Result<Inputs, String>> = None;
    for found in pending {
        for media in found.media {
            let mut leave = |reason: String| {
                left_out.push(LeftOut {
                    message: found.message,
                    url: media.url.clone(),
                    reason,
                });
            };
            let (wanted, key) = match media.kind {
                MediaKind::Image => (inlining.image, "image_inlining"),
                MediaKind::Video => (inlining.video, "video_inlining"),
                MediaKind::Audio => (inlining.audio, "audio_inlining"),
            };
            let kind = media.kind.as_str();
            if !wanted {
                leave(format!("the preset sends no {kind}: turn on its {key}"));
                continue;
            }
            if inputs.is_none() {
                inputs = Some(
                    shared
                        .inputs(&request.model)
                        .await
                        .map_err(|error| error.to_string()),
                );
            }
            let takes = match inputs.as_ref() {
                Some(Ok(inputs)) => match media.kind {
                    MediaKind::Image => inputs.image,
                    MediaKind::Video => inputs.video,
                    MediaKind::Audio => inputs.audio,
                },
                Some(Err(error)) => {
                    leave(format!(
                        "the model list could not say whether the model takes {kind}: {error}"
                    ));
                    continue;
                }
                None => false,
            };
            if !takes {
                leave(format!("{} takes no {kind}", request.model));
                continue;
            }
            match store.read(&media.url) {
                Ok(stored) => {
                    let data = STANDARD.encode(&stored.bytes);
                    let medium = match media.kind {
                        MediaKind::Image => Medium::Image {
                            url: format!("data:{};base64,{data}", stored.mime),
                            detail: inlining.detail,
                        },
                        MediaKind::Video => Medium::Video {
                            url: format!("data:{};base64,{data}", stored.mime),
                        },
                        MediaKind::Audio => Medium::Audio {
                            format: audio_format(stored.mime).to_owned(),
                            data,
                        },
                    };
                    if let Some(message) = request.messages.get_mut(found.at) {
                        message.media.push(medium);
                    }
                }
                Err(error) => leave(error.to_string()),
            }
        }
    }
}

/// The `format` OpenRouter's `input_audio` names a sound's type by.
fn audio_format(mime: &str) -> &str {
    match mime {
        "audio/mpeg" => "mp3",
        other => other.strip_prefix("audio/").unwrap_or(other),
    }
}
