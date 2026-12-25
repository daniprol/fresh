---
description: A five-minute tour of the fresh shell, covering commands, folders, pipes, Ctrl+C and exit.
---

# First steps

This tour takes about five minutes and uses only what works today. You need a
[working build](install.md) and the folder you cloned.

In the examples, `$ ` stands for the prompt. Type what comes after it. The real prompt shows your current
folder, as in `~/fresh ❯`, and its arrow turns red after a command fails.

## 1. Start the shell

From the cloned `fresh` folder, in your usual terminal:

```console
$ ./target/release/fresh
```

Everything from here until step 7 happens inside fresh.

## 2. Run some commands

Type a command the way you would in any other shell:

```console
$ git status
$ ls -la
```

`git` and `ls -la` are ordinary programs on your computer. fresh finds them through your `PATH`, starts
them, and passes along the arguments you typed after the name.

## 3. Move around

Go into the `docs` folder, check where you are, and go back to where you came from:

```console
$ cd docs
$ pwd
$ cd -
$ pwd
```

The two `pwd` commands print different folders. `cd` is built into fresh, because a separate program
could only change its own folder, not the shell's.

## 4. Connect commands with a pipe

A pipe, written `|`, sends the output of one command into the next. This lists all files, then keeps
only the lines that contain `Cargo`:

```console
$ ls -la | grep Cargo
```

You can chain more than two. This counts those lines instead of printing them:

```console
$ ls -la | grep Cargo | wc -l
```

## 5. See what happens when something fails

There is no `build` folder here, so the first command fails:

```console
$ cd build; echo "This never prints"
```

fresh stops at the first failure and tells you what went wrong. In Bash, the second command would still run.
That difference matters when it is `rm -r *` instead of `echo`.

## 6. Stop a command

Start something slow:

```console
$ sleep 60
```

Press ++ctrl+c++. The `sleep` command stops, and fresh stays open and ready for the next command.

## 7. Look at data

Without a flag, `ls` is built into fresh and gives you a table instead of text. `open` does the same for JSON, CSV,
YAML and TOML files:

```console
$ ls docs
$ open Cargo.toml
```

The output of other programs can become a table too:

```console
$ ps | detect columns | first 5
```

[Structured data](../guide/structured-data.md) explains what you can do with one.

## 8. Leave

`exit` closes the shell. You can give it a status code, which tells the program that started fresh how
things went:

```console
$ exit 3
```

You are back in your usual shell. If that is Bash or Zsh, ask it for the code, which should be `3`:

```console
$ echo $?
```

By convention `0` means success and any other number means a problem. For everyday use, plain `exit`
is all you need.

## What comes next

You can filter that table of files by their real size:

```fresh
ls | filter(f => f.size > 1mb) | sort-by(size)
```

You can also write scripts with [conditions and loops](../guide/control-flow.md),
[functions](../guide/functions.md) and [error handling](../guide/error-handling.md):

```fresh
try {
    git pull
} catch (err) {
    echo "Failed (code ${err.code}): ${err.stderr}"
}
```

Where to go from here:

- [Commands and pipes](../guide/commands-and-pipes.md) explains the basics in more detail.
- [Coming from Bash](coming-from-bash.md) puts both languages side by side.
- [Built-in commands](../reference/built-in-commands.md) lists everything that comes with fresh.
