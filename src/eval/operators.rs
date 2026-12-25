//! What the operators do: `1mb + 512kb`, `"a" + "b"`, `not ready`.
//!
//! Types are never converted silently: `"5" + 1` is an error, not `"51"` or `6`.

use std::cmp::Ordering;

use crate::ast::{BinaryOperator, UnaryOperator};
use crate::error::{ErrorKind, ResultWithoutPlace};
use crate::value::Value;

pub fn apply_unary(operator: UnaryOperator, value: &Value) -> ResultWithoutPlace<Value> {
    match (operator, value) {
        (UnaryOperator::Not, Value::Bool(value)) => Ok(Value::Bool(!value)),
        (UnaryOperator::Negate, Value::Int(value)) => value.checked_neg().map(Value::Int).ok_or_else(too_large),
        (UnaryOperator::Negate, Value::Float(value)) => Ok(Value::Float(-value)),
        (UnaryOperator::Not, other) => Err(ErrorKind::Message(format!(
            "`not` needs true or false, not {}",
            other.type_name()
        ))),
        (UnaryOperator::Negate, other) => Err(ErrorKind::Message(format!("{} can't be negative", other.type_name()))),
    }
}

/// `and` and `or` are not here, because they don't always evaluate both sides.
pub fn apply_binary(operator: BinaryOperator, left: &Value, right: &Value) -> ResultWithoutPlace<Value> {
    match operator {
        BinaryOperator::Equal => Ok(Value::Bool(are_equal(left, right))),
        BinaryOperator::NotEqual => Ok(Value::Bool(!are_equal(left, right))),
        BinaryOperator::Less => compare(left, right, Ordering::is_lt),
        BinaryOperator::LessOrEqual => compare(left, right, Ordering::is_le),
        BinaryOperator::Greater => compare(left, right, Ordering::is_gt),
        BinaryOperator::GreaterOrEqual => compare(left, right, Ordering::is_ge),
        BinaryOperator::Range => match (left, right) {
            (Value::Int(start), Value::Int(end)) => Ok(Value::Range {
                start: *start,
                end: *end,
            }),
            _ => Err(ErrorKind::Message(
                "a range needs two whole numbers, like `1..10`".to_string(),
            )),
        },
        BinaryOperator::Add => add(left, right),
        BinaryOperator::Subtract => subtract(left, right),
        BinaryOperator::Multiply => multiply(left, right),
        BinaryOperator::Divide => divide(left, right),
        BinaryOperator::Remainder => remainder(left, right),
        BinaryOperator::And | BinaryOperator::Or => unreachable!("evaluated in eval/expressions.rs"),
    }
}

/// Values of different kinds are not equal, except that `1 == 1.0`.
pub fn are_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Int(_), Value::Float(_)) | (Value::Float(_), Value::Int(_)) => {
            left.compare(right) == Some(Ordering::Equal)
        }
        _ => left == right,
    }
}

fn compare(left: &Value, right: &Value, is_expected: fn(Ordering) -> bool) -> ResultWithoutPlace<Value> {
    match left.compare(right) {
        Some(ordering) => Ok(Value::Bool(is_expected(ordering))),
        None => Err(cannot("compare", "with", left, right)),
    }
}

fn add(left: &Value, right: &Value) -> ResultWithoutPlace<Value> {
    let sum = match (left, right) {
        (Value::Int(left), Value::Int(right)) => left.checked_add(*right).map(Value::Int),
        (Value::Size(left), Value::Size(right)) => left.checked_add(*right).map(Value::Size),
        (Value::Duration(left), Value::Duration(right)) => left.checked_add(*right).map(Value::Duration),
        (Value::String(left), Value::String(right)) => Some(Value::String(format!("{left}{right}"))),
        (Value::List(left), Value::List(right)) => Some(Value::List([left.as_slice(), right].concat())),
        (Value::String(_), _) | (_, Value::String(_)) => {
            let message = format!(
                "can't add {} and {}: put them together in one text, like \"${{a}}${{b}}\"",
                left.type_name(),
                right.type_name()
            );
            return Err(ErrorKind::Message(message));
        }
        _ => match (as_float(left), as_float(right)) {
            (Some(left), Some(right)) => Some(Value::Float(left + right)),
            _ => return Err(cannot("add", "and", left, right)),
        },
    };
    sum.ok_or_else(too_large)
}

