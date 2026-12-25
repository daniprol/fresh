//! Evaluates expressions: code that gives a value, like `files[0].size > 1mb`.

use std::borrow::Cow;

use indexmap::IndexMap;

use super::{calls, fields, operators, pipeline, statements};
use crate::ast::{BinaryOperator, Expression, ExpressionKind, TextPart};
use crate::background;
use crate::error::{ErrorKind, Result, Span};
use crate::expand::text_in_command;
use crate::shell::Shell;
use crate::value::{Function, Value};

/// The value of an expression.
///
/// The output of a command, `$(...)`, becomes plain text here. If the command
/// failed, using its output is an error.
pub fn evaluate(expression: &Expression, shell: &mut Shell) -> Result<Value> {
    let value = evaluate_with_details(expression, shell)?;
    value.without_details().map_err(|kind| kind.at(expression.span))
}

/// Like [`evaluate`], but `$(...)` keeps its `.code` and `.stderr`, also when the
/// command failed. For the places that only pass the value on, like `x = $(...)`.
pub fn evaluate_with_details(expression: &Expression, shell: &mut Shell) -> Result<Value> {
    let span = expression.span;
    match &expression.kind {
        ExpressionKind::Literal(value) => Ok(value.clone()),
        ExpressionKind::Text(parts) => evaluate_text(parts, shell),
        ExpressionKind::Variable(name) if name == "env" => Ok(environment_as_object(shell)),
        ExpressionKind::Variable(name) => match shell.variables.get(name) {
            Some(value) => Ok(value.clone()),
            None => Err(ErrorKind::UnknownVariable(name.clone()).at(span)),
        },
        ExpressionKind::List(items) => {
            let mut values = Vec::new();
            for item in items {
                values.push(evaluate(item, shell)?);
            }
            Ok(Value::List(values))
        }
        ExpressionKind::Object(entries) => {
            let mut fields = IndexMap::new();
            for (name, value) in entries {
                fields.insert(name.clone(), evaluate(value, shell)?);
            }
            Ok(Value::Object(fields))
        }
        ExpressionKind::Unary { operator, operand } => {
            let value = evaluate(operand, shell)?;
            operators::apply_unary(*operator, &value).map_err(|kind| kind.at(span))
        }
        ExpressionKind::Binary { operator, left, right } => evaluate_binary(*operator, left, right, shell),
        ExpressionKind::Field { target, name } => {
            if is_env(target) {
                return Ok(environment_variable(name, shell));
            }
            let value = evaluate_without_copying(target, shell)?;
            fields::get_field(&value, name).map_err(|kind| kind.at(span))
        }
        ExpressionKind::Index { target, index } => {
            let index = evaluate(index, shell)?;
            if is_env(target) {
                return Ok(environment_variable(&index.to_string(), shell));
            }
            let value = evaluate_without_copying(target, shell)?;
            fields::get_item(&value, &index).map_err(|kind| kind.at(span))
        }
        ExpressionKind::Call { function, arguments } => calls::evaluate_call(function, arguments, None, span, shell),
        ExpressionKind::Function(definition) => Ok(Value::Function(Function {
            definition: definition.clone(),
            captured: shell.variables.to_capture(),
        })),
        ExpressionKind::CommandOutput(pipeline) => pipeline::capture_output(pipeline, span, shell),
        ExpressionKind::Spawn(block) => {
            let block = block.clone();
            let task = background::start(shell, move |shell| statements::run_block(&block, shell).map(|_| ()));
            Ok(Value::Process(task))
        }
    }
}

/// Like [`evaluate_with_details`], but a variable is borrowed instead of copied. Otherwise
/// `files[0]` would copy the whole list to take one item.
///
/// `Cow` is either a borrowed value or an owned one. It is used like any value.
fn evaluate_without_copying<'shell>(expression: &Expression, shell: &'shell mut Shell) -> Result<Cow<'shell, Value>> {
    match &expression.kind {
        ExpressionKind::Variable(name) => match shell.variables.get(name) {
            Some(value) => Ok(Cow::Borrowed(value)),
            None => Err(ErrorKind::UnknownVariable(name.clone()).at(expression.span)),
        },
        _ => Ok(Cow::Owned(evaluate_with_details(expression, shell)?)),
    }
}

/// `"Hello ${name}"`
fn evaluate_text(parts: &[TextPart], shell: &mut Shell) -> Result<Value> {
    let mut text = String::new();
    for part in parts {
        match part {
            TextPart::Literal(literal) => text.push_str(literal),
            TextPart::Expression(expression) => text.push_str(&text_in_command(&evaluate(expression, shell)?)),
        }
    }
    Ok(Value::String(text))
}

fn evaluate_binary(
    operator: BinaryOperator,
    left: &Expression,
    right: &Expression,
    shell: &mut Shell,
) -> Result<Value> {
    // `and` and `or` skip the right side when the left one already decides:
    // `size > 0 and total / size > 2` never divides by zero.
    let deciding_value = match operator {
        BinaryOperator::And => Some(false),
        BinaryOperator::Or => Some(true),
        _ => None,
    };
    if let Some(deciding_value) = deciding_value {
        if evaluate_condition(left, shell)? == deciding_value {
            return Ok(Value::Bool(deciding_value));
        }
        return Ok(Value::Bool(evaluate_condition(right, shell)?));
    }

    let span = Span {
        start: left.span.start,
        end: right.span.end,
    };
    let left = evaluate(left, shell)?;
    let right = evaluate(right, shell)?;
    operators::apply_binary(operator, &left, &right).map_err(|kind| kind.at(span))
}

/// An expression that must be `true` or `false`. Other values are not converted,
/// because it is easy to forget whether an empty list or a `0` counts as true.
pub fn evaluate_condition(expression: &Expression, shell: &mut Shell) -> Result<bool> {
    match evaluate(expression, shell)? {
        Value::Bool(value) => Ok(value),
        other => {
            let message = format!(
                "expected true or false, not {}: compare it, as in `x != 0` or `name != \"\"`",
                other.type_name()
            );
            Err(ErrorKind::Message(message).at(expression.span))
        }
    }
}

// --- Environment variables ---

fn is_env(expression: &Expression) -> bool {
    matches!(&expression.kind, ExpressionKind::Variable(name) if name == "env")
}

/// `env.HOME`, or `null` if it isn't set, so that code can check it.
fn environment_variable(name: &str, shell: &Shell) -> Value {
    match shell.environment.get(name) {
        Some(value) => Value::String(value.to_string_lossy().into_owned()),
        None => Value::Null,
    }
}

/// `env` alone: every environment variable.
fn environment_as_object(shell: &Shell) -> Value {
    let mut fields = IndexMap::new();
    for (name, value) in &shell.environment.variables {
        let name = name.to_string_lossy().into_owned();
        fields.insert(name, Value::String(value.to_string_lossy().into_owned()));
    }
    Value::Object(fields)
}
