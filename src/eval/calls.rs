//! Calls functions and built-in commands: `greet("Ada")`, `first(3)`.

use std::collections::HashMap;
use std::sync::Arc;

use super::evaluate;
use crate::ast::{Expression, ExpressionKind};
use crate::builtins::{self, Builtin, BuiltinCall};
use crate::error::{ErrorKind, Result, Span};
use crate::shell::Shell;
use crate::value::{Function, PipelineData, Value};

/// How many calls can be inside each other. Without a limit, a function that
/// calls itself forever would crash the shell.
const DEEPEST_CALL: usize = 1000;

/// `name(arguments)`. `input` is what the previous stage of a pipeline gives.
///
/// The functions of the user win over the built-in commands.
pub fn evaluate_call(
    function: &Expression,
    arguments: &[Expression],
    input: Option<PipelineData>,
    span: Span,
    shell: &mut Shell,
) -> Result<Value> {
    if let ExpressionKind::Variable(name) = &function.kind
        && shell.variables.get(name).is_none()
    {
        let builtin =
            builtins::find(name, &[]).ok_or_else(|| ErrorKind::UnknownFunction(name.clone()).at(function.span))?;
        return call_builtin(builtin, arguments, input, span, shell);
    }

    let called = match evaluate(function, shell)? {
        Value::Function(function) => function,
        other => {
            let message = format!("this is {}, not a function, so it can't be called", other.type_name());
            return Err(ErrorKind::Value(message).at(function.span));
        }
    };
    let mut values = Vec::new();
    // In `ls | show()`, the function receives the files as its first argument.
    if let Some(input) = input {
        values.push(builtins::input::into_value(input).map_err(|kind| kind.at(span))?);
    }
    for argument in arguments {
        values.push(evaluate(argument, shell)?);
    }
    call_function(&called, values, shell).map_err(|kind| kind.at(span))
}

fn call_builtin(
    builtin: &Builtin,
    arguments: &[Expression],
    input: Option<PipelineData>,
    span: Span,
    shell: &mut Shell,
) -> Result<Value> {
    let mut values = Vec::new();
    for argument in arguments {
        values.push(match field_to_sort_by(builtin, argument, shell) {
            Some(field) => Value::String(field),
            None => evaluate(argument, shell)?,
        });
    }
    let arguments = values;
    let call = BuiltinCall {
        arguments,
        input,
        shell,
    };
    (builtin.run)(call).map_err(|kind| kind.at(span))
}

/// In `sort-by(size)`, `size` is the name of a field, not a variable. A variable
/// that holds a function is still used as one: `sort-by(by_age)`.
fn field_to_sort_by(builtin: &Builtin, argument: &Expression, shell: &Shell) -> Option<String> {
    let ExpressionKind::Variable(name) = &argument.kind else {
        return None;
    };
    let is_function = matches!(shell.variables.get(name), Some(Value::Function(_)));
    (builtin.name == "sort-by" && !is_function).then(|| name.clone())
}

/// Calls a function of the user. Built-in commands like `filter` use it too.
///
/// An error inside the function keeps its own place in the code.
pub fn call_function(
    function: &Function,
    arguments: Vec<Value>,
    shell: &mut Shell,
) -> std::result::Result<Value, ErrorKind> {
    let parameters = &function.definition.parameters;
    if arguments.len() != parameters.len() {
        let message = format!(
            "`{function}` needs {}, but it got {}",
            count_of_arguments(parameters.len()),
            arguments.len()
        );
        return Err(ErrorKind::Value(message));
    }
    if shell.call_depth == DEEPEST_CALL {
        let message = format!("`{function}` went more than {DEEPEST_CALL} calls deep. Does it call itself forever?");
        return Err(ErrorKind::Value(message));
    }

    let mut locals: HashMap<String, Value> = HashMap::clone(&function.captured);
    for (parameter, argument) in parameters.iter().zip(arguments) {
        locals.insert(parameter.name.clone(), argument);
    }

    let caller_locals = shell.variables.enter_function(Arc::new(locals));
    shell.call_depth += 1;
    let result = evaluate(&function.definition.body, shell);
    shell.call_depth -= 1;
    shell.variables.leave_function(caller_locals);
    Ok(result?)
}

fn count_of_arguments(count: usize) -> String {
    match count {
        0 => "no arguments".to_string(),
        1 => "1 argument".to_string(),
        _ => format!("{count} arguments"),
    }
}