fn subtract(left: &Value, right: &Value) -> ResultWithoutPlace<Value> {
    let difference = match (left, right) {
        (Value::Int(left), Value::Int(right)) => left.checked_sub(*right).map(Value::Int),
        (Value::Size(size), Value::Size(other)) => {
            return size.checked_sub(*other).map(Value::Size).ok_or_else(below_zero);
        }
        (Value::Duration(time), Value::Duration(other)) => {
            return time.checked_sub(*other).map(Value::Duration).ok_or_else(below_zero);
        }
        _ => match (as_float(left), as_float(right)) {
            (Some(left), Some(right)) => Some(Value::Float(left - right)),
            _ => return Err(cannot("subtract", "and", left, right)),
        },
    };
    difference.ok_or_else(too_large)
}

fn multiply(left: &Value, right: &Value) -> ResultWithoutPlace<Value> {
    if let (Value::Int(left), Value::Int(right)) = (left, right) {
        return left.checked_mul(*right).map(Value::Int).ok_or_else(too_large);
    }
    // `2 * 1mb` is the same as `1mb * 2`, so only the second form is handled below.
    let (amount, factor) = if as_float(right).is_some() {
        (left, right)
    } else {
        (right, left)
    };
    let Some(factor) = as_float(factor) else {
        return Err(cannot("multiply", "and", left, right));
    };
    match amount {
        Value::Size(size) => whole_amount(*size as f64 * factor).map(Value::Size),
        Value::Duration(time) => whole_amount(*time as f64 * factor).map(Value::Duration),
        other => match as_float(other) {
            Some(number) => Ok(Value::Float(number * factor)),
            None => Err(cannot("multiply", "and", left, right)),
        },
    }
}

fn divide(left: &Value, right: &Value) -> ResultWithoutPlace<Value> {
    match (left, right) {
        // `10mb / 2mb` is the number 5.
        (Value::Size(left), Value::Size(right)) => return divide_whole(*left as i64, *right as i64),
        (Value::Duration(left), Value::Duration(right)) => return divide_whole(*left as i64, *right as i64),
        (Value::Int(left), Value::Int(right)) => return divide_whole(*left, *right),
        _ => {}
    }
    let Some(divisor) = as_float(right) else {
        return Err(cannot("divide", "by", left, right));
    };
    if divisor == 0.0 {
        return Err(division_by_zero());
    }
    match left {
        Value::Size(size) => whole_amount(*size as f64 / divisor).map(Value::Size),
        Value::Duration(time) => whole_amount(*time as f64 / divisor).map(Value::Duration),
        other => match as_float(other) {
            Some(number) => Ok(Value::Float(number / divisor)),
            None => Err(cannot("divide", "by", left, right)),
        },
    }
}

/// `6 / 2` is the whole number 3, and `5 / 2` is 2.5.
fn divide_whole(left: i64, right: i64) -> ResultWithoutPlace<Value> {
    if right == 0 {
        return Err(division_by_zero());
    }
    match left.checked_rem(right) {
        Some(0) => Ok(Value::Int(left / right)),
        _ => Ok(Value::Float(left as f64 / right as f64)),
    }
}

/// What is left after dividing: `7 % 3` is 1.
fn remainder(left: &Value, right: &Value) -> ResultWithoutPlace<Value> {
    match (left, right) {
        (Value::Int(_), Value::Int(0)) => Err(division_by_zero()),
        (Value::Int(left), Value::Int(right)) => left.checked_rem(*right).map(Value::Int).ok_or_else(too_large),
        _ => match (as_float(left), as_float(right)) {
            (Some(left), Some(right)) => Ok(Value::Float(left % right)),
            _ => Err(cannot("divide", "by", left, right)),
        },
    }
}

/// A number with decimals, or `None` if the value isn't a number.
fn as_float(value: &Value) -> Option<f64> {
    match value {
        Value::Int(number) => Some(*number as f64),
        Value::Float(number) => Some(*number),
        _ => None,
    }
}

