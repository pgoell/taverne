//! The one tool taverne builds in, which shows the loop end to end with no
//! server of its own. SillyTavern's dice extension offers the same.

use serde_json::{Value, json};

use crate::prompt::macros::chance;

pub const NAME: &str = "roll_dice";

pub const DESCRIPTION: &str =
    "Rolls dice written in the usual notation, such as 2d6+1 or d20, and gives the total.";

/// The JSON Schema of the arguments.
pub fn parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "formula": {
                "type": "string",
                "description": "The dice to roll, such as 2d6+1 or d20.",
            },
        },
        "required": ["formula"],
    })
}

/// Rolls the formula `arguments` holds with dice drawn from `seed`.
pub fn run(arguments: &Value, seed: u64) -> Result<String, String> {
    let formula = arguments["formula"]
        .as_str()
        .ok_or("the call gave no formula")?
        .trim();
    let total = chance::roll(formula, seed)
        .ok_or_else(|| format!("{formula} is not a dice formula, such as 2d6+1"))?;
    Ok(format!("{formula}: {total}"))
}
