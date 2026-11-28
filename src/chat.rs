use serde_json::Value;

fn is_falsy(line: &Value) -> bool {
    match line {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(_) | Value::Object(_) => false,
    }
}

/// Reads a `.jsonl` chat: the header line, then one message per line. As in
/// SillyTavern, a line that is not JSON, or is an empty value, is dropped.
pub fn parse(text: &str) -> Vec<Value> {
    text.split('\n')
        .filter_map(|line| serde_json::from_str(line).ok())
        .filter(|line| !is_falsy(line))
        .collect()
}

/// Writes a chat as SillyTavern stores it: one line each, no trailing newline.
pub fn render(lines: &[Value]) -> String {
    lines
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}
