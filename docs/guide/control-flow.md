---
status: planned
description: Make decisions and repeat work in fresh with if, for and match.
---

# Control flow

!!! planned "Planned for phase 3"

    This page describes the design. The feature is not available yet.

```fresh
if count > 10 and env.MODE == "prod" {
    echo "Too many files"
} else {
    echo "OK"
}
```

fresh has three statements that choose or repeat work: `if`, `for` and `match`. All of them use curly braces,
and none of them need parentheses around the condition.

The part after the keyword is an expression, so you write `count`, not `$count`. Inside the braces you write
commands again, so there you need the `$`. The reason is explained in
[command mode and expression mode](variables-and-strings.md#command-mode-and-expression-mode).

## Choose with `if`

Add as many `else if` branches as you need:

```fresh
if env.MODE == "prod" {
    npm run build
} else if env.MODE == "test" {
    npm test
} else {
    npm start
}
```

Conditions use the same operators for numbers, text and sizes. Combine them with `and`, `or` and `not`:

=== "fresh"

    ```fresh
    if count > 10 and mode == "prod" {
        echo "Too many files"
    }
    ```

=== "Bash"

    ```bash
    if [[ $count -gt 10 && $mode == "prod" ]]; then
        echo "Too many files"
    fi
    ```

See [Operators](../reference/operators.md) for the full list.

## Repeat with `for`

Loop over a list:

```fresh
for folder in ["logs", "cache", "build"] {
    mkdir $folder
}
```

The list can also be in a variable:

```fresh
hosts = ["web-1", "web-2"]

for host in hosts {
    ssh $host uptime
}
```

To count, loop over a range:

```fresh
for i in 1..10 {
    echo $i
}
```

Both ends of a range can be expressions, such as `1..count`.

`for` is the only loop in the design. To pick or change items in a list, `filter` and `map` are often
shorter. See [Structured data](structured-data.md).

!!! note "File patterns belong to commands"

    `*.log` is a file pattern only in a command, such as `rm *.log`. After `in`, fresh reads an expression,
    where `*` means multiply.

## Compare one value with `match`

Use `match` when you would otherwise write many `else if` branches about the same value:

```fresh
match ext {
    "jpg" | "png" => echo "Image",
    "mp4"         => echo "Video",
    _             => echo "Other",
}
```

- Each line is an arm: a pattern, `=>`, and what to run.
- `|` between patterns means "or".
- `_` matches anything. Put it last.
- The comma after an arm is optional.

A pattern can be any literal, such as text, a number or `true`. When an arm needs more than one statement, use
a block:

```fresh
match env.MODE {
    "prod" => {
        npm test
        npm run build
    },
    "dev" => npm start,
    _     => echo "Set MODE to prod or dev",
}
```

`match` does the job of `case` in Bash and `switch` in JavaScript. There is no `break` to forget, because an
arm ends where its statement or block ends.

## Related pages

- [Functions](functions.md)
- [Error handling](error-handling.md)
