use crate::provider::backend::{Model, Price};
use crate::provider::error::ProviderError;

#[derive(serde::Deserialize)]
struct Catalog {
    data: Vec<Entry>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Entry {
    id: String,
    name: String,
    context_length: Option<u32>,
    pricing: Pricing,
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Pricing {
    prompt: Option<String>,
    completion: Option<String>,
}

/// Reads the model list OpenRouter serves, dropping the fields a chat has no
/// use for.
/// <https://openrouter.ai/docs/api-reference/list-available-models>
pub(crate) fn parse(body: &str) -> Result<Vec<Model>, ProviderError> {
    let catalog: Catalog = serde_json::from_str(body).map_err(|error| ProviderError::Protocol {
        detail: format!("the model list is not the shape it should be: {error}"),
    })?;
    Ok(catalog.data.into_iter().map(model).collect())
}

fn model(entry: Entry) -> Model {
    Model {
        id: entry.id,
        name: entry.name,
        context_length: entry.context_length.unwrap_or_default(),
        price: Price {
            prompt: dollars(entry.pricing.prompt.as_deref()),
            completion: dollars(entry.pricing.completion.as_deref()),
        },
    }
}

/// A price arrives as a string of US dollars per token.
fn dollars(price: Option<&str>) -> f64 {
    price
        .and_then(|price| price.parse().ok())
        .unwrap_or_default()
}
