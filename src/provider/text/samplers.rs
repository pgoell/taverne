use serde_json::{Map, Value};

use crate::provider::backend::Sampling;
use crate::provider::text::client::Endpoint::{
    self, Generic, KoboldCpp, LlamaCpp, Ooba, OpenRouter, Tabby, Vllm,
};

/// A text completion preset. [`Sampling`] holds the settings a chat completion
/// takes as well; the rest are the text-completion samplers, which only some
/// servers accept. A setting left `None` is not sent, so the server's own
/// default stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Samplers {
    pub common: Sampling,
    pub typical_p: Option<f64>,
    pub tfs: Option<f64>,
    /// How many tokens back the repetition penalty looks.
    pub repetition_penalty_range: Option<u32>,
    pub smoothing_factor: Option<f64>,
    pub mirostat: Option<Mirostat>,
    pub dynamic_temperature: Option<DynamicTemperature>,
    pub dry: Option<Dry>,
    pub xtc: Option<Xtc>,
    /// Keeps the reply going past the model's end-of-text token.
    pub ignore_eos: bool,
}

/// Mirostat steers the reply towards a perplexity of `tau`. The three numbers
/// mean nothing apart, so a preset holds them together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirostat {
    /// 1 for Mirostat, 2 for Mirostat 2.0.
    pub version: u32,
    pub tau: f64,
    pub eta: f64,
}

/// A temperature that follows how sure the model is of the next token.
/// `range` is how far above and below [`Sampling::temperature`] it may go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicTemperature {
    pub range: f64,
    pub exponent: f64,
}

/// DRY, which penalises a token that would repeat a sequence of at least
/// `allowed_length` tokens, unless a breaker ends the sequence.
#[derive(Clone, Debug, PartialEq)]
pub struct Dry {
    pub multiplier: f64,
    pub base: f64,
    pub allowed_length: u32,
    pub sequence_breakers: Vec<String>,
}

/// XTC, which drops the likeliest tokens above `threshold` with probability
/// `probability`, leaving the less obvious ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xtc {
    pub threshold: f64,
    pub probability: f64,
}

/// One setting of a preset. A server that does not take a setting gets a body
/// without it and names it in `Reply::dropped`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Temperature,
    TopP,
    TopK,
    MinP,
    TopA,
    TypicalP,
    Tfs,
    RepetitionPenalty,
    RepetitionPenaltyRange,
    FrequencyPenalty,
    PresencePenalty,
    SmoothingFactor,
    Mirostat,
    MirostatTau,
    MirostatEta,
    DynamicTemperature,
    DynamicTemperatureExponent,
    DryMultiplier,
    DryBase,
    DryAllowedLength,
    DrySequenceBreakers,
    XtcThreshold,
    XtcProbability,
    MaxTokens,
    Seed,
    IgnoreEos,
    Stop,
}

impl Setting {
    /// Every setting a preset can hold.
    pub const ALL: &'static [Self] = &[
        Self::Temperature,
        Self::TopP,
        Self::TopK,
        Self::MinP,
        Self::TopA,
        Self::TypicalP,
        Self::Tfs,
        Self::RepetitionPenalty,
        Self::RepetitionPenaltyRange,
        Self::FrequencyPenalty,
        Self::PresencePenalty,
        Self::SmoothingFactor,
        Self::Mirostat,
        Self::MirostatTau,
        Self::MirostatEta,
        Self::DynamicTemperature,
        Self::DynamicTemperatureExponent,
        Self::DryMultiplier,
        Self::DryBase,
        Self::DryAllowedLength,
        Self::DrySequenceBreakers,
        Self::XtcThreshold,
        Self::XtcProbability,
        Self::MaxTokens,
        Self::Seed,
        Self::IgnoreEos,
        Self::Stop,
    ];

    /// The name the preset knows the setting by, which is what to show someone
    /// whose server left it out.
    pub fn name(self) -> &'static str {
        TABLE
            .iter()
            .find(|row| row.setting == self)
            .map_or("", |row| row.name)
    }
}

impl std::fmt::Display for Setting {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.name())
    }
}

/// What one setting is called, and which server takes it. A server named in
/// neither list does not take the setting at all; a server in both takes it
/// under both names, which is how a server that reads `stopping_strings` reads
/// `stop` as well.
struct Row {
    setting: Setting,
    /// The name the preset knows the setting by.
    name: &'static str,
    /// The servers that take the setting under `name`.
    plain: &'static [Endpoint],
    /// The servers that take it under a name of their own.
    renamed: &'static [(Endpoint, &'static str)],
}

