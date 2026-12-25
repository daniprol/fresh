//! The data that commands give to each other.

use std::cmp::Ordering;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::process::{ChildStdout, Stdio};
use std::sync::Arc;

use indexmap::IndexMap;

use crate::ast::FunctionDefinition;
use crate::background::BackgroundTask;
use crate::builtins::formats::to_json;
use crate::error::{ErrorKind, ResultWithoutPlace};
use crate::shell::SharedVariables;

/// Any piece of data in fresh.
///
/// An `enum` is exactly one of its variants, each with its own data. In
/// TypeScript terms: `null | boolean | number | string | Value[] | ...`.
///
/// There is no variant for tables: a table is a list of objects that have the
/// same keys, like the rows of a JSON response.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// No value, like the result of `cd`.
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// A size in bytes. `50mb` is 50 * 1024 * 1024.
    Size(u64),
    /// A length of time in milliseconds. `2s` is 2000.
    Duration(u64),
    String(String),
    List(Vec<Value>),
    /// Named values, like a Python `dict`. An `IndexMap` keeps them in the order they were added.
    Object(IndexMap<String, Value>),
    /// The whole numbers from `start` to `end`, both included: `1..10`.
    /// It is not a `List`, so that `1..1000000000` doesn't fill the memory.
    Range {
        start: i64,
        end: i64,
    },
    /// `file => file.size > 1mb`
    Function(Function),
    /// What `$(command)` gives: text that also knows how the command went.
    CommandOutput(CommandOutput),
    /// What `spawn { ... }` gives.
    Process(Arc<BackgroundTask>),
}

/// The output of a command, with its details.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    /// The name and the exit code of the program that failed, if one did.
    pub failure: Option<(String, i32)>,
}

impl CommandOutput {
    /// 0 means that everything went well.
    pub fn exit_code(&self) -> i32 {
        self.failure.as_ref().map_or(0, |(_, exit_code)| *exit_code)
    }
}

/// A function that is ready to be called.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// `Arc` lets every copy of the function share one definition.
    pub definition: Arc<FunctionDefinition>,
    /// The variables of the function that created this one (a "closure").
    pub captured: SharedVariables,
}

/// The units of a size, from large to small, and how many bytes each one has.
const SIZE_UNITS: &[(&str, u64)] = &[("gb", 1024 * 1024 * 1024), ("mb", 1024 * 1024), ("kb", 1024), ("b", 1)];

/// The units of a duration, from large to small, and how many milliseconds each one has.
const DURATION_UNITS: &[(&str, u64)] = &[("h", 60 * 60 * 1000), ("m", 60 * 1000), ("s", 1000), ("ms", 1)];

impl Value {
    /// The text that an external program reads: each item of a list on its own
    /// line, and nothing at all for `Null`.
    ///
    /// Objects are written as JSON, because many programs understand it: `ls | jq .name`.
    pub fn to_lines(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Range { start, end } => (*start..=*end).map(|number| format!("{number}\n")).collect(),
            Value::List(items) => items.iter().map(Value::to_line).collect(),
            other => other.to_line(),
        }
    }

    fn to_line(&self) -> String {
        match self {
            Value::Object(_) => format!("{}\n", to_json(self)),
            other => format!("{other}\n"),
        }
    }

    /// What kind of value this is, for error messages like "expected a list, not a number".
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "true or false",
            Value::Int(_) | Value::Float(_) => "a number",
            Value::Size(_) => "a size",
            Value::Duration(_) => "a duration",
            Value::String(_) => "text",
            Value::List(_) => "a list",
            Value::Object(_) => "an object",
            Value::Range { .. } => "a range",
            Value::Function(_) => "a function",
            Value::CommandOutput(_) => "the output of a command",
            Value::Process(_) => "a background process",
        }
    }

    /// Turns the output of a command into plain text. Other values stay the same.
    ///
    /// If the command failed, this is the moment when that becomes an error. So
    /// `$(...)` can be checked with `.code`, and nobody uses a wrong output by
    /// accident: `rm -r $(find-folder)/old` deletes nothing if `find-folder` fails.
    pub fn without_details(self) -> ResultWithoutPlace<Value> {
        let Value::CommandOutput(output) = self else {
            return Ok(self);
        };
        match output.failure {
            Some((name, exit_code)) => Err(ErrorKind::CommandFailed {
                name,
                exit_code,
                stderr: output.stderr,
            }),
            None => Ok(Value::String(output.stdout)),
        }
    }

    /// Which of two values comes first, or `None` if they can't be compared,
    /// like a number and a text.
    pub fn compare(&self, other: &Value) -> Option<Ordering> {
        match (self, other) {
            (Value::Bool(left), Value::Bool(right)) => Some(left.cmp(right)),
            (Value::Int(left), Value::Int(right)) => Some(left.cmp(right)),
            (Value::Float(left), Value::Float(right)) => left.partial_cmp(right),
            (Value::Int(left), Value::Float(right)) => (*left as f64).partial_cmp(right),
            (Value::Float(left), Value::Int(right)) => left.partial_cmp(&(*right as f64)),
            (Value::Size(left), Value::Size(right)) => Some(left.cmp(right)),
            (Value::Duration(left), Value::Duration(right)) => Some(left.cmp(right)),
            (Value::String(left), Value::String(right)) => Some(left.cmp(right)),
            _ => None,
        }
    }
}

