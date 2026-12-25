//! Data formats: `from json` turns text into data, and `to json` writes it as text.

use serde_json::Value as JsonValue;

use super::input::{read_text, read_value};
use super::{Builtin, BuiltinCall, BuiltinResult};
use crate::error::{ErrorKind, ResultWithoutPlace, line_and_column};
use crate::table::column_names;
use crate::value::Value;

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "from",
        run: from,
        has_unix_twin: false,
    },
    Builtin {
        name: "to",
        run: to,
        has_unix_twin: false,
    },
];

/// `from <format>`: reads text as data.
fn from(call: BuiltinCall) -> BuiltinResult {
    let format = format_name("from", &call.arguments, &["json", "csv", "yaml", "toml", "lines"])?;
    let command = format!("from {format}");
    let text = read_text(&command, call.input)?;
    parse(&format, &text).map_err(|reason| ErrorKind::Message(format!("{command}: {reason}")))
}

/// `to <format>`: writes data as text.
fn to(call: BuiltinCall) -> BuiltinResult {
    let format = format_name("to", &call.arguments, &["json", "csv", "yaml"])?;
    let command = format!("to {format}");
    let value = read_value(&command, call.input)?;
    let text = match format.as_str() {
        "json" => serde_json::to_string_pretty(&to_json(&value)).map_err(|error| error.to_string()),
        "yaml" => yaml_serde::to_string(&to_json(&value)).map_err(|error| error.to_string()),
        _ => to_csv(value),
    };
    match text {
        // Printing adds the last newline again.
        Ok(text) => Ok(Value::String(text.trim_end().to_string())),
        Err(reason) => Err(ErrorKind::Message(format!("{command}: {reason}"))),
    }
}

/// The format in `from json` or `to json`, if it is one that the command supports.
fn format_name(command: &str, arguments: &[Value], supported: &[&str]) -> ResultWithoutPlace<String> {
    let [format] = arguments else {
        let message = format!("{command}: expected one format: {}", supported.join(", "));
        return Err(ErrorKind::Message(message));
    };
    let format = format.to_string();
    if !supported.contains(&format.as_str()) {
        let message = format!(
            "{command}: unknown format `{format}`. Use one of: {}",
            supported.join(", ")
        );
        return Err(ErrorKind::Message(message));
    }
    Ok(format)
}

/// Reads text in one of the formats of `from`. An error is only the reason, without the command.
pub fn parse(format: &str, text: &str) -> Result<Value, String> {
    match format {
        "json" => parse_json(text).map_err(|error| error.to_string()),
        // YAML has the same kinds of data as JSON.
        "yaml" | "yml" => match yaml_serde::from_str(text) {
            Ok(json) => Ok(from_json(json)),
            Err(error) => Err(error.to_string()),
        },
        "toml" => parse_toml(text),
        "csv" => parse_csv(text).map_err(|error| error.to_string()),
        "lines" => Ok(Value::List(
            text.lines().map(|line| Value::String(line.to_string())).collect(),
        )),
        _ => Err(format!("unknown format `{format}`")),
    }
}

/// Text with several JSON values, usually one per line, becomes a list. Programs
/// write tables that way, as in `docker ps --format json`.
fn parse_json(text: &str) -> Result<Value, serde_json::Error> {
    let mut values = Vec::new();
    for json in serde_json::Deserializer::from_str(text).into_iter() {
        values.push(from_json(json?));
    }
    if values.len() == 1 {
        return Ok(values.remove(0));
    }
    Ok(Value::List(values))
}

fn from_json(json: JsonValue) -> Value {
    match json {
        JsonValue::Null => Value::Null,
        JsonValue::Bool(value) => Value::Bool(value),
        // A number that isn't a whole one, or is too large for an integer, is a float.
        JsonValue::Number(number) => match number.as_i64() {
            Some(integer) => Value::Int(integer),
            None => Value::Float(number.as_f64().unwrap_or(f64::NAN)),
        },
        JsonValue::String(text) => Value::String(text),
        JsonValue::Array(items) => Value::List(items.into_iter().map(from_json).collect()),
        JsonValue::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name, from_json(value)))
                .collect(),
        ),
    }
}

/// Sizes become bytes and durations become milliseconds, because other programs
/// read numbers more easily than `1.5kb`.
pub fn to_json(value: &Value) -> JsonValue {
    match value {
        Value::Null => JsonValue::Null,
        Value::Bool(value) => (*value).into(),
        Value::Int(number) => (*number).into(),
        Value::Float(number) => (*number).into(),
        Value::Size(amount) | Value::Duration(amount) => (*amount).into(),
        Value::List(items) => items.iter().map(to_json).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| (name.clone(), to_json(value)))
            .collect(),
        Value::Range { start, end } => (*start..=*end).collect(),
        other => other.to_string().into(),
    }
}

fn parse_toml(text: &str) -> Result<Value, String> {
    match toml::from_str(text) {
        Ok(table) => Ok(from_toml(toml::Value::Table(table))),
        // The full message of `toml` draws the code over several lines, so take
        // only the reason and add the place ourselves.
        Err(error) => {
            let position = error.span().map_or(0, |span| span.start);
            let (line, column) = line_and_column(text, position);
            Err(format!("{} at line {line} column {column}", error.message()))
        }
    }
}

