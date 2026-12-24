//! The commands that call a function for each item of a list: `filter`, `map`,
//! `sort-by` and `parallel`.

use std::cmp::Ordering;

use rayon::prelude::*;

use super::input::read_list;
use super::{Builtin, BuiltinCall, BuiltinResult};
use crate::error::ErrorKind;
use crate::eval::call_function;
use crate::value::{Function, Value};

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "filter",
        run: filter,
        has_unix_twin: false,
    },
    Builtin {
        name: "map",
        run: map,
        has_unix_twin: false,
    },
    Builtin {
        name: "sort-by",
        run: sort_by,
        has_unix_twin: false,
    },
    Builtin {
        name: "parallel",
        run: parallel,
        // GNU parallel has the same name.
        has_unix_twin: true,
    },
];

/// `filter(function)`: keeps the items for which the function gives `true`.
fn filter(call: BuiltinCall) -> BuiltinResult {
    let function = function_argument("filter", &call.arguments, "f => f.size > 1mb")?;
    let mut kept = Vec::new();
    for item in read_list("filter", call.input)? {
        match call_function(&function, vec![item.clone()], call.shell)? {
            Value::Bool(true) => kept.push(item),
            Value::Bool(false) => {}
            other => {
                let message = format!(
                    "filter: the function must give true or false, not {}",
                    other.type_name()
                );
                return Err(ErrorKind::Builtin(message));
            }
        }
    }
    Ok(Value::List(kept))
}

/// `map(function)`: replaces each item by what the function gives for it.
fn map(call: BuiltinCall) -> BuiltinResult {
    let function = function_argument("map", &call.arguments, "f => f.name")?;
    let mut results = Vec::new();
    for item in read_list("map", call.input)? {
        results.push(call_function(&function, vec![item], call.shell)?);
    }
    Ok(Value::List(results))
}

/// `parallel(function)`: like `map`, but on all the cores of the computer.
///
/// Each call works on a copy of the shell, so the calls can't disturb each other.
/// The results keep the order of the items.
fn parallel(call: BuiltinCall) -> BuiltinResult {
    let function = function_argument("parallel", &call.arguments, "f => f.size")?;
    let items = read_list("parallel", call.input)?;
    let shell = &*call.shell;
    // `into_par_iter` (from the `rayon` crate) spreads the items over threads.
    // Collecting into a `Result` gives the list, or an error if any call failed.
    let results: Result<Vec<Value>, ErrorKind> = items
        .into_par_iter()
        .map(|item| call_function(&function, vec![item], &mut shell.clone()))
        .collect();
    results.map(Value::List)
}

/// `sort-by(field)` or `sort-by(function)`: sorts from small to large.
fn sort_by(call: BuiltinCall) -> BuiltinResult {
    let key_function = match call.arguments.as_slice() {
        [Value::Function(function)] => Some(function.clone()),
        [Value::String(_)] => None,
        _ => {
            let message = "sort-by: expected a field or a function, like `sort-by(size)`".to_string();
            return Err(ErrorKind::Builtin(message));
        }
    };

    // The keys are found once, before sorting, which compares each item many times.
    let mut items_with_keys = Vec::new();
    for item in read_list("sort-by", call.input)? {
        let key = match (&key_function, &call.arguments[0]) {
            (Some(function), _) => call_function(function, vec![item.clone()], call.shell)?,
            (None, field) => crate::eval::get_item(&item, field)?,
        };
        items_with_keys.push((key, item));
    }

    // Sorting can't stop halfway, so the first problem is kept for later.
    let mut problem = None;
    items_with_keys.sort_by(|(left, _), (right, _)| {
        left.compare(right).unwrap_or_else(|| {
            let message = format!("sort-by: can't compare {} with {}", left.type_name(), right.type_name());
            problem.get_or_insert(ErrorKind::Builtin(message));
            Ordering::Equal
        })
    });
    match problem {
        Some(problem) => Err(problem),
        None => Ok(Value::List(items_with_keys.into_iter().map(|(_, item)| item).collect())),
    }
}

/// The only argument of these commands, or an error with an example of how to use them.
fn function_argument(command: &str, arguments: &[Value], example: &str) -> Result<Function, ErrorKind> {
    match arguments {
        [Value::Function(function)] => Ok(function.clone()),
        _ => Err(ErrorKind::Builtin(format!(
            "{command}: expected a function, like `{command}({example})`"
        ))),
    }
}
