use serde_json::Value;

use crate::store::settings::file::Settings;
use crate::store::settings::secrets::Service;

const SOURCE: [&str; 2] = ["oai_settings", "chat_completion_source"];
const CUSTOM_URL: [&str; 2] = ["oai_settings", "custom_url"];

/// The chat completion providers taverne speaks to directly. The rest of
/// [`Service`] are text completion servers.
pub const CHAT: [Service; 12] = [
    Service::OpenRouter,
    Service::OpenAi,
    Service::Claude,
    Service::MakerSuite,
    Service::MistralAi,
    Service::Cohere,
    Service::Perplexity,
    Service::Groq,
    Service::DeepSeek,
    Service::XAi,
    Service::SubQ,
    Service::Custom,
];

/// `OR_Website`, the model SillyTavern keeps for "whichever model the
/// OpenRouter account picks", which no API takes as a model
/// (`openrouter_website_model` of `public/scripts/openai.js`,
/// <https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>).
const ACCOUNT_MODEL: &str = "OR_Website";

/// Whether `model` names a model to ask for, rather than nothing or
/// SillyTavern's placeholder for a model it leaves to the account.
pub fn chosen(model: &str) -> bool {
    !model.is_empty() && model != ACCOUNT_MODEL
}

/// The chat completion provider the settings connect to, as SillyTavern's
/// `oai_settings` holds it: `chat_completion_source`, the model it keeps for
/// that source, and a custom server's `custom_url`. Settings that name no
/// source connect to OpenRouter.
///
/// ```
/// use taverne::store::settings::file::Settings;
/// use taverne::store::settings::secrets::Service;
/// use taverne::store::settings::profiles::source::Source;
///
/// let mut settings = Settings::parse("{}").expect("parses");
/// assert_eq!(Source::read(&settings).expect("known").service, Service::OpenRouter);
/// Source {
///     service: Service::MakerSuite,
///     model: Some("gemini-2.5-pro".to_owned()),
///     url: None,
/// }
/// .save(&mut settings);
/// let read = Source::read(&settings).expect("known");
/// assert_eq!(read.service, Service::MakerSuite);
/// assert_eq!(read.model.as_deref(), Some("gemini-2.5-pro"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub service: Service,
    /// `None` when the settings keep no model for the source, or keep
    /// [`chosen`]'s placeholder.
    pub model: Option<String>,
    /// A custom server's URL, `None` for every other provider.
    pub url: Option<String>,
}

impl Source {
    /// The source the settings name. `Err` holds the name of a source taverne
    /// does not speak to.
    pub fn read(settings: &Settings) -> Result<Self, String> {
        let text = |path: &[&str]| {
            settings
                .at(path)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let slug = text(&SOURCE).unwrap_or_else(|| Service::OpenRouter.slug().to_owned());
        let service = Service::from_slug(&slug)
            .filter(|service| CHAT.contains(service))
            .ok_or(slug)?;
        Ok(Self {
            service,
            model: text(&["oai_settings", &model_key(service.slug())])
                .filter(|model| chosen(model)),
            url: (service == Service::Custom)
                .then(|| text(&CUSTOM_URL))
                .flatten(),
        })
    }

    /// Writes the source, and its model and URL when it has them, leaving the
    /// models kept for other sources as they are.
    pub fn save(&self, settings: &mut Settings) {
        settings.set(&SOURCE, Value::from(self.service.slug()));
        if let Some(model) = &self.model {
            settings.set(
                &["oai_settings", &model_key(self.service.slug())],
                Value::from(model.as_str()),
            );
        }
        if let Some(url) = self
            .url
            .as_ref()
            .filter(|_| self.service == Service::Custom)
        {
            settings.set(&CUSTOM_URL, Value::from(url.as_str()));
        }
    }
}

/// The `oai_settings` key the model of chat completion source `api` sits
/// under, `{source}_model` but for Google AI Studio's.
pub fn model_key(api: &str) -> String {
    match api {
        "makersuite" => "google_model".to_owned(),
        api => format!("{api}_model"),
    }
}
