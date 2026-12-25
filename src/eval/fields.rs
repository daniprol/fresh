//! Goes inside values: `file.size`, `files[0]` and `users[0].name = "Ada"`.

use std::path::Path;

use indexmap::IndexMap;

use crate::error::{ErrorKind, ResultWithoutPlace};
use crate::value::Value;

/// `value.name`
///
/// Besides the fields of an object, there is `length` for lists and text, and
/// `stem` and `extension` for file names: those of `photos/cat.png` are `cat`
/// and `png`. The files that `ls` gives have them too. The output of a command
/// has `stdout`, `stderr` and `code`, and all the fields of text.
pub fn get_field(value: &Value, name: &str) -> ResultWithoutPlace<Value> {
    if let Value::Object(fields) = value
        && let Some(field) = fields.get(name)
    {
        return Ok(field.clone());
    }
    if let Value::CommandOutput(output) = value {
        return match name {
            "stdout" => Ok(Value::String(output.stdout.clone())),
            "stderr" => Ok(Value::String(output.stderr.clone())),
            "code" => Ok(Value::Int(output.exit_code().into())),
            _ => get_field(&value.clone().without_details()?, name),
        };
    }
    match (value, name) {
        (Value::List(items), "length") => Ok(whole_number(items.len())),
        // `saturating` stops at the largest number there is, instead of failing.
        (Value::Range { start, end }, "length") => Ok(Value::Int(end.saturating_sub(*start).saturating_add(1).max(0))),
        (Value::String(text), "length") => Ok(whole_number(text.chars().count())),
        (Value::String(path), "stem" | "extension") => Ok(part_of_file_name(path, name)),
        (Value::Object(fields), "stem" | "extension") => match fields.get("path") {
            Some(Value::String(path)) => Ok(part_of_file_name(path, name)),
            _ => Err(missing_field(fields, name)),
        },
        (Value::Object(fields), _) => Err(missing_field(fields, name)),
        (Value::String(_), _) => Err(ErrorKind::Message(format!(
            "text has no field `{name}`. To write more text right after a variable, use braces: `${{variable}}.{name}`"
        ))),
        (other, _) => Err(ErrorKind::Message(format!(
            "{} has no field `{name}`",
            other.type_name()
        ))),
    }
}

/// Every name that [`get_field`] accepts for this value.
pub fn field_names(value: &Value) -> Vec<&str> {
    match value {
        Value::Object(fields) => {
            let mut names: Vec<&str> = fields.keys().map(String::as_str).collect();
            if let Some(Value::String(_)) = fields.get("path") {
                names.extend(["stem", "extension"]);
            }
            names
        }
        Value::List(_) | Value::Range { .. } => vec!["length"],
        Value::String(_) => vec!["length", "stem", "extension"],
        Value::CommandOutput(_) => vec!["stdout", "stderr", "code", "length", "stem", "extension"],
        _ => Vec::new(),
    }
}

/// `value[index]`. A negative index counts from the end: `files[-1]` is the last one.
pub fn get_item(value: &Value, index: &Value) -> ResultWithoutPlace<Value> {
    match (value, index) {
        (Value::List(items), Value::Int(index)) => {
            let position = position_in_list(*index, items.len())?;
            Ok(items[position].clone())
        }
        (Value::Object(_), Value::String(name)) => get_field(value, name),
        _ => Err(wrong_index(value, index)),
    }
}

/// Replaces what is at `keys` inside `place`: for `users[0].name`, the keys are
/// `0` and `"name"`. The last key of an object may be new. Every other must exist.
pub fn set_inside(place: &mut Value, keys: &[Value], new_value: Value) -> ResultWithoutPlace<()> {
    let [key, inner_keys @ ..] = keys else {
        *place = new_value;
        return Ok(());
    };
    let inner_place = match (place, key) {
        (Value::List(items), Value::Int(index)) => {
            let position = position_in_list(*index, items.len())?;
            &mut items[position]
        }
        (Value::Object(fields), Value::String(name)) => {
            if !fields.contains_key(name) && !inner_keys.is_empty() {
                return Err(missing_field(fields, name));
            }
            fields.entry(name.clone()).or_insert(Value::Null)
        }
        (place, key) => return Err(wrong_index(place, key)),
    };
    set_inside(inner_place, inner_keys, new_value)
}

