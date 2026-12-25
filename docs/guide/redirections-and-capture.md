---
description: Send output to files with named streams, read input from a file, and capture the result of a command.
---

# Redirections and capture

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

Write `err>` and `all>` as one word, without a space before the `>`. If you type `2>` by habit, fresh tells you what to
write instead.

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

You can use more than one redirection:

```fresh
npm run build > build.log err> errors.log
```

They go at the end of the pipeline, and cover all of it. `>` takes the output of the last command, `<` feeds the first
one, and `err>` collects the errors of every command:

```fresh
git log | grep fix | sort > fixes.txt err> errors.txt
```

### Hide errors

```fresh
find / -name "*.conf" err> /dev/null
```

This hides what programs write, but a program that fails still stops the script. `find` does that when there is a folder
it can't open. When a command of fresh itself fails, such as `cd` or `ls`, that is not output but an
error that stops the script. To go on in either case, use [`try`](error-handling.md).

### Save data

A table goes to a file as aligned text. To read it again later, choose a format first:

```fresh
ls | to json > files.json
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

or directly as an argument. The output is always one argument, also when it contains spaces:

```fresh
git diff $(git merge-base main HEAD)
```

A pipeline works too:

```fresh
changes = $(git status --short | grep docs)
```

The newline at the end of the output is left out.

### Keep data

Commands that give data keep it as it is. This is a list of files, not text:

```fresh
files = $(ls | filter(f => f.size > 1mb))
echo "${files.length} large files, and the first is ${files[0].name}"

config = $(open package.json)
echo $config.version
```

### More than the output

The text of a captured command remembers how the command went. Use it as text and you get the output. Use one of its
fields to get the rest:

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

A failing command inside `$( )` doesn't stop the script by itself, so that you can look at the code. If you use the text
instead, as in `echo $result`, the script stops there: a failure is never ignored by accident.

In Bash, `$(...)` gives you the output only. The exit code is in `$?`, which the next command overwrites,
and capturing errors separately takes a temporary file or similar.

## Next steps

- [Error handling](error-handling.md) shows how to react to failures with `try` and `catch`.
- [Converting text to data](converting-text-to-data.md) turns text output into tables and lists.
- [Variables and strings](variables-and-strings.md) covers `${...}` and quoting.