/// Sizes and durations are stored as whole bytes and milliseconds, never below zero.
fn whole_amount(amount: f64) -> ResultWithoutPlace<u64> {
    if amount < 0.0 {
        return Err(below_zero());
    }
    if !amount.is_finite() || amount >= u64::MAX as f64 {
        return Err(too_large());
    }
    Ok(amount.round() as u64)
}

/// "can't compare text with a number"
fn cannot(action: &str, link: &str, left: &Value, right: &Value) -> ErrorKind {
    ErrorKind::Message(format!(
        "can't {action} {} {link} {}",
        left.type_name(),
        right.type_name()
    ))
}

fn too_large() -> ErrorKind {
    ErrorKind::Message("the result is too large".to_string())
}

fn below_zero() -> ErrorKind {
    ErrorKind::Message("the result would be negative, but sizes and durations can't be".to_string())
}

fn division_by_zero() -> ErrorKind {
    ErrorKind::Message("can't divide by zero".to_string())
}

#[cfg(test)]
mod tests {
    use crate::parser::parse;
    use crate::shell::Shell;

    /// Runs `result = <code>` and returns the result as text, or the error.
    fn calculate(code: &str) -> String {
        let mut shell = Shell::new();
        let program = parse(&format!("result = {code}")).unwrap();
        match crate::eval::run_program(&program, &mut shell) {
            Ok(()) => shell.variables.get("result").unwrap().to_string(),
            Err(error) => error.kind.to_string(),
        }
    }

    #[test]
    fn calculates_with_numbers() {
        assert_eq!(calculate("1 + 2 * 3"), "7");
        assert_eq!(calculate("(1 + 2) * 3"), "9");
        assert_eq!(calculate("10 - 3 - 2"), "5");
        assert_eq!(calculate("6 / 2"), "3");
        assert_eq!(calculate("5 / 2"), "2.5");
        assert_eq!(calculate("7 % 3"), "1");
        assert_eq!(calculate("1.5 + 1"), "2.5");
        assert_eq!(calculate("-2 * -3"), "6");
        assert_eq!(calculate("1 / 0"), "can't divide by zero");
        assert_eq!(calculate("9223372036854775807 + 1"), "the result is too large");
    }

    #[test]
    fn calculates_with_units() {
        assert_eq!(calculate("1mb + 512kb"), "1.5mb");
        assert_eq!(calculate("2 * 1kb"), "2kb");
        assert_eq!(calculate("10mb / 4"), "2.5mb");
        assert_eq!(calculate("10mb / 2mb"), "5");
        assert_eq!(calculate("1m - 30s"), "30s");
        assert_eq!(
            calculate("1kb - 2kb"),
            "the result would be negative, but sizes and durations can't be"
        );
        assert_eq!(calculate("1kb + 1"), "can't add a size and a number");
        assert_eq!(calculate("1kb > 1s"), "can't compare a size with a duration");
    }

    #[test]
    fn compares_values() {
        assert_eq!(calculate("1 == 1.0"), "true");
        assert_eq!(calculate("1kb == 1024b"), "true");
        assert_eq!(calculate("\"1\" == 1"), "false");
        assert_eq!(calculate("[1, 2] == [1, 2]"), "true");
        assert_eq!(calculate("1gb > 1023mb"), "true");
        assert_eq!(calculate("\"a\" < \"b\""), "true");
        assert_eq!(calculate("1 != null"), "true");
    }

    #[test]
    fn combines_conditions() {
        assert_eq!(calculate("true or false and false"), "true");
        assert_eq!(calculate("not 1 == 2"), "true");
        // The right side is not evaluated, so it can't fail.
        assert_eq!(calculate("false and missing"), "false");
        assert_eq!(calculate("true or missing"), "true");
        assert!(calculate("1 and true").starts_with("expected true or false, not a number"));
    }

    #[test]
    fn joins_text_and_lists() {
        assert_eq!(calculate("\"a\" + \"b\""), "ab");
        assert_eq!(calculate("[1] + [2, 3]"), "[1, 2, 3]");
        assert!(calculate("\"a\" + 1").starts_with("can't add text and a number: put them together"));
    }
}
