---
description: Run programs, connect them with pipes, use wildcards and quotes, and see how fresh handles failures.
---

# Commands and pipes

```console
$ git log --oneline | grep fix | wc -l
```

This runs three programs and connects them, so you see how many commit titles contain "fix". If you have
used Bash, you already know how to do this in fresh.

## Run a command

The first word is the program. The words after it are its arguments, separated by spaces:

```console
$ git status
$ cargo build --release
$ grep -n main src/main.rs
```

fresh looks for the program in the folders listed in your `PATH`. To run a file that is not on your
`PATH`, write its path, such as `./backup.sh`.

Put several commands on one line with `;`. Continue a long command on the next line by ending the line with
`|` or `\`. A comment starts with `#` or `//`:

```fresh
cd src; ls   // two commands

git log --oneline |
    grep fix |
    wc -l
```

## Quotes

You need quotes when an argument contains spaces or characters such as `|` and `;`. There are three kinds:

| You write | What it means |
| --- | --- |
| `"Fix the\tlogin page"` | Text with escapes: `\t` becomes a tab and `\n` a new line |
| `'Costs $5'` | Exactly the text between the quotes |
| `r"\d+\.\d+"` | Also exactly the text between the quotes, useful when it contains a `'` |

Parts written together form one argument, so `--name="my file".txt` is a single word.

## Wildcards

`*` stands for any part of a file name, and `**` also looks inside subfolders. `~` is your home folder:

```console
$ wc -l *.md
$ grep TODO src/**/*.rs
$ cd ~/projects
```

Hidden files are skipped. A pattern that matches nothing is passed on as you typed it.

## Connect commands with a pipe

`|` sends the output of the command on the left to the input of the command on the right. You can connect
as many commands as you need:

```console
$ cat server.log | grep ERROR | sort | uniq -c
```

The commands run at the same time. fresh connects them with pipes from the operating system, so data goes
directly from one program to the next:

```mermaid
flowchart LR
    A[cat server.log] -->|OS pipe| B[grep ERROR] -->|OS pipe| C[wc -l]
```

fresh does not collect the data in memory, so the size of a log file does not affect how much memory the
shell uses.

## When a command fails

A failing command stops the rest of the line, or the rest of the script:

```console
$ cd build; rm -r *
```

If there is no `build` folder, `rm` never runs. Bash would carry on and delete the files in the folder you
are in. This is why fresh has no `&&`: `;` already means "and then, if that worked".

A failure anywhere in a pipeline counts, not only in the last command. In a script, the message says where it
happened:

```text
deploy.fresh:4:1: command not found: gti
```

!!! note "Some programs use failure as an answer"

    `grep` reports a failure when it finds nothing, so `grep TODO notes.txt; echo "done"` prints `done` only if
    there is a match. [`try` and `catch`](error-handling.md) will handle such cases (planned for phase 3).

## Exit codes

When fresh runs a script or `fresh -c`, it ends with one of these codes:

| Code | Meaning |
| --- | --- |
| 0 | Everything worked |
| 1 | A built-in command failed, such as `cd` to a folder that does not exist |
| 2 | The code has a syntax error. Nothing was run |
| 126 | The program exists but cannot be run |
| 127 | The program was not found |
| 130 | Stopped with ++ctrl+c++ |
| Other | The exit code of the program that failed |

## Stop a command

Press ++ctrl+c++ to stop the command that is running. fresh stays open, so you keep your session and your
current folder. ++ctrl+d++ on an empty line closes the shell.

## Built-in commands

Three commands are part of the shell instead of separate programs:

```console
$ cd src
$ cd -
$ echo "Back again"
$ exit
```

`cd -` returns to the previous folder. [Built-in commands](../reference/built-in-commands.md) has the details.

## Related pages

- [Structured data](structured-data.md), for pipes that carry tables instead of text (planned)
- [Redirections and capture](redirections-and-capture.md), to send output to a file (planned)
- [Architecture](../internals/architecture.md), for how fresh starts and connects programs
