---
description: Make decisions and repeat work in fresh with if, for and match.
---

# Control flow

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

A condition has to be `true` or `false`. fresh doesn't guess what an empty text or a `0` means, so compare them, as in
`name != ""`. See [Operators](../reference/operators.md) for the full list.

### Ask a program

Some programs answer with their exit code, like `test -f`, which looks for a file. Run them inside `$( )` and compare the
code:

```fresh
if $(test -f .env).code != 0 {
    cp .env.example .env
}
```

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

To loop over what a command gives, put it inside `$( )`. The output of a program is one item per line, whatever spaces
the lines have. `ls` gives one file at a time:

```fresh
for branch in $(git branch --format "%(refname:short)") {
    echo "Branch: ${branch}"
}

for file in $(ls *.log) {
    echo "${file.name} takes ${file.size}"
}
```

A loop has no variables of its own, so it can change one that already exists:

```fresh
total = 0b
for file in $(ls) {
    total = total + file.size
}
echo $total
```

`for` is the only loop. To pick or change the items of a list, `filter` and `map` are often shorter. See
[Structured data](structured-data.md).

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

A pattern can be any literal, such as text, a number or `true`. If no arm fits, nothing happens.

A name fits any value, like `_`, and keeps it in a variable:

```fresh
match ext {
    "jpg" | "png" => echo "Image",
    other         => echo "I don't know ${other} files",
}
```

When an arm needs more than one statement, use a block:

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
