//! The keys SillyTavern writes for tool calls: `invokeFunctionTools` and
//! `saveFunctionToolInvocations` of `public/scripts/tool-calling.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/tool-calling.js>).
//! The calls of one reply go into a message of their own, which SillyTavern
//! sends under its own name, hides from the prompt as text, and sends back as
//! the calls and their results.

use serde_json::{Map, Value};

use crate::format::chat::{NewMessage, Timestamp};
use crate::provider::backend::ToolCall;

/// Where the message keeps its calls in `extra`.
pub const KEY: &str = "tool_invocations";

const NO_CONTENT: &str = "[No content]";

/// `isSmallSys`, which SillyTavern shows such a message with.
const SMALL: &str = "isSmallSys";

/// One call and its result, as `extra.tool_invocations` holds it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invocation {
    pub id: String,
    /// The name shown for the tool.
    pub display_name: String,
    pub name: String,
    /// The arguments as the model wrote them.
    pub parameters: String,
    pub result: String,
}

impl Invocation {
    /// The calls a message's `extra` holds. One that is not shaped as
    /// SillyTavern writes it is passed over.
    pub fn read(extra: &Map<String, Value>) -> Vec<Self> {
        extra
            .get(KEY)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|held| {
                let text = |key: &str| match &held[key] {
                    Value::String(text) => Some(text.clone()),
                    Value::Null => None,
                    other => Some(other.to_string()),
                };
                Some(Self {
                    id: text("id")?,
                    name: text("name")?,
                    display_name: text("displayName").unwrap_or_default(),
                    parameters: text("parameters").unwrap_or_default(),
                    result: text("result").unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The result as the request sends it back: `populateChatHistory` sends
    /// an empty one as `[No content]`.
    pub fn sent_result(&self) -> &str {
        if self.result.is_empty() {
            NO_CONTENT
        } else {
            &self.result
        }
    }

    /// The call as the request sends it back.
    pub fn call(&self) -> ToolCall {
        ToolCall {
            id: self.id.clone(),
            name: self.name.clone(),
            arguments: self.parameters.clone(),
        }
    }
}

/// The message that keeps the calls of one reply, as
/// `saveFunctionToolInvocations` writes it.
pub fn message(invocations: &[Invocation], sent_at: Timestamp) -> NewMessage {
    let mut message = NewMessage::system(summary(invocations), sent_at);
    message.extra.insert(SMALL.to_owned(), Value::Bool(true));
    message.extra.insert(
        KEY.to_owned(),
        serde_json::to_value(invocations).unwrap_or_default(),
    );
    message
}

/// `formatToolInvocationMessage`: a `<details>` element whose summary names
/// the tools and whose body is the calls as JSON, each argument list and
/// result read as JSON where it is JSON.
fn summary(invocations: &[Invocation]) -> String {
    let shown: Vec<Value> = invocations
        .iter()
        .map(|invocation| {
            let mut value = serde_json::to_value(invocation).unwrap_or_default();
            for key in ["parameters", "result"] {
                if let Some(Ok(parsed)) = value[key].as_str().map(serde_json::from_str::<Value>) {
                    value[key] = parsed;
                }
            }
            value
        })
        .collect();
    let names = invocations
        .iter()
        .map(|invocation| {
            if invocation.display_name.is_empty() {
                invocation.name.as_str()
            } else {
                invocation.display_name.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let json = serde_json::to_string_pretty(&shown).unwrap_or_default();
    format!(
        "<details><summary>Tool calls: {}</summary><pre><code class=\"language-json\">{}</code></pre></details>",
        escaped(&names),
        escaped(&json)
    )
}

/// Text as `outerHTML` writes a text node: `&`, `<`, `>` and the no-break
/// space escaped.
/// <https://html.spec.whatwg.org/multipage/parsing.html#escapingString>
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            other => out.push(other),
        }
    }
    out
}
