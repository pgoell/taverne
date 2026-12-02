use serde_json::{Map, Value};

const BREAKERS: &str = r#"["\n", ":", "\"", "*"]"#;

const OOBA_ORDER: [&str; 21] = [
    "repetition_penalty",
    "presence_penalty",
    "frequency_penalty",
    "dry",
    "temperature",
    "dynamic_temperature",
    "quadratic_sampling",
    "top_n_sigma",
    "top_k",
    "top_p",
    "typical_p",
    "epsilon_cutoff",
    "eta_cutoff",
    "tfs",
    "top_a",
    "min_p",
    "adaptive_p",
    "mirostat",
    "xtc",
    "encoder_repetition_penalty",
    "no_repeat_ngram",
];

const LLAMACPP_ORDER: [&str; 10] = [
    "penalties",
    "dry",
    "top_n_sigma",
    "top_k",
    "typ_p",
    "top_p",
    "min_p",
    "xtc",
    "temperature",
    "adaptive_p",
];

const APHRODITE_ORDER: [&str; 14] = [
    "dry",
    "penalties",
    "no_repeat_ngram",
    "temperature",
    "top_nsigma",
    "top_p_top_k",
    "top_a",
    "min_p",
    "tfs",
    "eta_cutoff",
    "epsilon_cutoff",
    "typical_p",
    "quadratic",
    "xtc",
];

const KOBOLDCPP_ORDER: [i64; 7] = [6, 0, 1, 3, 4, 2, 5];

/// Up to here a `f64` holds every integer exactly, so [`js_number`] can write
/// a whole value as one.
const WHOLE: f64 = 9_007_199_254_740_992.0;

/// A text completion preset, the shape of a file in `TextGen Settings`: the
/// sampler, repetition, DRY, mirostat and sampler-order settings SillyTavern's
/// shipped presets carry.
///
/// A key the file carried that taverne does not name is kept, with the place
/// and the value it had. The settings SillyTavern keeps per connection rather
/// than per preset, such as the model and the server URL, are such keys.
///
/// Every number is a `f64`, as every number in the file is a JavaScript
/// number. [`Self::to_fields`] writes each one back the way JavaScript does,
/// so `0` does not become `0.0`.
#[derive(Clone, Debug, PartialEq)]
pub struct TextCompletion {
    pub temp: f64,
    pub temperature_last: bool,
    pub top_p: f64,
    pub top_k: f64,
    pub top_a: f64,
    pub tfs: f64,
    pub epsilon_cutoff: f64,
    pub eta_cutoff: f64,
    pub typical_p: f64,
    pub min_p: f64,
    pub rep_pen: f64,
    pub rep_pen_range: f64,
    pub rep_pen_decay: f64,
    pub rep_pen_slope: f64,
    pub no_repeat_ngram_size: f64,
    pub penalty_alpha: f64,
    pub num_beams: f64,
    pub length_penalty: f64,
    pub min_length: f64,
    pub encoder_rep_pen: f64,
    pub freq_pen: f64,
    pub presence_pen: f64,
    pub skew: f64,
    pub do_sample: bool,
    pub early_stopping: bool,
    pub dynatemp: bool,
    pub min_temp: f64,
    pub max_temp: f64,
    pub dynatemp_exponent: f64,
    pub smoothing_factor: f64,
    pub smoothing_curve: f64,
    pub dry_allowed_length: f64,
    pub dry_multiplier: f64,
    pub dry_base: f64,
    pub dry_sequence_breakers: String,
    pub dry_penalty_last_n: f64,
    pub add_bos_token: bool,
    pub ban_eos_token: bool,
    pub skip_special_tokens: bool,
    pub mirostat_mode: f64,
    pub mirostat_tau: f64,
    pub mirostat_eta: f64,
    pub guidance_scale: f64,
    pub negative_prompt: String,
    pub grammar_string: String,
    pub json_schema: Value,
    pub json_schema_allow_empty: bool,
    pub banned_tokens: String,
    pub sampler_priority: Vec<String>,
    pub samplers: Vec<String>,
    pub samplers_priorities: Vec<String>,
    pub ignore_eos_token: bool,
    pub spaces_between_special_tokens: bool,
    pub speculative_ngram: bool,
    pub sampler_order: Vec<i64>,
    pub logit_bias: Value,
    pub xtc_threshold: f64,
    pub xtc_probability: f64,
    pub nsigma: f64,
    pub min_keep: f64,
    pub rep_pen_size: f64,
    /// The file as it was read. [`Self::to_fields`] writes the fields over it,
    /// so a key taverne does not know keeps its place and its value.
    kept: Map<String, Value>,
}

