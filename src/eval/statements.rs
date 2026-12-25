//! Runs statements: `x = 5`, `if`, `for`, `match`, `fn`, `try`...

use indexmap::IndexMap;

use super::expressions::{evaluate, evaluate_condition, evaluate_with_details};
use super::{fields, operators, pipeline};
use crate::ast::{AssignmentTarget, Expression, MatchArm, Pattern, Statement, Step};
use crate::builtins::input;
use crate::error::{Error, ErrorKind, Result, ResultWithoutPlace, Span};
use crate::expand::text_in_command;
use crate::shell::Shell;
use crate::value::{Function, PipelineData, Value};

/// What happens after a statement.
pub enum Flow {
    /// The next statement runs.
    Continue,
    /// The function ends with this value, because of a `return`.
    Return(Value),
}

/// Runs statements in order, up to the first one that fails or returns.
pub fn run_block(statements: &[Statement], shell: &mut Shell) -> Result<Flow> {
    for statement in statements {
        if let Flow::Return(value) = run_statement(statement, shell)? {
            return Ok(Flow::Return(value));
        }
    }
    Ok(Flow::Continue)
}

fn run_statement(statement: &Statement, shell: &mut Shell) -> Result<Flow> {
    match statement {
        Statement::Pipeline(pipeline) => pipeline::run_pipeline(pipeline, shell)?,
        Statement::Assignment { target, value } => {
            let value = evaluate_with_details(value, shell)?;
            assign(target, value, shell)?;
        }
        Statement::If {
            condition,
            then,
            otherwise,
        } => {
            let block = if evaluate_condition(condition, shell)? {
                then
            } else {
                otherwise
            };
            return run_block(block, shell);
        }
        Statement::For { variable, items, body } => return run_for(variable, items, body, shell),
        Statement::Match { value, arms } => return run_match(value, arms, shell),
        Statement::Function { name, definition } => {
            let function = Function {
                definition: definition.clone(),
                captured: shell.variables.to_capture(),
            };
            shell.variables.set(name, Value::Function(function));
        }
        Statement::Return(None) => return Ok(Flow::Return(Value::Null)),
        Statement::Return(Some(value)) => return Ok(Flow::Return(evaluate_with_details(value, shell)?)),
        Statement::Try {
            body,
            error_name,
            handler,
        } => return run_try(body, error_name.as_deref(), handler, shell),
        Statement::With { variables, body, span } => return run_with(variables, body, *span, shell),
    }
    Ok(Flow::Continue)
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
        return set_environment_variable(&name, value, shell).map_err(|kind| kind.at(*span));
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
    let value = value.without_details().map_err(|kind| kind.at(*span))?;
    let place = shell
        .variables
        .get_mut(variable)
        .ok_or_else(|| ErrorKind::UnknownVariable(variable.clone()).at(*span))?;
    fields::set_inside(place, &keys, value).map_err(|kind| kind.at(*span))
}

/// Environment variables are always text: `env.PORT = 3000` stores `"3000"`.
fn set_environment_variable(name: &str, value: Value, shell: &mut Shell) -> ResultWithoutPlace<()> {
    // The operating system can't store such names.
    if name.is_empty() || name.contains(['=', '\0']) {
        return Err(ErrorKind::Message(format!(
            "`{name}` can't be the name of an environment variable"
        )));
    }
    let text = match value.without_details()? {
        value @ (Value::Null | Value::List(_) | Value::Function(_) | Value::Process(_)) => {
            let message = format!("an environment variable must be text, not {}", value.type_name());
            return Err(ErrorKind::Message(message));
        }
        other => text_in_command(&other),
    };
    shell.environment.set(name, text);
    Ok(())
}