/// Reads a number the way people write it in fresh, with or without a unit:
/// `5`, `1.5`, `50mb`, `2s`. `None` if the text is anything else.
pub fn parse_number(text: &str) -> Option<Value> {
    let is_digit_or_point = |character: char| character.is_ascii_digit() || character == '.';
    let unit_start = text
        .find(|character| !is_digit_or_point(character))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(unit_start);
    // `.5` and `5.` are not numbers in fresh, so `1..10` can't be misread.
    if number.starts_with('.') || number.ends_with('.') {
        return None;
    }

    if unit.is_empty() {
        if number.contains('.') {
            return number.parse().ok().map(Value::Float);
        }
        return number.parse().ok().map(Value::Int);
    }
    if let Some(bytes) = amount_in_unit(number, unit, SIZE_UNITS) {
        return Some(Value::Size(bytes));
    }
    amount_in_unit(number, unit, DURATION_UNITS).map(Value::Duration)
}

/// `1.5` and `kb` give 1536. `None` if the unit is not in the list.
fn amount_in_unit(number: &str, unit: &str, units: &[(&str, u64)]) -> Option<u64> {
    let (_, unit_size) = units.iter().find(|(name, _)| *name == unit)?;
    let amount: f64 = number.parse().ok()?;
    Some((amount * *unit_size as f64).round() as u64)
}

/// The value as text, used by `value.to_string()` (like `__str__` in Python).
/// Lists and objects look like they do in code: `{name: "a.log", size: 1.5kb}`.
impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => write!(formatter, "null"),
            Value::Bool(value) => write!(formatter, "{value}"),
            Value::Int(value) => write!(formatter, "{value}"),
            Value::Float(value) => write!(formatter, "{value}"),
            Value::Size(bytes) => write!(formatter, "{}", with_unit(*bytes, SIZE_UNITS)),
            Value::Duration(milliseconds) => write!(formatter, "{}", with_unit(*milliseconds, DURATION_UNITS)),
            Value::String(text) => write!(formatter, "{text}"),
            Value::List(items) => {
                let items: Vec<String> = items.iter().map(text_inside_another_value).collect();
                write!(formatter, "[{}]", items.join(", "))
            }
            Value::Object(fields) => {
                let fields: Vec<String> = fields
                    .iter()
                    .map(|(name, value)| format!("{name}: {}", text_inside_another_value(value)))
                    .collect();
                write!(formatter, "{{{}}}", fields.join(", "))
            }
            Value::Range { start, end } => write!(formatter, "{start}..{end}"),
            Value::Function(function) => write!(formatter, "{function}"),
            Value::CommandOutput(output) => write!(formatter, "{}", output.stdout),
            Value::Process(_) => write!(formatter, "(background process)"),
        }
    }
}

/// How it is called: `deploy(target, branch)`, or `f => ...` for an arrow function.
impl fmt::Display for Function {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self
            .definition
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        if let Some(name) = &self.definition.name {
            return write!(formatter, "{name}({})", names.join(", "));
        }
        match names.as_slice() {
            [name] => write!(formatter, "{name} => ..."),
            names => write!(formatter, "({}) => ...", names.join(", ")),
        }
    }
}