impl Default for TextCompletion {
    /// The settings SillyTavern starts with, from `textgenerationwebui_settings`
    /// in `public/scripts/textgen-settings.js`
    /// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/textgen-settings.js>).
    fn default() -> Self {
        Self::from_fields(&Map::new())
    }
}

impl TextCompletion {
    /// Reads a text completion preset. A missing or ill-typed field reads as
    /// the setting SillyTavern starts with.
    pub fn from_fields(fields: &Map<String, Value>) -> Self {
        Self {
            temp: number(fields, "temp", 0.7),
            temperature_last: flag(fields, "temperature_last", true),
            top_p: number(fields, "top_p", 0.5),
            top_k: number(fields, "top_k", 40.0),
            top_a: number(fields, "top_a", 0.0),
            tfs: number(fields, "tfs", 1.0),
            epsilon_cutoff: number(fields, "epsilon_cutoff", 0.0),
            eta_cutoff: number(fields, "eta_cutoff", 0.0),
            typical_p: number(fields, "typical_p", 1.0),
            min_p: number(fields, "min_p", 0.0),
            rep_pen: number(fields, "rep_pen", 1.2),
            rep_pen_range: number(fields, "rep_pen_range", 0.0),
            rep_pen_decay: number(fields, "rep_pen_decay", 0.0),
            rep_pen_slope: number(fields, "rep_pen_slope", 1.0),
            no_repeat_ngram_size: number(fields, "no_repeat_ngram_size", 0.0),
            penalty_alpha: number(fields, "penalty_alpha", 0.0),
            num_beams: number(fields, "num_beams", 1.0),
            length_penalty: number(fields, "length_penalty", 1.0),
            min_length: number(fields, "min_length", 0.0),
            encoder_rep_pen: number(fields, "encoder_rep_pen", 1.0),
            freq_pen: number(fields, "freq_pen", 0.0),
            presence_pen: number(fields, "presence_pen", 0.0),
            skew: number(fields, "skew", 0.0),
            do_sample: flag(fields, "do_sample", true),
            early_stopping: flag(fields, "early_stopping", false),
            dynatemp: flag(fields, "dynatemp", false),
            min_temp: number(fields, "min_temp", 0.0),
            max_temp: number(fields, "max_temp", 2.0),
            dynatemp_exponent: number(fields, "dynatemp_exponent", 1.0),
            smoothing_factor: number(fields, "smoothing_factor", 0.0),
            smoothing_curve: number(fields, "smoothing_curve", 1.0),
            dry_allowed_length: number(fields, "dry_allowed_length", 2.0),
            dry_multiplier: number(fields, "dry_multiplier", 0.0),
            dry_base: number(fields, "dry_base", 1.75),
            dry_sequence_breakers: text(fields, "dry_sequence_breakers", BREAKERS),
            dry_penalty_last_n: number(fields, "dry_penalty_last_n", 0.0),
            add_bos_token: flag(fields, "add_bos_token", true),
            ban_eos_token: flag(fields, "ban_eos_token", false),
            skip_special_tokens: flag(fields, "skip_special_tokens", true),
            mirostat_mode: number(fields, "mirostat_mode", 0.0),
            mirostat_tau: number(fields, "mirostat_tau", 5.0),
            mirostat_eta: number(fields, "mirostat_eta", 0.1),
            guidance_scale: number(fields, "guidance_scale", 1.0),
            negative_prompt: text(fields, "negative_prompt", ""),
            grammar_string: text(fields, "grammar_string", ""),
            json_schema: free(fields, "json_schema", Value::Null),
            json_schema_allow_empty: flag(fields, "json_schema_allow_empty", false),
            banned_tokens: text(fields, "banned_tokens", ""),
            sampler_priority: names(fields, "sampler_priority", &OOBA_ORDER),
            samplers: names(fields, "samplers", &LLAMACPP_ORDER),
            samplers_priorities: names(fields, "samplers_priorities", &APHRODITE_ORDER),
            ignore_eos_token: flag(fields, "ignore_eos_token", false),
            spaces_between_special_tokens: flag(fields, "spaces_between_special_tokens", true),
            speculative_ngram: flag(fields, "speculative_ngram", false),
            sampler_order: order(fields, "sampler_order", &KOBOLDCPP_ORDER),
            logit_bias: free(fields, "logit_bias", Value::Array(Vec::new())),
            xtc_threshold: number(fields, "xtc_threshold", 0.1),
            xtc_probability: number(fields, "xtc_probability", 0.0),
            nsigma: number(fields, "nsigma", 0.0),
            min_keep: number(fields, "min_keep", 0.0),
            rep_pen_size: number(fields, "rep_pen_size", 0.0),
            kept: fields.clone(),
        }
    }

