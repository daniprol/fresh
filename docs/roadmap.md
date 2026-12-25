---
description: What fresh can do, what it leaves out on purpose, and what is missing for now.
---

# Status

fresh is version 0.1. Everything in this documentation works, and you can use it for daily commands and for scripts.
It is young, though, so [keep your login shell](getting-started/install.md#keep-your-current-login-shell).

## What works

| Area | What you get |
| --- | --- |
| [Commands](guide/commands-and-pipes.md) | Programs, pipes, wildcards and quotes. A failing command stops the rest |
| [Prompt](guide/interactive-prompt.md) | Colors, suggestions, history, ++tab++ completion and errors that point at the mistake |
| [Data](guide/structured-data.md) | Tables from `ls` and `open`, with `filter`, `map` and `sort-by` |
| [Converters](guide/converting-text-to-data.md) | JSON, CSV, YAML, TOML, aligned columns and templates |
| [Scripts](guide/control-flow.md) | `if`, `for`, `match`, `fn`, `try`, redirections and `$( )` |
| [Background and parallel work](guide/background-and-parallel.md) | `spawn` and `parallel` |

## Left out on purpose

- **POSIX syntax.** Bash scripts run in Bash. [Design decisions](internals/design-decisions.md) explains why.
- **`while`, `break` and `continue`.** Loop over a range or a list, and leave a function early with `return`.
- **`&&` and `||`.** A `;` already stops after a failure, and `try` handles one.
- **Named arguments.** Functions take their arguments by position.

## Left out for now

- **Packages.** You [build fresh from source](getting-started/install.md).
- **A startup file and `alias`.** Variables and functions that you define at the prompt last until you close it.
- **Job control.** There is no `fg` or `bg`. Start background work with `spawn`.
- **Appending errors to a file.** There is `err>`, but no `err>>`.
- **Windows.** fresh compiles there, but most of its tests only run on Linux and macOS.

Found something else? [Open an issue](https://github.com/daniprol/fresh/issues).
