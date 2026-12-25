//! Reads what the previous stage of a pipeline gives to a built-in.
//!
//! It can be a value from another built-in, or the running output of a program.
//! These functions hide the difference, so `sort` works the same after `ls` and
//! after `git branch`.

use std::io::{BufRead, BufReader, Read};

use crate::error::{ErrorKind, ResultWithoutPlace, system_reason};
use crate::value::{PipelineData, Value};

/// The input as a list. Text, and the output of a program, become a list of lines.
///
/// `command` is the name of the built-in, for error messages.
pub fn read_list(command: &str, input: Option<PipelineData>) -> ResultWithoutPlace<Vec<Value>> {
    read_list_start(command, input, usize::MAX)
}

/// Like [`read_list`], but stops after `count` items. The rest of a program's
/// output is never read, so `yes | first 3` ends.
pub fn read_list_start(command: &str, input: Option<PipelineData>, count: usize) -> ResultWithoutPlace<Vec<Value>> {
    match input {
        None => Err(missing_input(command)),
        Some(PipelineData::ByteStream(stream)) => {
            let mut items = Vec::new();
            for line in BufReader::new(stream).split(b'\n').take(count) {
                let line = line.map_err(|error| cannot_read(command, &error))?;
                items.push(Value::String(without_line_end(&line)));
            }
            Ok(items)
        }
        Some(PipelineData::Value(value)) => {
            let mut items = match value {
                Value::List(items) => items,
                Value::Range { start, end } => (start..=end).take(count).map(Value::Int).collect(),
                Value::Null => Vec::new(),
                Value::String(text) => text.lines().map(|line| Value::String(line.to_string())).collect(),
                other => {
                    let message = format!("{command}: expected a list, not {}", other.type_name());
                    return Err(ErrorKind::Message(message));
                }
            };
            items.truncate(count);
            Ok(items)
        }
    }
}

/// The input as it is. The output of a program becomes a list of lines.
pub fn read_value(command: &str, input: Option<PipelineData>) -> ResultWithoutPlace<Value> {
    match input {
        Some(PipelineData::Value(value)) => Ok(value),
        other => read_list(command, other).map(Value::List),
    }
}

/// The input as text. The items of a list become lines, as when a program reads them.
pub fn read_text(command: &str, input: Option<PipelineData>) -> ResultWithoutPlace<String> {
    match input {
        None => Err(missing_input(command)),
        Some(PipelineData::Value(value)) => Ok(value.to_lines()),
        Some(PipelineData::ByteStream(mut stream)) => {
            let mut bytes = Vec::new();
            stream
                .read_to_end(&mut bytes)
                .map_err(|error| cannot_read(command, &error))?;
            Ok(lossy_text(&bytes))
        }
    }
}

/// The input as one value. The output of a program becomes text.
pub fn into_value(input: PipelineData) -> ResultWithoutPlace<Value> {
    match input {
        PipelineData::Value(value) => Ok(value),
        PipelineData::ByteStream(_) => {
            let text = read_text("|", Some(input))?;
            Ok(Value::String(text.trim_end_matches(['\r', '\n']).to_string()))
        }
    }
}

/// Bytes as text. Logs sometimes contain a few broken characters, which are
/// replaced by `�` because they shouldn't make the whole command fail.
fn lossy_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A line as text, without the `\r` that Windows programs write before the end of a line.
fn without_line_end(line: &[u8]) -> String {
    lossy_text(line.strip_suffix(b"\r").unwrap_or(line))
}

fn missing_input(command: &str) -> ErrorKind {
    ErrorKind::Message(format!(
        "{command}: there is nothing to read. Use it after another command and a `|`"
    ))
}

fn cannot_read(command: &str, error: &std::io::Error) -> ErrorKind {
    ErrorKind::Message(format!(
        "{command}: can't read the previous command: {}",
        system_reason(error)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Value {
        Value::String(text.to_string())
    }

    #[test]
    fn reads_values_as_a_list() {
        let read = |value| read_list("sort", Some(PipelineData::Value(value)));
        let list = vec![Value::Int(1), Value::Int(2)];
        assert_eq!(read(Value::List(list.clone())), Ok(list));
        assert_eq!(read(string("one\ntwo\n")), Ok(vec![string("one"), string("two")]));
        assert_eq!(read(Value::Null), Ok(vec![]));

        let error = read(Value::Int(1)).unwrap_err();
        assert_eq!(error.to_string(), "sort: expected a list, not a number");
        assert!(read_list("sort", None).is_err());
    }

    #[test]
    fn reads_a_list_as_text() {
        let list = Value::List(vec![string("a,b"), string("1,2")]);
        let text = read_text("from csv", Some(PipelineData::Value(list)));
        assert_eq!(text, Ok("a,b\n1,2\n".to_string()));
    }
}