    /// The preset as a preset folder writes it: the keys the file carried, the
    /// fields over them, and any field the file lacked added at the end.
    pub fn to_fields(&self) -> Map<String, Value> {
        self.over(&self.kept)
    }

    /// The preset's settings over `held`: every setting this shape names takes
    /// the preset's value, and every other key of `held` keeps its place and
    /// its value. That is what selecting a preset does to
    /// `textgenerationwebui_settings`, where the server type, its address and
    /// its model are keys SillyTavern holds per connection rather than per
    /// preset, and a key the preset's file carries that this shape does not
    /// name is left out, as `setSettingByName` writes only the settings it
    /// knows
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/textgen-settings.js>).
    pub fn over(&self, held: &Map<String, Value>) -> Map<String, Value> {
        let mut fields = held.clone();
        for (key, value) in [
            ("temp", js_number(self.temp)),
            ("temperature_last", self.temperature_last.into()),
            ("top_p", js_number(self.top_p)),
            ("top_k", js_number(self.top_k)),
            ("top_a", js_number(self.top_a)),
            ("tfs", js_number(self.tfs)),
            ("epsilon_cutoff", js_number(self.epsilon_cutoff)),
            ("eta_cutoff", js_number(self.eta_cutoff)),
            ("typical_p", js_number(self.typical_p)),
            ("min_p", js_number(self.min_p)),
            ("rep_pen", js_number(self.rep_pen)),
            ("rep_pen_range", js_number(self.rep_pen_range)),
            ("rep_pen_decay", js_number(self.rep_pen_decay)),
            ("rep_pen_slope", js_number(self.rep_pen_slope)),
            ("no_repeat_ngram_size", js_number(self.no_repeat_ngram_size)),
            ("penalty_alpha", js_number(self.penalty_alpha)),
            ("num_beams", js_number(self.num_beams)),
            ("length_penalty", js_number(self.length_penalty)),
            ("min_length", js_number(self.min_length)),
            ("encoder_rep_pen", js_number(self.encoder_rep_pen)),
            ("freq_pen", js_number(self.freq_pen)),
            ("presence_pen", js_number(self.presence_pen)),
            ("skew", js_number(self.skew)),
            ("do_sample", self.do_sample.into()),
            ("early_stopping", self.early_stopping.into()),
            ("dynatemp", self.dynatemp.into()),
            ("min_temp", js_number(self.min_temp)),
            ("max_temp", js_number(self.max_temp)),
            ("dynatemp_exponent", js_number(self.dynatemp_exponent)),
            ("smoothing_factor", js_number(self.smoothing_factor)),
            ("smoothing_curve", js_number(self.smoothing_curve)),
            ("dry_allowed_length", js_number(self.dry_allowed_length)),
            ("dry_multiplier", js_number(self.dry_multiplier)),
            ("dry_base", js_number(self.dry_base)),
            (
                "dry_sequence_breakers",
                self.dry_sequence_breakers.clone().into(),
            ),
            ("dry_penalty_last_n", js_number(self.dry_penalty_last_n)),
            ("add_bos_token", self.add_bos_token.into()),
            ("ban_eos_token", self.ban_eos_token.into()),
            ("skip_special_tokens", self.skip_special_tokens.into()),
            ("mirostat_mode", js_number(self.mirostat_mode)),
            ("mirostat_tau", js_number(self.mirostat_tau)),
            ("mirostat_eta", js_number(self.mirostat_eta)),
            ("guidance_scale", js_number(self.guidance_scale)),
            ("negative_prompt", self.negative_prompt.clone().into()),
            ("grammar_string", self.grammar_string.clone().into()),
            ("json_schema", self.json_schema.clone()),
            (
                "json_schema_allow_empty",
                self.json_schema_allow_empty.into(),
            ),
            ("banned_tokens", self.banned_tokens.clone().into()),
            ("sampler_priority", self.sampler_priority.clone().into()),
            ("samplers", self.samplers.clone().into()),
            (
                "samplers_priorities",
                self.samplers_priorities.clone().into(),
            ),
            ("ignore_eos_token", self.ignore_eos_token.into()),
            (
                "spaces_between_special_tokens",
                self.spaces_between_special_tokens.into(),
            ),
            ("speculative_ngram", self.speculative_ngram.into()),
            ("sampler_order", self.sampler_order.clone().into()),
            ("logit_bias", self.logit_bias.clone()),
            ("xtc_threshold", js_number(self.xtc_threshold)),
            ("xtc_probability", js_number(self.xtc_probability)),
            ("nsigma", js_number(self.nsigma)),
            ("min_keep", js_number(self.min_keep)),
            ("rep_pen_size", js_number(self.rep_pen_size)),
        ] {
            fields.insert(key.to_owned(), value);
        }
        fields
    }
}

