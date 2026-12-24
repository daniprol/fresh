---
description: Every operator in fresh expressions, with precedence, word operators, ranges and arithmetic with sizes and durations.
---

# Operators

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
| 2 | `-` | Negative | `-offset` |
| 3 | `*` `/` `%` | Multiply, divide, remainder | `width * height` |
| 4 | `+` `-` | Add, subtract | `count + 1` |
| 5 | `..` | Range | `1..10` |
| 6 | `<` `<=` `>` `>=` | Order | `file.size > 1mb` |
| 7 | `==` `!=` | Equal, not equal | `mode == "prod"` |
| 8 | `not` | The opposite | `not done` |
| 9 | `and` | Both are true | `a and b` |
| 10 | `or` | At least one is true | `a or b` |
| 11 | `=>` | Arrow function | `f => f.name` |

Use parentheses to change the order: `(a + b) * 2`.

Some results of this table:

| You write | fresh reads |
| --- | --- |
| `a + b * c` | `a + (b * c)` |
| `-point.x` | `-(point.x)` |
| `1..count - 1` | `1..(count - 1)` |
| `not a == b` | `not (a == b)` |
| `a or b and c` | `a or (b and c)` |
| `f => f.size > 1mb and f.type == "file"` | `f => ((f.size > 1mb) and (f.type == "file"))` |

## `and`, `or`, `not`

fresh uses words for logic, as Python does. `&&`, `||` and `!` are not part of the language.

```fresh
if env.MODE == "prod" and not tests_passed {
    echo "Run the tests first"
}
```

They need `true` or `false` on both sides. fresh doesn't guess whether `0` or an empty text counts as true, so compare
them: `count != 0`. The right side is only looked at when the left one doesn't already decide.

## Comparisons

`==` and `!=` test whether two values are equal. Values of different types never are: `"1" == 1` is false. `<`, `<=`, `>` and `>=` test their order.

Comparisons can't be chained: `1 < x < 10` is an error. Join two comparisons instead:

```fresh
in_range = x > 1 and x < 10
```

A single `=` is not an operator. It assigns a variable and can only be used as a statement, so
`if mode = "prod"` is a syntax error and not a hidden assignment.

## Ranges

`start..end` makes a range of whole numbers, with both ends included: `1..3` is 1, 2 and 3. If the end is smaller than
the start, the range is empty. It works wherever a list does, and it is mostly used in a loop:

```fresh
for i in 1..10 {
    echo $i
}
```

Arithmetic comes before `..`, so `1..count + 1` needs no parentheses. A range has exactly two ends:
`1..5..10` is not valid. `for` is planned for phase 3, see [Control flow](../guide/control-flow.md).

## Arithmetic with numbers

`6 / 2` is the whole number 3, and `5 / 2` is 2.5. Dividing by zero is an error, and so is a whole number that gets too
large. `+` also joins two texts or two lists. It never converts a number to text: use `"${count} files"`.

## Arithmetic with units

Sizes and durations are values, not text, so you can add and compare them. The units can differ:

```fresh
limit = 1mb + 512kb
timeout = 1m + 30s
```

fresh stores every size in bytes and every duration in milliseconds. `limit` is 1,572,864 bytes, and `timeout`
is 90,000 milliseconds. For the same reason, `1mb == 1024kb` is true.

You can multiply and divide them by a number (`2 * 1mb`), and dividing two sizes gives a number (`10mb / 2mb` is 5). They
can't be negative, so `1kb - 1mb` is an error.

Write the unit directly after the number. [Types and units](types-and-units.md) lists all of them.

## Symbols that are not expression operators

| Symbol | Where it is used |
| --- | --- |
| `|` | Between commands in a [pipeline](../guide/commands-and-pipes.md), and between patterns in [`match`](../guide/control-flow.md) |
| `>` `>>` `err>` `all>` `<` | After a command, as a [redirection](../guide/redirections-and-capture.md) |
| `=` | In an assignment, and for default values of [function](../guide/functions.md) parameters |
| `$` | In a command, before a [variable](../guide/variables-and-strings.md) |

The exact rules are in the [grammar](grammar.md).
