---
description: A five-minute tour of the fresh shell, covering commands, pipes, failures, tables and a first script.
---

# First steps

This tour takes about five minutes. You need a
[working build](install.md) and the folder you cloned.

In the examples, `$ ` stands for the prompt. Type what comes after it. The real prompt shows your current
folder, as in `~/fresh ❯`, and its arrow turns red after a command fails.

## 1. Start the shell

From the cloned `fresh` folder, in your usual terminal:

```console
$ ./target/release/fresh
```

Everything from here until step 9 happens inside fresh.

## 2. Run some commands

Type a command the way you would in any other shell:

```console
$ git status
$ ls -la
```

Commands turn green while you type if they exist, and red if they don't. ++tab++ completes names.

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

The columns have names, and a size is a real size. This keeps the files over 8 KB in `src`, from small to large:

```console
$ ls src | filter(f => f.size > 8kb) | sort-by(size)
```

The output of other programs can become a table too:

```console
$ ps | detect columns | first 5
```

[Structured data](../guide/structured-data.md) explains what you can do with one.

## 8. Write a script

Save this in the folder you are in as `sizes.fresh`, with your usual editor:

```fresh
fn report(folder, limit = 8kb) {
    large = $(ls $folder | filter(f => f.size > limit))
    echo "${folder} has ${large.length} files over ${limit}"
}

for folder in ["src", "docs"] {
    report $folder
}
```

Run it with fresh, and delete it when you are done:

```console
$ ./target/release/fresh sizes.fresh
$ rm sizes.fresh
```

If you make a mistake, fresh shows the line and doesn't run any of the script when it isn't valid code.

## 9. Leave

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

- [Commands and pipes](../guide/commands-and-pipes.md) explains the basics in more detail.
- [Coming from Bash](coming-from-bash.md) puts both languages side by side.
- [Structured data](../guide/structured-data.md) shows what else you can do with a table.
- [Control flow](../guide/control-flow.md), [functions](../guide/functions.md) and
  [error handling](../guide/error-handling.md) are what you need to write scripts.
- [Built-in commands](../reference/built-in-commands.md) lists everything that comes with fresh.