fn position_in_list(index: i64, length: usize) -> ResultWithoutPlace<usize> {
    let position = if index < 0 { index + length as i64 } else { index };
    if (0..length as i64).contains(&position) {
        return Ok(position as usize);
    }
    let message = match length {
        0 => format!("there is no item {index}: the list is empty"),
        _ => format!("there is no item {index}: the list has {length}, and the first one is 0"),
    };
    Err(ErrorKind::Message(message))
}

/// The `stem` or the `extension` of a file name.
fn part_of_file_name(path: &str, part: &str) -> Value {
    let path = Path::new(path);
    let text = if part == "stem" {
        path.file_stem()
    } else {
        path.extension()
    };
    Value::String(text.unwrap_or_default().to_string_lossy().into_owned())
}

fn whole_number(count: usize) -> Value {
    Value::Int(count as i64)
}

fn missing_field(fields: &IndexMap<String, Value>, name: &str) -> ErrorKind {
    let names: Vec<&str> = fields.keys().map(String::as_str).collect();
    let message = match names.as_slice() {
        [] => format!("there is no field `{name}`: the object is empty"),
        _ => format!("there is no field `{name}`. The fields are: {}", names.join(", ")),
    };
    ErrorKind::Message(message)
}

fn wrong_index(value: &Value, index: &Value) -> ErrorKind {
    let message = match value {
        Value::List(_) => format!("an item of a list has a number, not {}: `list[0]`", index.type_name()),
        Value::Object(_) => format!(
            "a field of an object has a name, not {}: `object[\"name\"]`",
            index.type_name()
        ),
        other => format!("{} has no items", other.type_name()),
    };
    ErrorKind::Message(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Value {
        Value::String(text.to_string())
    }

    fn user() -> Value {
        Value::Object(IndexMap::from([("name".to_string(), text("Ada"))]))
    }

    #[test]
    fn reads_fields_and_items() {
        let users = Value::List(vec![user(), Value::Null]);
        assert_eq!(get_item(&users, &Value::Int(0)), Ok(user()));
        assert_eq!(get_item(&users, &Value::Int(-1)), Ok(Value::Null));
        assert_eq!(get_field(&users, "length"), Ok(Value::Int(2)));
        let everything = Value::Range {
            start: i64::MIN,
            end: i64::MAX,
        };
        assert_eq!(get_field(&everything, "length"), Ok(Value::Int(i64::MAX)));
        assert_eq!(get_field(&user(), "name"), Ok(text("Ada")));
        assert_eq!(get_item(&user(), &text("name")), Ok(text("Ada")));
        assert_eq!(get_field(&text("photos/cat.png"), "stem"), Ok(text("cat")));
        assert_eq!(get_field(&text("photos/cat.png"), "extension"), Ok(text("png")));
    }

    #[test]
    fn every_field_name_works() {
        let file = Value::Object(IndexMap::from([("path".to_string(), text("photos/cat.png"))]));
        assert_eq!(field_names(&file), ["path", "stem", "extension"]);
        for value in [
            file,
            text("cat.png"),
            Value::List(vec![]),
            Value::Range { start: 1, end: 3 },
        ] {
            for name in field_names(&value) {
                assert!(get_field(&value, name).is_ok(), "for {name} of {value}");
            }
        }
    }

    #[test]
    fn explains_what_is_missing() {
        let message = |result: ResultWithoutPlace<Value>| result.unwrap_err().to_string();
        assert_eq!(
            message(get_field(&user(), "nam")),
            "there is no field `nam`. The fields are: name"
        );
        assert_eq!(
            message(get_item(&Value::List(vec![Value::Null]), &Value::Int(1))),
            "there is no item 1: the list has 1, and the first one is 0"
        );
        assert_eq!(
            message(get_field(&Value::Int(1), "size")),
            "a number has no field `size`"
        );
    }

    #[test]
    fn changes_the_inside_of_a_value() {
        let mut users = Value::List(vec![user()]);
        set_inside(&mut users, &[Value::Int(0), text("age")], Value::Int(36)).unwrap();
        assert_eq!(users.to_string(), r#"[{name: "Ada", age: 36}]"#);
        assert!(set_inside(&mut users, &[Value::Int(0), text("pet"), text("name")], Value::Null).is_err());
        assert!(set_inside(&mut users, &[Value::Int(5)], Value::Null).is_err());
    }
}
