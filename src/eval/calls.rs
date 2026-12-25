//! Calls functions and built-in commands: `greet("Ada")`, `first(3)`, `server.kill()`.

use std::collections::HashMap;
use std::sync::Arc;

use super::expressions::{evaluate, evaluate_with_details};
use super::statements::{Flow, run_block};
use super::{fields, pipeline};
use crate::ast::{Expression, ExpressionKind, FunctionBody, Parameter, Stage};
use crate::background::BackgroundTask;
use crate::builtins::{self, Builtin, BuiltinCall, input};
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

    let called = match &function.kind {
        ExpressionKind::Field { target, name } => match evaluate_with_details(target, shell)? {
            Value::Process(task) => return call_process(&task, name, arguments, span, shell),
            target => fields::get_field(&target, name).map_err(|kind| kind.at(function.span))?,
        },
        _ => evaluate(function, shell)?,
    };
    let Value::Function(called) = called else {
        let message = format!("this is {}, not a function, so it can't be called", called.type_name());
        return Err(ErrorKind::Value(message).at(function.span));
    };
    let mut values = Vec::new();
    for argument in arguments {
        values.push(evaluate(argument, shell)?);
    }
    call_with_input(&called, input, values, shell).map_err(|kind| kind.at(span))
}

/// Whether the stage calls a function of the user: `report()` or `report today`.
pub fn is_user_function(stage: &Stage, shell: &Shell) -> bool {
    let name = match stage {
        Stage::Command(command) => command.name.text(),
        Stage::Expression(expression) => match &expression.kind {
            ExpressionKind::Call { function, .. } => match &function.kind {
                ExpressionKind::Variable(name) => Some(name.clone()),
                _ => None,
            },
            _ => None,
        },
    };
    name.is_some_and(|name| matches!(shell.variables.get(&name), Some(Value::Function(_))))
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

/// `server.kill()` or `build.wait()`
fn call_process(
    task: &BackgroundTask,
    name: &str,
    arguments: &[Expression],
    span: Span,
    shell: &Shell,
) -> Result<Value> {
    let result = match (name, arguments) {
        ("kill", []) => {
            task.kill();
            Ok(())
        }
        ("wait", []) => task.wait(shell),
        _ => Err(ErrorKind::Value(
            "a background process only has `kill()` and `wait()`".to_string(),
        )),
    };
    result.map_err(|kind| kind.at(span))?;
    Ok(Value::Null)
}

/// Calls a function of the user from a built-in command like `filter`.
///
/// An error inside the function keeps its own place in the code.
pub fn call_function(
    function: &Function,
    arguments: Vec<Value>,
    shell: &mut Shell,
) -> std::result::Result<Value, ErrorKind> {
    call(function, arguments, shell)?.without_details()
}

/// Calls a function of the user as a stage of a pipeline. In `ls | show()`, the
/// function receives the files as its first argument.
pub fn call_with_input(
    function: &Function,
    input: Option<PipelineData>,
    mut arguments: Vec<Value>,
    shell: &mut Shell,
) -> std::result::Result<Value, ErrorKind> {
    if let Some(input) = input {
        arguments.insert(0, input::into_value(input)?);
    }
    call(function, arguments, shell)
}

fn call(function: &Function, arguments: Vec<Value>, shell: &mut Shell) -> std::result::Result<Value, ErrorKind> {
    shell.check_interrupted()?;
    let parameters = &function.definition.parameters;
    let required_count = parameters
        .iter()
        .filter(|parameter| parameter.default.is_none())
        .count();
    if arguments.len() < required_count || arguments.len() > parameters.len() {
        return Err(wrong_argument_count(function, required_count, arguments.len()));
    }
    if shell.call_depth == DEEPEST_CALL {
        let message = format!("`{function}` went more than {DEEPEST_CALL} calls deep. Does it call itself forever?");
        return Err(ErrorKind::Value(message));
    }

    let mut locals: HashMap<String, Value> = HashMap::clone(&function.captured);
    // A function inside another one is a local variable of it, so to call itself
    // it needs to know its own name.
    if let Some(name) = &function.definition.name {
        locals.insert(name.clone(), Value::Function(function.clone()));
    }
    let missing_parameters = &parameters[arguments.len()..];
    for (parameter, argument) in parameters.iter().zip(arguments) {
        locals.insert(parameter.name.clone(), argument);
    }

    let caller_locals = shell.variables.enter_function(Arc::new(locals));
    shell.call_depth += 1;
    let result = run_body(function, missing_parameters, shell);
    shell.call_depth -= 1;
    shell.variables.leave_function(caller_locals);

    result.map_err(|mut error| {
        // Functions inside this one have already set their own code.
        error.source.get_or_insert_with(|| function.definition.source.clone());
        error.into()
    })
}

/// Runs a function whose arguments are already in its variables.
fn run_body(function: &Function, missing_parameters: &[Parameter], shell: &mut Shell) -> Result<Value> {
    for parameter in missing_parameters {
        // A default can use the parameters before it: `fn copy(from, to = "${from}.bak")`.
        if let Some(default) = &parameter.default {
            let value = evaluate(default, shell)?;
            shell.variables.set(&parameter.name, value);
        }
    }
    match &function.definition.body {
        FunctionBody::Expression(expression) => evaluate_with_details(expression, shell),
        FunctionBody::Command(command) => pipeline::run_function_command(command, shell),
        FunctionBody::Block(statements) => match run_block(statements, shell)? {
            Flow::Return(value) => Ok(value),
            Flow::Continue => Ok(Value::Null),
        },
    }
}

fn wrong_argument_count(function: &Function, required_count: usize, given_count: usize) -> ErrorKind {
    let parameter_count = function.definition.parameters.len();
    let needed = match parameter_count {
        _ if required_count < parameter_count => format!("{required_count} to {parameter_count} arguments"),
        0 => "no arguments".to_string(),
        1 => "1 argument".to_string(),
        _ => format!("{parameter_count} arguments"),
    };
    ErrorKind::Value(format!("`{function}` needs {needed}, but it got {given_count}"))
}
