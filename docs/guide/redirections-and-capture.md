---
status: planned
description: Send output to files with named streams, read input from a file, and capture the result of a command.
---

# Redirections and capture

!!! planned "Planned for phase 3"

    This page describes the design. The feature is not available yet.

A redirection sends the output of a command to a file. A capture keeps it in a variable.

```fresh
npm run build > build.log err> errors.log
branch = $(git branch --show-current)
```

## Redirections

Every program has two output streams: standard output for results, and standard error for problems. Bash
refers to them by number. fresh calls them by name:

| fresh | What it does | Bash |
| --- | --- | --- |
| `> file` | Write output to a file, replacing its content | `> file` |
| `>> file` | Add output to the end of a file | `>> file` |
| `err> file` | Write errors to a file | `2> file` |
| `all> file` | Write output and errors to the same file | `> file 2>&1` |
| `< file` | Read input from a file | `< file` |

Write `err>` and `all>` as one word, without a space before the `>`.

### Keep everything a command prints

=== "fresh"

    ```fresh
    npm test all> test.log
    ```

=== "Bash"

    ```bash
    npm test > test.log 2>&1
    ```

In Bash the order matters: `2>&1 > test.log` still prints errors on the screen. `all>` has no order to get
wrong.

### Split output and errors

You can use more than one redirection. They go at the end of the pipeline:

```fresh
npm run build > build.log err> errors.log
```

### Hide errors

```fresh
find / -name "*.conf" err> /dev/null
```

### Add to a file

```fresh
date >> visits.log
```

### Read from a file

```fresh
wc -l < visits.log
```

### File names in variables

The file name can be a variable or a string. Spaces in it are safe:

```fresh
month = "march 2026"
npm run report > "report ${month}.txt"
```

!!! tip "`>` also means greater than"

    Inside parentheses, fresh reads code, so in `filter(f => f.size > 1mb)` the `>` compares two sizes.
    After a command, `>` writes to a file.

## Capturing output

`$(...)` runs a command and gives you its result. Use it to fill a variable:

```fresh
branch = $(git branch --show-current)
echo "You are on ${branch}"
```

or directly as an argument:

```fresh
git diff $(git merge-base main HEAD)
```

A pipeline works too:

```fresh
changes = $(git status --short | grep docs)
```

### More than the output

A captured result remembers how the command went. Use it as a string and you get the output. Use one of
its fields to get the rest:

| Field | What it holds |
| --- | --- |
| `.stdout` | What the command printed |
| `.stderr` | The errors it printed |
| `.code` | The exit code. `0` means success |

```fresh
result = $(npm test)

if result.code != 0 {
    echo "Tests failed with code ${result.code}"
    echo $result.stderr
}
```

In Bash, `$(...)` gives you the output only. The exit code is in `$?`, which the next command overwrites,
and capturing errors separately takes a temporary file or similar.

## Next steps

- [Error handling](error-handling.md) shows how to react to failures with `try` and `catch`.
- [Converting text to data](converting-text-to-data.md) turns text output into tables and lists.
- [Variables and strings](variables-and-strings.md) covers `${...}` and quoting.
