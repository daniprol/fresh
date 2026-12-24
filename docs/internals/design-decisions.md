---
description: The main design decisions behind the fresh shell, with the reason for each one and what it costs.
---

# Design decisions

Every decision here gives something up. Each entry says what was decided, why, and what it costs. It also
names the [phase](../roadmap.md) it belongs to. Phase 1 works today, and the later phases are planned.

## fresh is not POSIX compatible

**Decision.** fresh has its own syntax and does not try to run Bash or `sh` code. *(Phase 1)*

**Reason.** Much of what makes shell scripts error-prone is required behaviour in POSIX: splitting unquoted
variables on spaces, `[` being a command, `x = 5` meaning "run a program called `x`". A compatible shell has
to keep all of it. Existing scripts are not lost, because a script that starts with `#!/bin/sh` or
`#!/bin/bash` still runs in the shell it was written for.

**Cost.** You cannot paste a Bash snippet and expect it to work, and what your fingers know needs
retraining. Scripts meant to be loaded with `source`, such as a Python virtual environment's `activate`,
are harder still: run through their shebang they become a child process, and a child cannot change its
parent's environment.

## A failing command stops everything

**Decision.** A failing command is an error, like an exception. It stops the script, or the rest of the line,
unless something catches it. *(Phase 1, and `try`/`catch` in phase 3)*

```fresh
cd build; rm -r *
```

**Reason.** In Bash, when `cd build` fails, `rm -r *` runs anyway, in the wrong folder. `set -e` helps, but it
has to be remembered in every script and has exceptions of its own. Most languages stop on an error that
nobody handles, and that is the safer default for a tool that deletes files.

**Cost.** Some programs report a failure when nothing is wrong. `grep` ends with code 1 when it finds no match,
and that also stops the script. Until `try` arrives, there is no way around it.

## Two parsing modes

**Decision.** A statement is read either as a command or as code, depending on how it starts.
*(Command mode in phase 1, expression mode in phase 2)*

**Reason.** Commands and code want opposite things from the same characters. In `ls -la ./logs`, the `-` and
`/` belong to words. In `(total - used) / 2` they are arithmetic. One set of rules would force you either to
quote file names or to write arithmetic in a special form, like `$(( ))` in Bash.

```fresh
x = 5
echo $x
if x > 3 {
    echo "big"
}
```

**Cost.** You have to know which mode you are in. The example shows it: `x` needs a `$` as a command
argument and must not have one in the condition. The implementation pays too. The lexer cannot run on its
own, because it needs to know the mode, and so does every syntax highlighter or editor plugin. The exact
rules are in the [grammar reference](../reference/grammar.md).

## One type for all data

**Decision.** Everything is a `Value`: text, numbers, sizes, durations, lists, objects. A table is a list of
objects, not a separate type. *(Phase 2)*

**Reason.** Built-ins can be combined freely when they all accept and return the same type. Sizes and
durations keep their meaning, so `f.size > 1mb` compares numbers. In a text pipeline, you would first have to
find the right column and convert `1.2M` yourself.

**Cost.** Type errors appear when a command runs, not before. Nothing guarantees that every row of a table
has the same columns, so each built-in has to cope with a missing field or an unexpected kind of value.
Values also live in memory: a list of a million rows is a million rows in RAM.

## External programs are joined by OS pipes

**Decision.** In `git log | grep fix`, the operating system connects the two programs directly. fresh does
not read the output and pass it on. *(Phase 1)*

**Reason.** The simpler design is to collect the output of the first program and then give it to the second.
That fails on a 10 GB log, and it shows nothing until the first program ends, so `tail -f` would never print.
With an OS pipe, both programs run at once and memory use stays flat. A fast writer waits when the pipe is
full, without any code in the shell.

**Cost.** fresh never sees the bytes, so it cannot inspect, count or convert them between two external
programs. Joining the processes also takes care: if the shell forgets to close its own copy of the pipe's
write end, the reader waits forever for input that will not come.

## Text becomes data only when you ask

**Decision.** Output from an external program arrives at a built-in as a stream of bytes. You name the
converter, such as `from json` or `detect columns`. *(Phase 3)*

```fresh
docker ps | detect columns
```

**Reason.** Programs do not say what format they print. Guessing works until a file name looks like a number
or a tool changes its layout. A named converter makes the assumption visible in the script. The converters
are generic, so fresh does not need special knowledge of every tool.

**Cost.** There is one more stage to type, and you need to know what the program prints. `detect columns`
depends on aligned columns and a header row, so a layout without them needs another converter. See
[Converting text to data](../guide/converting-text-to-data.md).

## Named redirections

**Decision.** `err>` redirects errors and `all>` redirects both streams. File descriptor numbers are not part
of the syntax. *(Phase 3)*

=== "fresh"

    ```fresh
    npm run build all> build.log
    ```

=== "Bash"

    ```bash
    npm run build > build.log 2>&1
    ```

**Reason.** In Bash, the order matters. `2>&1 > build.log` looks equivalent, but it leaves errors on the
terminal, because `2>&1` copies wherever output points at that moment. Names say what you want and leave no
order to get wrong.

**Cost.** Names cover the common cases only. Bash can swap two streams or open extra descriptors such as `3>`,
and fresh has no syntax for that. A script that needs it is better off staying in Bash.

## Variables are never split

**Decision.** A string variable is always passed as exactly one argument, whatever it contains. *(Phase 2)*

```fresh
name = "report 2026.pdf"
rm $name
```

**Reason.** In Bash, an unquoted `rm $name` tries to delete two files, `report` and `2026.pdf`. The fix is to
quote every variable, every time. The mistake stays hidden until a file name contains a space, and then it
can delete the wrong thing.

**Cost.** Some Bash scripts rely on splitting, for example by keeping `-l -a` in one variable and expanding it
into two options. In fresh that is one argument containing a space, and most programs will reject it.

## `env.` instead of `export`

**Decision.** Environment variables live under `env`. Plain variables belong to the shell and are not passed
to programs. *(Phase 2)*

```fresh
port = 3000
env.NODE_ENV = "production"
```

**Reason.** In Bash both look the same, and the difference is whether someone ran `export` earlier. Forget it
and the program does not see the variable, with no error. Here the name itself tells you who can see it.

**Cost.** It is longer to type, most of all for one-off settings: Bash's `DEBUG=1 npm start` becomes a
`with { DEBUG: "1" } { npm start }` block. In return, the block marks where the setting ends. See
[Environment variables](../guide/environment-variables.md).
