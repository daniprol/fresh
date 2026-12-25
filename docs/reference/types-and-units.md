---
description: The kinds of values in fresh, how to write them, and the units for sizes and durations.
---

# Types and units

Every variable and every item in a pipeline is a value with a type:

```fresh
retries = 3
limit = 50mb
timeout = 30s
servers = ["web", "api"]
```

You never declare the type. It follows from how you write the value.

## All types

| Type | Example | Notes |
| --- | --- | --- |
| Null | `null` | No value |
| Boolean | `true`, `false` | |
| Integer | `42` | 64-bit, can be negative |
| Float | `3.14` | 64-bit, needs a digit on both sides of the point |
| [Size](#sizes) | `50mb` | A number of bytes |
| [Duration](#durations) | `2s` | A length of time |
| String | `"Hello ${name}"` | Text, with `${...}` replaced by its value |
| Raw string | `r"\d+"` | Also a string, but every character is kept as written |
| [List](#lists-objects-and-tables) | `[1, 2, 3]` | Values in order |
| [Object](#lists-objects-and-tables) | `{ name: "Ada" }` | Named fields |
| Range | `1..10` | Two integers, mostly used in [`for` loops](../guide/control-flow.md) |
| Function | `f => f.name` | See [Functions](../guide/functions.md) |

Three more types have no notation of their own:

| Type | Where it comes from |
| --- | --- |
| Bytes | The raw output of an external program, before a [converter](../guide/converting-text-to-data.md) reads it |
| Captured text | [`$( )`](../guide/redirections-and-capture.md#capturing-output). It works like any other text, and also has the fields `stdout`, `stderr` and `code` |
| Background process | [`spawn`](../guide/background-and-parallel.md). You can call `kill()` and `wait()` on it |

## Sizes

Write a number followed by a unit, in lowercase and without a space:

| Unit | Meaning | Bytes |
| --- | --- | --- |
| `b` | Byte | 1 |
| `kb` | Kilobyte | 1,024 |
| `mb` | Megabyte | 1,048,576 |
| `gb` | Gigabyte | 1,073,741,824 |

```fresh
ls | filter(f => f.size > 1.5gb)
```

Each unit is 1,024 times the one before it, so `50mb` is 52,428,800 bytes. You can mix units, because fresh
stores every size in bytes:

```fresh
limit = 1mb + 512kb
```

!!! note "1,024 or 1,000?"

    Some tools and most disk makers count 1,000 bytes in a kilobyte, and write KiB for 1,024. In fresh, `kb` always
    means 1,024 bytes.

## Durations

| Unit | Meaning | Milliseconds |
| --- | --- | --- |
| `ms` | Millisecond | 1 |
| `s` | Second | 1,000 |
| `m` | Minute | 60,000 |
| `h` | Hour | 3,600,000 |

```fresh
timeout = 1m + 30s
sleep $timeout
```

fresh stores durations in milliseconds, so `2s` is 2,000. Note that `5m` is five minutes, and `5mb` is five
megabytes.

## Lists, objects and tables

A list holds values in order. An object holds named fields, and keeps them in the order you wrote them:

```fresh
servers = ["web", "api"]
user = { name: "Ada", "home folder": "/home/ada" }
```

Quote a field name if it contains spaces or other special characters. Read values with a dot or
with brackets. The first item of a list is number 0, and `servers[-1]` is the last one:

```fresh
echo "${user.name} uses ${servers[0]}"
home = user["home folder"]
```

An item or a field that doesn't exist is an error, which lists the fields there are.

A few fields are always there:

| Field | Of | What it gives |
| --- | --- | --- |
| `length` | Lists, ranges, text | How many items or characters it has |
| `stem` | Text, files from `ls` | The file name without its folder and extension: `cat` for `photos/cat.png` |
| `extension` | Text, files from `ls` | `png` for `photos/cat.png` |

A trailing comma is allowed, which helps when a list spans several lines:

```fresh
ports = [
    3000,
    8080,
]
```

A **table** is not a separate type. It is a list of objects with the same fields, and fresh prints it with
rows and columns:

```fresh
team = [
    { name: "Ada", role: "engineer" },
    { name: "Grace", role: "admiral" },
]
```

This is also the shape that `ls` returns. See [Structured data](../guide/structured-data.md).

## See also

- [Variables and strings](../guide/variables-and-strings.md) covers assignment and interpolation.
- [Operators](operators.md) lists what you can do with values.
