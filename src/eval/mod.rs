//! Runs the syntax tree.
//!
//! A failing command is an error, like an exception: it stops the script (or the
//! rest of the line, at the prompt). So `cd build; rm -r *` never deletes the
//! wrong files because the `cd` failed.
//!
//! | File           | Runs                                             |
//! |----------------|--------------------------------------------------|
//! | `mod.rs`       | statements and expressions                       |
//! | `pipeline.rs`  | `ls | grep log`                                  |
//! | `calls.rs`     | `greet("Ada")`, `first(3)`                       |
//! | `operators.rs` | `1mb + 512kb`, `a == b`                          |
//! | `fields.rs`    | `file.size` and `files[0]`, to read or to change |

mod calls;
pub mod fields;
mod operators;
mod pipeline;

use std::borrow::Cow;

use indexmap::IndexMap;

use crate::ast::{AssignmentTarget, BinaryOperator, Expression, ExpressionKind, Program, Statement, Step, TextPart};
use crate::error::{ErrorKind, Result, Span};
use crate::exec;
use crate::expand::text_in_command;
use crate::shell::Shell;
use crate::value::{Function, Value};

pub use calls::call_function;
pub use fields::get_item;

/// Runs every statement in order, up to the first one that fails.
pub fn run_program(program: &Program, shell: &mut Shell) -> Result<()> {
    exec::forget_interruption();
    for statement in &program.statements {
        run_statement(statement, shell)?;
    }
    Ok(())
}

fn run_statement(statement: &Statement, shell: &mut Shell) -> Result<()> {
    match statement {
        Statement::Pipeline(pipeline) => pipeline::run_pipeline(pipeline, shell),
        Statement::Assignment { target, value } => {
            let value = evaluate(value, shell)?;
            assign(target, value, shell)
        }
    }
}

/// `x = value`, `env.MODE = value` or `users[0].name = value`
fn assign(target: &AssignmentTarget, value: Value, shell: &mut Shell) -> Result<()> {
    let AssignmentTarget { variable, steps, span } = target;

    if variable == "env" {
        let name = match steps.as_slice() {
            [Step::Field(name)] => name.clone(),
            [Step::Index(index)] => evaluate(index, shell)?.to_string(),
            _ => return Err(ErrorKind::WrongEnvironmentTarget.at(*span)),
        };
        return set_environment_variable(&name, &value, shell).map_err(|kind| kind.at(*span));
    }
    if steps.is_empty() {
        shell.variables.set(variable, value);
        return Ok(());
    }

    // The indexes can be any code, so they are evaluated before we hold on to
    // the variable that will change.
    let mut keys = Vec::new();
    for step in steps {
        keys.push(match step {
            Step::Field(name) => Value::String(name.clone()),
            Step::Index(index) => evaluate(index, shell)?,
        });
    }
    let place = shell
        .variables
        .get_mut(variable)
        .ok_or_else(|| ErrorKind::UnknownVariable(variable.clone()).at(*span))?;
    fields::set_inside(place, &keys, value).map_err(|kind| kind.at(*span))
}

/// Environment variables are always text: `env.PORT = 3000` stores `"3000"`.
fn set_environment_variable(name: &str, value: &Value, shell: &mut Shell) -> std::result::Result<(), ErrorKind> {
    // The operating system can't store such names.
    if name.is_empty() || name.contains(['=', '\0']) {
        return Err(ErrorKind::Value(format!(
            "`{name}` can't be the name of an environment variable"
        )));
    }
    let text = match value {
        Value::Null | Value::List(_) | Value::Function(_) => {
            let message = format!("an environment variable must be text, not {}", value.type_name());
            return Err(ErrorKind::Value(message));
        }
        other => text_in_command(other),
    };
    shell.environment.set(name, text);
    Ok(())
}

/// The value of an expression.
pub fn evaluate(expression: &Expression, shell: &mut Shell) -> Result<Value> {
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
    }
}

/// Like [`evaluate`], but a variable is borrowed instead of copied. Otherwise
/// `files[0]` would copy the whole list to take one item.
///
/// `Cow` is either a borrowed value or an owned one. It is used like any value.
fn evaluate_without_copying<'shell>(expression: &Expression, shell: &'shell mut Shell) -> Result<Cow<'shell, Value>> {
    match &expression.kind {
        ExpressionKind::Variable(name) => match shell.variables.get(name) {
            Some(value) => Ok(Cow::Borrowed(value)),
            None => Err(ErrorKind::UnknownVariable(name.clone()).at(expression.span)),
        },
        _ => Ok(Cow::Owned(evaluate(expression, shell)?)),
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
fn evaluate_condition(expression: &Expression, shell: &mut Shell) -> Result<bool> {
    match evaluate(expression, shell)? {
        Value::Bool(value) => Ok(value),
        other => {
            let message = format!(
                "expected true or false, not {}: compare it, as in `x != 0` or `name != \"\"`",
                other.type_name()
            );
            Err(ErrorKind::Value(message).at(expression.span))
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