fn run_for(variable: &str, items: &Expression, body: &[Statement], shell: &mut Shell) -> Result<Flow> {
    // `dyn` means "any iterator over values". A range gives its numbers one by
    // one, so a long one doesn't fill the memory.
    let span = items.span;
    let items: Box<dyn Iterator<Item = Value>> = match evaluate(items, shell)? {
        Value::Range { start, end } => Box::new((start..=end).map(Value::Int)),
        other => {
            let input = Some(PipelineData::Value(other));
            let items = input::read_list("for", input).map_err(|kind| kind.at(span))?;
            Box::new(items.into_iter())
        }
    };
    for item in items {
        // An empty body never reaches the check that every pipeline makes.
        shell.check_interrupted().map_err(|kind| kind.at(span))?;
        shell.variables.set(variable, item);
        if let Flow::Return(value) = run_block(body, shell)? {
            return Ok(Flow::Return(value));
        }
    }
    Ok(Flow::Continue)
}

/// Runs the first arm that fits. If none does, nothing happens.
fn run_match(value: &Expression, arms: &[MatchArm], shell: &mut Shell) -> Result<Flow> {
    let value = evaluate(value, shell)?;
    for arm in arms {
        for pattern in &arm.patterns {
            if pattern_fits(pattern, &value, shell)? {
                return run_block(&arm.body, shell);
            }
        }
    }
    Ok(Flow::Continue)
}

fn pattern_fits(pattern: &Pattern, value: &Value, shell: &mut Shell) -> Result<bool> {
    match pattern {
        Pattern::Anything => Ok(true),
        Pattern::Name(name) => {
            shell.variables.set(name, value.clone());
            Ok(true)
        }
        Pattern::Value(expected) => Ok(operators::are_equal(value, &evaluate(expected, shell)?)),
    }
}

fn run_try(body: &[Statement], error_name: Option<&str>, handler: &[Statement], shell: &mut Shell) -> Result<Flow> {
    // Tells the pipelines to collect the errors of programs, for `err.stderr`.
    let kept_errors = std::mem::replace(&mut shell.keeps_errors, true);
    let result = run_block(body, shell);
    shell.keeps_errors = kept_errors;

    let error = match result {
        Ok(flow) => return Ok(flow),
        // Ctrl+C stops everything. Otherwise a `try` in a loop could never be stopped.
        // `exit` does too.
        Err(error) if matches!(error.kind, ErrorKind::Interrupted | ErrorKind::Exit(_)) => return Err(error),
        Err(error) => error,
    };
    shell.check_interrupted().map_err(|kind| kind.at(error.span))?;
    if let Some(name) = error_name {
        shell.variables.set(name, error_as_value(&error));
    }
    run_block(handler, shell)
}

/// The `err` of a `catch (err)`.
fn error_as_value(error: &Error) -> Value {
    let message = error.kind.to_string();
    let stderr = match &error.kind {
        ErrorKind::CommandFailed { stderr, .. } => stderr.clone(),
        // Only programs write errors. For anything else, the message is the closest thing.
        _ => message.clone(),
    };
    Value::Object(IndexMap::from([
        ("message".to_string(), Value::String(message)),
        ("code".to_string(), Value::Int(error.exit_code().into())),
        ("stderr".to_string(), Value::String(stderr)),
    ]))
}

/// Sets environment variables for one block, and then puts the old ones back.
///
/// Only those variables: a `cd` inside the block changes `PWD`, for example,
/// which has to stay.
fn run_with(variables: &[(String, Expression)], body: &[Statement], span: Span, shell: &mut Shell) -> Result<Flow> {
    let mut values = Vec::new();
    for (name, value) in variables {
        values.push((name, evaluate(value, shell)?));
    }

    let mut old_values = Vec::new();
    let mut result = Ok(Flow::Continue);
    for (name, value) in values {
        old_values.push((name, shell.environment.get(name).cloned()));
        if let Err(kind) = set_environment_variable(name, value, shell) {
            result = Err(kind.at(span));
        }
    }
    if result.is_ok() {
        result = run_block(body, shell);
    }

    // Backwards, in case the same name is there twice.
    for (name, old_value) in old_values.into_iter().rev() {
        match old_value {
            Some(old_value) => shell.environment.set(name, old_value),
            None => shell.environment.remove(name),
        }
    }
    result
}