fn from_toml(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text),
        toml::Value::Integer(number) => Value::Int(number),
        toml::Value::Float(number) => Value::Float(number),
        toml::Value::Boolean(value) => Value::Bool(value),
        toml::Value::Datetime(date) => Value::String(date.to_string()),
        toml::Value::Array(items) => Value::List(items.into_iter().map(from_toml).collect()),
        toml::Value::Table(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name, from_toml(value)))
                .collect(),
        ),
    }
}

/// A CSV file as a table. Its first line has the names of the columns.
fn parse_csv(text: &str) -> Result<Value, csv::Error> {
    let mut reader = csv::Reader::from_reader(text.as_bytes());
    let names = reader.headers()?.clone();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record?;
        let fields = names.iter().zip(record.iter());
        rows.push(Value::Object(
            fields
                .map(|(name, cell)| (name.to_string(), value_from_cell(cell)))
                .collect(),
        ));
    }
    Ok(Value::List(rows))
}

fn to_csv(value: Value) -> Result<String, String> {
    // A single object is a table with one row.
    let rows = match value {
        Value::List(rows) => rows,
        other => vec![other],
    };
    let names = column_names(&rows).ok_or("expected a table (a list of objects)")?;

    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(&names).map_err(|error| error.to_string())?;
    for row in &rows {
        let mut cells = Vec::new();
        for name in &names {
            let cell = match row {
                Value::Object(fields) => fields.get(name).unwrap_or(&Value::Null),
                _ => &Value::Null,
            };
            cells.push(match to_json(cell) {
                JsonValue::Null => String::new(),
                JsonValue::String(text) => text,
                other => other.to_string(),
            });
        }
        writer.write_record(&cells).map_err(|error| error.to_string())?;
    }
    let bytes = writer.into_inner().map_err(|error| error.to_string())?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

/// The value of a cell in a table that was written as text. Formats like CSV
/// don't say which cells are numbers, so we have to guess from how they look.
pub fn value_from_cell(cell: &str) -> Value {
    match cell {
        "" => Value::Null,
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => number_from_cell(cell).unwrap_or_else(|| Value::String(cell.to_string())),
    }
}

/// `None` when the cell isn't a number, or when it would lose something as one:
/// the zero of the zip code `08001`, or the last digits of a very long id.
fn number_from_cell(cell: &str) -> Option<Value> {
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    let has_other_characters = digits.contains(|character: char| !character.is_ascii_digit() && character != '.');
    let has_extra_zero = digits.starts_with('0') && digits.len() > 1 && !digits.starts_with("0.");
    if has_other_characters || has_extra_zero {
        return None;
    }
    if digits.contains('.') {
        cell.parse().ok().map(Value::Float)
    } else {
        cell.parse().ok().map(Value::Int)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(format: &str, text: &str) -> String {
        parse(format, text).unwrap().to_string()
    }

    #[test]
    fn reads_each_format() {
        let expected = r#"{b: [1, 2.5, null], a: {ok: true}}"#;
        assert_eq!(parsed("json", r#"{"b": [1, 2.5, null], "a": {"ok": true}}"#), expected);
        assert_eq!(parsed("yaml", "b: [1, 2.5, null]\na:\n  ok: true\n"), expected);
        assert_eq!(
            parsed("toml", "day = 2026-12-25\n[package]\nname = \"fresh\""),
            r#"{day: "2026-12-25", package: {name: "fresh"}}"#
        );
        assert_eq!(parsed("lines", "one\r\ntwo\n"), r#"["one", "two"]"#);
        assert_eq!(parsed("yaml", "200: ok"), r#"{200: "ok"}"#);
    }

    #[test]
    fn reads_json_with_one_value_per_line() {
        assert_eq!(parsed("json", "{\"id\": 1}\n{\"id\": 2}\n"), "[{id: 1}, {id: 2}]");
        assert_eq!(parsed("json", ""), "[]");
    }

    #[test]
    fn reads_the_cells_of_a_csv() {
        let text = "name,age,zip\n\"Ana, B\",31,08001\nBo,,-1.50\n";
        assert_eq!(
            parsed("csv", text),
            r#"[{name: "Ana, B", age: 31, zip: "08001"}, {name: "Bo", age: null, zip: -1.5}]"#
        );
    }

    #[test]
    fn only_clear_numbers_become_numbers() {
        assert_eq!(value_from_cell("0"), Value::Int(0));
        assert_eq!(value_from_cell("0.5"), Value::Float(0.5));
        for text in ["-", ".", "1.2.3", "+34600", "12e4567", "nan", "123456789012345678901"] {
            assert_eq!(value_from_cell(text), Value::String(text.to_string()));
        }
    }

    #[test]
    fn explains_what_is_wrong() {
        let reason = |format, text| parse(format, text).unwrap_err();
        assert!(reason("json", "{\"a\": }").contains("line 1 column 7"));
        assert!(reason("toml", "a = 1\nb = ").contains("line 2 column"));
        assert!(reason("csv", "a,b\n1\n").contains("line: 2"));
    }

    #[test]
    fn writes_csv() {
        let table = parse("json", r#"[{"a": "x,y", "b": [1, 2]}, {"a": null, "c": 1}]"#).unwrap();
        assert_eq!(to_csv(table).unwrap(), "a,b,c\n\"x,y\",\"[1,2]\",\n,,1\n");
        assert!(to_csv(Value::Int(1)).is_err());
    }

    #[test]
    fn writes_sizes_as_bytes() {
        let json = to_json(&Value::List(vec![Value::Size(1536), Value::Duration(2000)]));
        assert_eq!(json.to_string(), "[1536,2000]");
    }
}