const fn takes(setting: Setting, name: &'static str, plain: &'static [Endpoint]) -> Row {
    Row {
        setting,
        name,
        plain,
        renamed: &[],
    }
}

const fn takes_as(
    setting: Setting,
    name: &'static str,
    plain: &'static [Endpoint],
    renamed: &'static [(Endpoint, &'static str)],
) -> Row {
    Row {
        setting,
        name,
        plain,
        renamed,
    }
}

/// Which server takes which setting, and under which name. Each
/// [`Endpoint`]'s doc comment links the API this follows.
const TABLE: &[Row] = &[
    takes(Setting::Temperature, "temperature", Endpoint::ALL),
    takes(Setting::TopP, "top_p", Endpoint::ALL),
    takes(
        Setting::TopK,
        "top_k",
        &[OpenRouter, LlamaCpp, Vllm, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::MinP,
        "min_p",
        &[OpenRouter, LlamaCpp, Vllm, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::TopA,
        "top_a",
        &[OpenRouter, Tabby, Ooba, KoboldCpp],
    ),
    takes_as(
        Setting::TypicalP,
        "typical_p",
        &[LlamaCpp, Ooba],
        &[(Tabby, "typical"), (KoboldCpp, "typical")],
    ),
    takes_as(
        Setting::Tfs,
        "tfs",
        &[Tabby, Ooba, KoboldCpp],
        &[(LlamaCpp, "tfs_z")],
    ),
    takes_as(
        Setting::RepetitionPenalty,
        "repetition_penalty",
        &[OpenRouter, Vllm, Tabby, Ooba],
        &[(LlamaCpp, "repeat_penalty"), (KoboldCpp, "rep_pen")],
    ),
    takes_as(
        Setting::RepetitionPenaltyRange,
        "repetition_penalty_range",
        &[Tabby, Ooba],
        &[(LlamaCpp, "repeat_last_n"), (KoboldCpp, "rep_pen_range")],
    ),
    takes(
        Setting::FrequencyPenalty,
        "frequency_penalty",
        &[OpenRouter, LlamaCpp, Vllm, Tabby, Ooba, Generic],
    ),
    takes(Setting::PresencePenalty, "presence_penalty", Endpoint::ALL),
    takes(
        Setting::SmoothingFactor,
        "smoothing_factor",
        &[Tabby, Ooba, KoboldCpp],
    ),
    takes_as(
        Setting::Mirostat,
        "mirostat",
        &[LlamaCpp, KoboldCpp],
        &[(Tabby, "mirostat_mode"), (Ooba, "mirostat_mode")],
    ),
    takes(
        Setting::MirostatTau,
        "mirostat_tau",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::MirostatEta,
        "mirostat_eta",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes_as(
        Setting::DynamicTemperature,
        "dynamic_temperature",
        &[],
        &[(LlamaCpp, "dynatemp_range"), (KoboldCpp, "dynatemp_range")],
    ),
    takes_as(
        Setting::DynamicTemperatureExponent,
        "dynamic_temperature_exponent",
        &[],
        &[
            (LlamaCpp, "dynatemp_exponent"),
            (KoboldCpp, "dynatemp_exponent"),
        ],
    ),
    takes(
        Setting::DryMultiplier,
        "dry_multiplier",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::DryBase,
        "dry_base",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::DryAllowedLength,
        "dry_allowed_length",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::DrySequenceBreakers,
        "dry_sequence_breakers",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::XtcThreshold,
        "xtc_threshold",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(
        Setting::XtcProbability,
        "xtc_probability",
        &[LlamaCpp, Tabby, Ooba, KoboldCpp],
    ),
    takes(Setting::MaxTokens, "max_tokens", Endpoint::ALL),
    takes(Setting::Seed, "seed", Endpoint::ALL),
    takes(Setting::IgnoreEos, "ignore_eos", &[LlamaCpp, Vllm]),
    takes_as(
        Setting::Stop,
        "stop",
        Endpoint::ALL,
        &[(Tabby, "stopping_strings"), (Ooba, "stopping_strings")],
    ),
];

/// The body fields `endpoint` takes for this preset, and the settings it does
/// not take at all, both in the order [`chosen`] walks the preset.
pub(crate) fn map(samplers: &Samplers, endpoint: Endpoint) -> (Map<String, Value>, Vec<Setting>) {
    let mut fields = Map::new();
    let mut dropped = Vec::new();
    for (setting, value) in chosen(samplers) {
        let names = row(setting)
            .map(|row| row.names(endpoint))
            .unwrap_or_default();
        if names.is_empty() {
            dropped.push(setting);
        }
        for name in names {
            fields.insert(name.to_owned(), value.clone());
        }
    }
    (fields, dropped)
}

impl Row {
    fn names(&self, endpoint: Endpoint) -> Vec<&'static str> {
        self.plain
            .iter()
            .filter(|&&taker| taker == endpoint)
            .map(|_| self.name)
            .chain(
                self.renamed
                    .iter()
                    .filter(|(taker, _)| *taker == endpoint)
                    .map(|(_, name)| *name),
            )
            .collect()
    }
}

fn row(setting: Setting) -> Option<&'static Row> {
    TABLE.iter().find(|row| row.setting == setting)
}

/// The settings the preset holds, each with the value to send.
fn chosen(samplers: &Samplers) -> Vec<(Setting, Value)> {
    let common = &samplers.common;
    let mut chosen = Vec::new();
    set(&mut chosen, Setting::Temperature, common.temperature);
    set(&mut chosen, Setting::TopP, common.top_p);
    set(&mut chosen, Setting::TopK, common.top_k);
    set(&mut chosen, Setting::MinP, common.min_p);
    set(&mut chosen, Setting::TopA, common.top_a);
    set(&mut chosen, Setting::TypicalP, samplers.typical_p);
    set(&mut chosen, Setting::Tfs, samplers.tfs);
    set(
        &mut chosen,
        Setting::RepetitionPenalty,
        common.repetition_penalty,
    );
    set(
        &mut chosen,
        Setting::RepetitionPenaltyRange,
        samplers.repetition_penalty_range,
    );
    set(
        &mut chosen,
        Setting::FrequencyPenalty,
        common.frequency_penalty,
    );
    set(
        &mut chosen,
        Setting::PresencePenalty,
        common.presence_penalty,
    );
    set(
        &mut chosen,
        Setting::SmoothingFactor,
        samplers.smoothing_factor,
    );
    let mirostat = samplers.mirostat;
    set(
        &mut chosen,
        Setting::Mirostat,
        mirostat.map(|mirostat| mirostat.version),
    );
    set(
        &mut chosen,
        Setting::MirostatTau,
        mirostat.map(|mirostat| mirostat.tau),
    );
    set(
        &mut chosen,
        Setting::MirostatEta,
        mirostat.map(|mirostat| mirostat.eta),
    );
    let dynamic = samplers.dynamic_temperature;
    set(
        &mut chosen,
        Setting::DynamicTemperature,
        dynamic.map(|dynamic| dynamic.range),
    );
    set(
        &mut chosen,
        Setting::DynamicTemperatureExponent,
        dynamic.map(|dynamic| dynamic.exponent),
    );
    let dry = samplers.dry.as_ref();
    set(
        &mut chosen,
        Setting::DryMultiplier,
        dry.map(|dry| dry.multiplier),
    );
    set(&mut chosen, Setting::DryBase, dry.map(|dry| dry.base));
    set(
        &mut chosen,
        Setting::DryAllowedLength,
        dry.map(|dry| dry.allowed_length),
    );
    set(
        &mut chosen,
        Setting::DrySequenceBreakers,
        dry.map(|dry| dry.sequence_breakers.clone()),
    );
    let xtc = samplers.xtc;
    set(
        &mut chosen,
        Setting::XtcThreshold,
        xtc.map(|xtc| xtc.threshold),
    );
    set(
        &mut chosen,
        Setting::XtcProbability,
        xtc.map(|xtc| xtc.probability),
    );
    set(&mut chosen, Setting::MaxTokens, common.max_tokens);
    set(&mut chosen, Setting::Seed, common.seed);
    set(
        &mut chosen,
        Setting::IgnoreEos,
        samplers.ignore_eos.then_some(true),
    );
    set(
        &mut chosen,
        Setting::Stop,
        (!common.stop.is_empty()).then(|| common.stop.clone()),
    );
    chosen
}

fn set<T: Into<Value>>(chosen: &mut Vec<(Setting, Value)>, setting: Setting, value: Option<T>) {
    if let Some(value) = value {
        chosen.push((setting, value.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::{Setting, TABLE, row};

    /// A setting with no row is left out of every body and reported dropped
    /// everywhere, which no test against one server would show.
    #[test]
    fn every_setting_has_a_row() {
        for setting in Setting::ALL {
            assert!(row(*setting).is_some(), "{setting:?} has no row");
            assert!(!setting.name().is_empty(), "{setting:?} has no name");
        }
        assert_eq!(TABLE.len(), Setting::ALL.len());
    }
}
