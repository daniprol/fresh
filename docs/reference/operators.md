---
status: planned
description: Every operator in fresh expressions, with precedence, word operators, ranges and arithmetic with sizes and durations.
---

# Operators

!!! planned "Planned for phase 2"

    This page describes the design. The feature is not available yet.

```fresh
needs_cleanup = total_size > 1mb and not is_production
```

Operators work in expressions: right of an `=`, inside `( )` and `${ }`, and after keywords such as `if`. In a
command, characters such as `-`, `*` and `>` mean something else. See
[command mode and expression mode](../guide/variables-and-strings.md#command-mode-and-expression-mode).

## Precedence

Operators higher in the table bind more tightly, so they are applied first. Arithmetic, comparisons, `and` and
`or` go from left to right within a row, so `10 - 3 - 2` is `(10 - 3) - 2`.

| Level | Operators | Meaning | Example |
| --- | --- | --- | --- |
| 1 | `.` `( )` `[ ]` | Field, call, index | `file.name`, `area(3, 4)`, `hosts[i]` |
| 2 | `not` `-` | Logical not, negative | `not done`, `-offset` |
| 3 | `*` `/` `%` | Multiply, divide, remainder | `width * height` |
| 4 | `+` `-` | Add, subtract | `count + 1` |
| 5 | `..` | Range | `1..10` |
| 6 | `<` `<=` `>` `>=` | Order | `file.size > 1mb` |
| 7 | `==` `!=` | Equal, not equal | `mode == "prod"` |
| 8 | `and` | Both are true | `a and b` |
| 9 | `or` | At least one is true | `a or b` |
| 10 | `=>` | Arrow function | `f => f.name` |

Use parentheses to change the order: `(a + b) * 2`.

Some results of this table:

| You write | fresh reads |
| --- | --- |
| `a + b * c` | `a + (b * c)` |
| `-point.x` | `-(point.x)` |
| `1..count - 1` | `1..(count - 1)` |
| `a or b and c` | `a or (b and c)` |
| `f => f.size > 1mb and f.type == "file"` | `f => ((f.size > 1mb) and (f.type == "file"))` |

## `and`, `or`, `not`

fresh uses words for logic, as Python does. `&&`, `||` and `!` are not part of the language.

```fresh
if env.MODE == "prod" and not tests_passed {
    echo "Run the tests first"
}
```

!!! warning "`not` binds more tightly than in Python"

    `not` applies to the value right after it, before any comparison. `not a == b` means `(not a) == b`.
    Write `a != b`, or use parentheses: `not (a == b)`.

## Comparisons

`==` and `!=` test whether two values are equal. `<`, `<=`, `>` and `>=` test their order.

Do not chain comparisons. `1 < x < 10` compares the result of `1 < x` with 10. Join two comparisons instead:

```fresh
in_range = x > 1 and x < 10
```

A single `=` is not an operator. It assigns a variable and can only be used as a statement, so
`if mode = "prod"` is a syntax error and not a hidden assignment.

## Ranges

`start..end` makes a range of whole numbers. It is mostly used in a loop:

```fresh
for i in 1..10 {
    echo $i
}
```

Arithmetic comes before `..`, so `1..count + 1` needs no parentheses. A range has exactly two ends:
`1..5..10` is not valid. `for` is planned for phase 3, see [Control flow](../guide/control-flow.md).

## Arithmetic with units

Sizes and durations are values, not text, so you can add and compare them. The units can differ:

```fresh
limit = 1mb + 512kb
timeout = 1m + 30s
```

fresh stores every size in bytes and every duration in milliseconds. `limit` is 1,572,864 bytes, and `timeout`
is 90,000 milliseconds. For the same reason, `1mb == 1024kb` is true.

Write the unit directly after the number. [Types and units](types-and-units.md) lists all of them.

## Symbols that are not expression operators

| Symbol | Where it is used |
| --- | --- |
| `|` | Between commands in a [pipeline](../guide/commands-and-pipes.md), and between patterns in [`match`](../guide/control-flow.md) |
| `>` `>>` `err>` `all>` `<` | After a command, as a [redirection](../guide/redirections-and-capture.md) |
| `=` | In an assignment, and for default values of [function](../guide/functions.md) parameters |
| `$` | In a command, before a [variable](../guide/variables-and-strings.md) |

The exact rules are in the [grammar](grammar.md).
