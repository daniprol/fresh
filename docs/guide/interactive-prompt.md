---
description: What the fresh prompt does while you type, with colors, suggestions, Tab completion and errors that point at the mistake.
---

# The interactive prompt

The prompt reads your line on every key press, with the same parser that runs it. It can show you a mistake before you
press ++enter++.

## Colors

| Color | What it marks |
| --- | --- |
| Green | A command that exists |
| Red | A command that does not exist, or code that can't be right |
| Magenta | Keywords, such as `if`, `for` and `true` |
| Cyan | Variables, such as `$user` |
| Yellow | Text and numbers, with their units |
| Gray | Comments, and the suggestion after your cursor |

fresh looks for the command each time, so a program you just installed turns green at once. A path such as
`./build.sh` is green when you are allowed to run the file.

To turn the colors off, set the `NO_COLOR` environment variable to `1` before you start fresh.

## Suggestions

When the start of your line matches one you typed before, the rest appears in gray. Press ++right++ to accept it, or
keep typing to ignore it.

fresh keeps your history in `.fresh_history`, in your home folder. Press ++up++ to go back through it, or ++ctrl+r++ to
search it.

## Tab completion

++tab++ completes the word before the cursor. If there are several options, it types what they have in common and lists
them.

| You type | ++tab++ offers |
| --- | --- |
| `gi` | Commands, and the functions you defined |
| `cat no` | Files and folders |
| `cd pro` | Only folders |
| `./bu` | Only files you can run, and folders |
| `echo $us` | Variables |
| `echo $user.` | The fields of that object |
| `echo $env.HO` | Environment variables |

Names with spaces get the `\` they need, as in `My\ Files/`. If you started with a quote, fresh closes it for you.
Hidden files appear once you type the `.`.

++tab++ never runs anything. In `ls | filter(f => f.si`, fresh can't know what `f` will be, so it offers nothing.

## Errors that point at the mistake

When a line fails, fresh underlines the part that caused it:

```text
~/fresh ❯ ls -la | gerp Cargo
  × command not found: gerp
   ╭────
 1 │ ls -la | gerp Cargo
   ·          ────
   ╰────
```

A program that runs and then fails gets one line, because it has usually explained the problem itself:

```text
~/fresh ❯ grep missing README.md
fresh: grep failed with exit code 1
```

If your fingers type Bash, the message says what to write instead:

```text
~/fresh ❯ npm test && npm run build
  × `&&` is not part of fresh: use `;`, which already stops when a command fails
   ╭────
 1 │ npm test && npm run build
   ·          ──
   ╰────
```

Scripts show errors in the same way, with the name of the file. When the output goes to a log or another program, each
error is a single line that is easy to search:

```text
deploy.fresh:3:1: command not found: gerp
```

## Lines that continue

If a line is not finished, ++enter++ starts a new one instead of running it. This happens after a final `|` or `\`, and
inside open quotes or brackets.

```console
$ ls -la |
grep Cargo
```

++ctrl+c++ drops the line you are typing, and ++ctrl+d++ on an empty line closes the shell.
