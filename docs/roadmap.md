---
description: What fresh can do today, and what each of the four build phases adds.
---

# Roadmap

fresh is built in four phases. Each one ends with something you can use.

| Phase | What it adds | Status |
| --- | --- | --- |
| 1. Core shell | Run programs and connect them | Available |
| 2. Values and data | Variables, tables, `filter` and `map` | Partly available |
| 3. Scripting | `if`, `for`, `fn`, `try`, redirections, converters | Partly available |
| 4. Interactive polish | Highlighting, suggestions, completion | Partly available |

Pages about planned features have a clock icon in the sidebar and a note at the top.

## Phase 1: core shell

The shell you can use today:

- An interactive prompt with history, script files, and `fresh -c "..."`
- Programs connected by pipes, without loading the data into memory
- `cd`, `echo` and `exit`
- Wildcards, quotes, comments and `~`
- ++ctrl+c++ stops the program and keeps the shell
- A failing command stops the script

```console
$ git log --oneline | grep fix | wc -l
```

Read more: [Commands and pipes](guide/commands-and-pipes.md)

## Phase 2: values and data

Built-in commands start to pass real values to each other instead of text:

- [Variables and strings](guide/variables-and-strings.md) with `${...}`
- [Environment variables](guide/environment-variables.md) under `env`
- [Sizes and durations](reference/types-and-units.md) such as `50mb` and `2s`
- [Tables](guide/structured-data.md) from `ls` and `open`, with `sort`, `first` and `last` (**available**), and with
  `filter`, `map` and `sort-by`

```fresh
ls | filter(f => f.size > 1mb) | sort-by(size)
```

## Phase 3: scripting

Enough of a language to write a deploy or cleanup script:

- [Control flow](guide/control-flow.md), [functions](guide/functions.md) and
  [error handling](guide/error-handling.md)
- [Redirections and captured output](guide/redirections-and-capture.md)
- [Converters](guide/converting-text-to-data.md) such as `from json` and `detect columns` (**available**)
- [Background and parallel work](guide/background-and-parallel.md)

```fresh
try {
    git pull
} catch (err) {
    echo "Failed (code ${err.code})"
}
```

## Phase 4: interactive polish

The prompt helps you while you type:

- Live syntax highlighting, with known commands in green and unknown ones in red
- Suggestions from your history
- Tab completion for files, commands and the fields of an object
- Error messages that point at the exact place in your code