/// A number as `JSON.stringify` writes it: a whole value loses its fraction
/// and a value that is not finite becomes `null`, as ECMAScript's
/// `Number::toString` and `SerializeJSONProperty` give them
/// (<https://tc39.es/ecma262/#sec-numeric-types-number-tostring>). A whole
/// value too large to hold exactly keeps its fraction, where JavaScript writes
/// an exponent taverne would have to spell out itself.
fn js_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() <= WHOLE {
        return Value::from(value as i64);
    }
    Value::from(value)
}

fn number(fields: &Map<String, Value>, key: &str, fallback: f64) -> f64 {
    match fields.get(key) {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(fallback),
        Some(Value::String(text)) => text.parse().unwrap_or(fallback),
        _ => fallback,
    }
}

fn flag(fields: &Map<String, Value>, key: &str, fallback: bool) -> bool {
    match fields.get(key) {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => text.parse().unwrap_or(fallback),
        _ => fallback,
    }
}

fn text(fields: &Map<String, Value>, key: &str, fallback: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_owned()
}

fn free(fields: &Map<String, Value>, key: &str, fallback: Value) -> Value {
    fields.get(key).cloned().unwrap_or(fallback)
}

fn names(fields: &Map<String, Value>, key: &str, fallback: &[&str]) -> Vec<String> {
    match fields.get(key).and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        None => fallback.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn order(fields: &Map<String, Value>, key: &str, fallback: &[i64]) -> Vec<i64> {
    match fields.get(key).and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .filter_map(Value::as_f64)
            .map(|slot| slot as i64)
            .collect(),
        None => fallback.to_vec(),
    }
}