/// Text needs quotes inside a list or an object, to see where it starts and ends.
fn text_inside_another_value(value: &Value) -> String {
    match value {
        // `{:?}` writes text with its quotes and escapes.
        Value::String(text) => format!("{text:?}"),
        other => other.to_string(),
    }
}

/// Writes an amount in the largest unit that fits, with one decimal at most: `1.5kb`.
fn with_unit(amount: u64, units: &[(&str, u64)]) -> String {
    for (name, unit_size) in units {
        if amount >= *unit_size {
            let rounded = format!("{:.1}", amount as f64 / *unit_size as f64);
            return format!("{}{name}", rounded.trim_end_matches(".0"));
        }
    }
    let (smallest_unit, _) = units[units.len() - 1];
    format!("0{smallest_unit}")
}

/// What flows through a `|`.
pub enum PipelineData {
    /// A value from a built-in command, passed in memory.
    Value(Value),
    /// The running output of an external command, or a file. It is read bit by
    /// bit, so a 10 GB log never has to fit in memory.
    ByteStream(ByteStream),
}

pub enum ByteStream {
    Program(ChildStdout),
    /// `< file`
    File(File),
}

/// For the built-in commands, which read it.
impl Read for ByteStream {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            ByteStream::Program(output) => output.read(buffer),
            ByteStream::File(file) => file.read(buffer),
        }
    }
}

/// For the external programs, which receive it from the operating system.
impl From<ByteStream> for Stdio {
    fn from(stream: ByteStream) -> Stdio {
        match stream {
            ByteStream::Program(output) => output.into(),
            ByteStream::File(file) => file.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Value {
        Value::String(text.to_string())
    }

    #[test]
    fn writes_sizes_and_durations_with_their_unit() {
        assert_eq!(Value::Size(0).to_string(), "0b");
        assert_eq!(Value::Size(1536).to_string(), "1.5kb");
        assert_eq!(Value::Size(50 * 1024 * 1024).to_string(), "50mb");
        assert_eq!(Value::Duration(250).to_string(), "250ms");
        assert_eq!(Value::Duration(90_000).to_string(), "1.5m");
    }

    #[test]
    fn reads_numbers_with_and_without_a_unit() {
        assert_eq!(parse_number("5"), Some(Value::Int(5)));
        assert_eq!(parse_number("1.5"), Some(Value::Float(1.5)));
        assert_eq!(parse_number("1.5kb"), Some(Value::Size(1536)));
        assert_eq!(parse_number("2s"), Some(Value::Duration(2000)));
        assert_eq!(parse_number("5m"), Some(Value::Duration(5 * 60 * 1000)));
        for not_a_number in ["", "mb", "5x", "5.", ".5", "1..10", "1.2.3", "5 mb", "-5"] {
            assert_eq!(parse_number(not_a_number), None, "for {not_a_number:?}");
        }
    }

    #[test]
    fn compares_values_of_the_same_kind() {
        assert_eq!(Value::Int(2).compare(&Value::Float(1.5)), Some(Ordering::Greater));
        assert_eq!(Value::Size(1).compare(&Value::Size(2)), Some(Ordering::Less));
        assert_eq!(string("a").compare(&string("a")), Some(Ordering::Equal));
        assert_eq!(string("1").compare(&Value::Int(1)), None);
    }

    #[test]
    fn writes_lists_and_objects() {
        let file = Value::Object(IndexMap::from([
            ("name".to_string(), string("a \"b\".log")),
            ("size".to_string(), Value::Size(10)),
        ]));
        assert_eq!(file.to_string(), r#"{name: "a \"b\".log", size: 10b}"#);

        let list = Value::List(vec![string("one"), Value::Int(2), Value::Null]);
        assert_eq!(list.to_string(), r#"["one", 2, null]"#);
        assert_eq!(list.to_lines(), "one\n2\nnull\n");
        assert_eq!(Value::Null.to_lines(), "");
    }

    #[test]
    fn writes_objects_for_programs_as_json() {
        let file = Value::Object(IndexMap::from([("size".to_string(), Value::Size(1536))]));
        assert_eq!(
            Value::List(vec![file.clone(), file]).to_lines(),
            "{\"size\":1536}\n{\"size\":1536}\n"
        );
    }
}
