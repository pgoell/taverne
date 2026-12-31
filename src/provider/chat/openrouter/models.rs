use crate::provider::backend::{Inputs, Model, Price};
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
    architecture: Architecture,
    supported_parameters: Vec<String>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Architecture {
    input_modalities: Vec<String>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Pricing {
    prompt: Option<String>,
    completion: Option<String>,
    input_cache_read: Option<String>,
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
    let modalities = entry.architecture.input_modalities;
    let takes = |name: &str| modalities.iter().any(|found| found == name);
    let reasoning = entry
        .supported_parameters
        .iter()
        .any(|parameter| parameter == "reasoning");
    Model {
        id: entry.id,
        name: entry.name,
        context_length: entry.context_length.unwrap_or_default(),
        price: Price {
            prompt: dollars(entry.pricing.prompt.as_deref()),
            completion: dollars(entry.pricing.completion.as_deref()),
            cache_read: optional_dollars(entry.pricing.input_cache_read.as_deref()),
        },
        inputs: Inputs {
            image: takes("image"),
            video: takes("video"),
            audio: takes("audio"),
        },
        reasoning,
    }
}

/// A price arrives as a string of US dollars per token.
fn dollars(price: Option<&str>) -> f64 {
    optional_dollars(price).unwrap_or_default()
}

fn optional_dollars(price: Option<&str>) -> Option<f64> {
    price
        .and_then(|price| price.parse::<f64>().ok())
        .filter(|price| price.is_finite() && *price >= 0.0)
}
