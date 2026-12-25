//! Commands that work on any list: `sort`, `reverse`, `first` and `last`.

use std::cmp::Ordering;

use super::input::{read_list, read_list_start};
use super::{Builtin, BuiltinCall, BuiltinResult};
use crate::error::{ErrorKind, ResultWithoutPlace};
use crate::value::Value;

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "sort",
        run: sort,
        has_unix_twin: true,
    },
    Builtin {
        name: "reverse",
        run: reverse,
        has_unix_twin: false,
    },
    Builtin {
        name: "first",
        run: first,
        has_unix_twin: false,
    },
    Builtin {
        name: "last",
        run: last,
        has_unix_twin: false,
    },
];

/// `sort`: from small to large, or from A to Z.
fn sort(call: BuiltinCall) -> BuiltinResult {
    if !call.arguments.is_empty() {
        let message = "sort: expected no arguments. To sort by a field, use `sort-by(name)`";
        return Err(ErrorKind::Message(message.to_string()));
    }
    let mut items = read_list("sort", call.input)?;
    if items.iter().any(|item| matches!(item, Value::Object(_))) {
        let message = "sort: objects have no order of their own. Choose a field, like `sort-by(name)`";
        return Err(ErrorKind::Message(message.to_string()));
    }
    check_can_sort("sort", items.iter())?;
    items.sort_by(sort_order);
    Ok(Value::List(items))
}

/// Fails unless all the values can be compared with each other. Always call it
/// before sorting with [`sort_order`], which can't report an error.
pub fn check_can_sort<'values>(command: &str, values: impl Iterator<Item = &'values Value>) -> ResultWithoutPlace<()> {
    let mut values = values.filter(|value| **value != Value::Null);
    let Some(first) = values.next() else { return Ok(()) };
    for value in std::iter::once(first).chain(values) {
        if first.compare(value).is_none() {
            let (left, right) = (first.type_name(), value.type_name());
            let message = if left == right {
                format!("{command}: {left} has no order")
            } else {
                format!("{command}: can't compare {left} with {right}")
            };
            return Err(ErrorKind::Message(message));
        }
    }
    Ok(())
}

/// The order of two values in a sorted list. Missing values (`null`) go last.
pub fn sort_order(left: &Value, right: &Value) -> Ordering {
    match (left, right) {
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, _) => Ordering::Greater,
        (_, Value::Null) => Ordering::Less,
        _ => left.compare(right).unwrap_or(Ordering::Equal),
    }
}

/// `reverse`: the same list from end to start. After `sort`, from large to small.
fn reverse(call: BuiltinCall) -> BuiltinResult {
    let mut items = read_list("reverse", call.input)?;
    items.reverse();
    Ok(Value::List(items))
}

/// `first [count]`: the start of a list. One item if the count is left out.
fn first(call: BuiltinCall) -> BuiltinResult {
    let count = item_count("first", &call.arguments)?;
    read_list_start("first", call.input, count).map(Value::List)
}

/// `last [count]`: the end of a list. One item if the count is left out.
fn last(call: BuiltinCall) -> BuiltinResult {
    let count = item_count("last", &call.arguments)?;
    let mut items = read_list("last", call.input)?;
    // `saturating_sub` stops at 0, when the list has fewer items than asked for.
    let start = items.len().saturating_sub(count);
    Ok(Value::List(items.split_off(start)))
}

/// The number in `first 5` (a text) or `first(5)` (an integer).
fn item_count(command: &str, arguments: &[Value]) -> ResultWithoutPlace<usize> {
    match arguments {
        [] => Ok(1),
        [count] => count.to_string().parse().map_err(|_| {
            ErrorKind::Message(format!(
                "{command}: expected how many items, like `{command} 5`, not `{count}`"
            ))
        }),
        _ => Err(ErrorKind::Message(format!("{command}: expected a single number"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_missing_values_last() {
        let mut values = vec![Value::Null, Value::Int(3), Value::Float(1.5), Value::Int(2)];
        assert_eq!(check_can_sort("sort", values.iter()), Ok(()));
        values.sort_by(sort_order);
        assert_eq!(values, [Value::Float(1.5), Value::Int(2), Value::Int(3), Value::Null]);
    }

    #[test]
    fn refuses_to_sort_different_kinds() {
        let error = |values: &[Value]| check_can_sort("sort", values.iter()).unwrap_err().to_string();
        let size_and_number = [Value::Size(1), Value::Int(1)];
        assert_eq!(error(&size_and_number), "sort: can't compare a size with a number");
        assert_eq!(error(&[Value::List(vec![])]), "sort: a list has no order");
    }
}
