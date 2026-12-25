# Design

How fresh works, and the choices that new features have to respect.

## From a line of code to running programs

```text
code ──lexer──▶ tokens ──parser──▶ syntax tree ──eval──▶ built-in commands
                                                    └──▶ external programs (exec)
```

Take `ls -la | grep Cargo`:

1. The **parser** builds a pipeline with two commands. It asks the **lexer** for one token at a time.
2. **eval** expands each word (`~`, wildcards) and looks for a built-in with that name.
3. There is none that fits, so **exec** starts both programs, with the output of the first connected to the second.
4. **exec** waits for both. If one failed, the pipeline is an error.

## Choices

### Reading code

- **Three modes.** `a-b` is one word in a command, a subtraction in an expression, and just text inside `"..."`. Only the
  parser knows which one it is reading, so the lexer never splits the code up front. The parser asks for the next token
  in the mode it needs, and peeking rewinds the lexer instead of storing a token.
- **Statements end** at a newline or a `;`. A line continues after a final `|` or `\`, inside open quotes, and until
  every bracket is closed. `else` and `catch` can start a new line after the `}`.
- **Comments** start with `#` or `//` at the start of a word. `issue#12` and `http://...` are ordinary words.
- **In a command, everything is text unless marked.** A word may contain any character except spaces and
  `| ; " ' $ ( ) { } < >`, and quotes or a `\` protect those too. Parts written together form one word:
  `--name="my file".txt`.
- **`$` marks a variable in a command**, also for the environment: `echo $env.HOME`. In `echo env.HOME`, `env.HOME` is
  text, like the file name `main.rs`.
- **`$name` takes the `.field` and `[index]` attached to it**, and nothing else: `$folder/src` works, but `$name.png` is
  the field `png`. Write `${name}.png` for that.
- **A stage can be a value**, to show it or to send it down the pipeline: `$files | sort`, `1..10 | map(...)`, `(1 + 2)`.
- **`x = ...` takes an expression, not a command.** `x = git status` is an error that explains `$(...)`.
- **Inside brackets, newlines mean nothing.** Elsewhere they end the statement, except after an operator.
- **Braces without spaces are text**, because programs use them: `stash@{0}`, `find . -exec rm {} +`. A block needs
  spaces inside its braces: `{ ls }`.
- **Keywords** (`if`, `for`, `fn`, `match`, `try`, `with`, `return`) only count as a whole word at the start of a
  statement. `echo if` and `for.sh` are ordinary words.
- **Redirections go at the end of the pipeline.** `<` feeds the first command, `>` takes the output of the last one, and
  `err>` and `all>` cover the errors of all of them.
- **What we leave out has its own error**, with what to write instead: `&&`, `2>`, `&`, `<<`, `while`, `export`...

### Running commands

- **A failing command is an error**, like an exception. It stops the script, or the rest of the line at the prompt, and
  `try`/`catch` catches it. There is no `&&` or `||`.
- **Any stage can fail a pipeline.** The one exception is a program that was cut short because the next one stopped
  reading, like `yes` in `yes | head -1`.
- **Built-ins win over programs with the same name, except when the first argument is a flag.** `echo hi` is built in
  and `echo -n hi` is the Unix program. `ls -la`, `sort -n`, `sleep --help` and the `open -a` of macOS follow the same
  rule (`has_unix_twin` in `src/builtins/mod.rs`).
- **Wildcards** skip hidden files. A pattern that matches nothing is passed on as typed, because URLs contain `?`.
- **The current folder** also belongs to the shell (`current_folder` in `src/shell.rs`), not to its process, which has
  only one for all threads. So a `cd` inside `spawn` or `parallel` doesn't move anything else. Always use
  `shell.find_path` before opening a path from the code. An empty path stays an error: `cd $target; rm -r *` never runs
  in the wrong folder because a variable was empty.
- **Environment variables** live in the shell's own `Environment`, which every program receives. Changing the variables
  of the process itself is unsafe in Rust while other threads run. `with { ... }` changes some of them, runs the block,
  and puts those back, but keeps any other change, like the `PWD` of a `cd`.
- **Ctrl+C** ends the running programs, never the shell. It stops the whole script or line, also in a loop that runs no
  program, and `try` doesn't catch it. Otherwise, a `try` inside a loop could never be stopped.
- **Where output goes** is part of the shell's state (`src/streams.rs`): the terminal, a file or a capture. `ls > a.txt`
  changes it while `ls` runs, so it works the same for programs, built-ins and functions.
- **`$(...)`** gives the data of a built-in as it is, and text for anything else, without the newlines at its end. The text
  also has `.stdout`, `.stderr` and `.code`. A command that fails inside is only an error when its text is used, so
  `result = $(npm test)` lets you look at `result.code`, and `echo $(npm test)` stops.
- **`err.stderr`**: inside `try` and `$(...)`, the errors of programs go through the shell, which shows them and keeps a
  copy. The error of a built-in is not output but an exception, so `err>` doesn't hide it. Use `try`.
- **`spawn`** runs its block in a thread, on a copy of the shell. Each program gets its own process group, so `kill()`
  also ends the programs that it started. It asks them to end, and forces them after two seconds. Everything in the
  background ends with the shell, so a script never leaves a server behind.
- **`exit`** travels up like an error, which leaves every block and function, but `try` doesn't catch it. Inside `spawn`
  it only ends that block.

### Showing errors

- **In a terminal**, an error underlines its place in the code. **Anywhere else**, like a log, it is one line that is easy
  to search: `deploy.fresh:3:1: command not found: gti`.
- **At the prompt, a program that fails gets a single line without the code.** It has usually explained itself, and
  `grep` also "fails" when it finds nothing.

### The prompt

- **Nothing is remembered between key presses.** Colors and completion look at the disk each time, so a program that was
  just installed is known at once.
- **The prompt reads code with the shell's own parser** (`src/parser/typing.rs`), so colors never disagree with what will
  run.

### The language

- **Variables follow Python's rules.** A function has its own variables. It can read the global ones, but assigning to a
  name inside it creates a variable of its own. `if`, `for` and other blocks have none of their own.
- **A function made inside another one remembers its variables** as they were at that moment (a closure).
- **Functions give values, and can also print.** `return` gives the value, and a function without one gives `null`. In
  `report() | grep x`, the next command gets the value, or what the function printed if there is none. If it did both,
  the printed text is shown as usual. The same goes for `$(report())`.
- **An arrow function** has an expression, a command or a block after its `=>`. A command gives what it prints, so
  `parallel(file => gzip $file)` works. Braces hold an object if they start like one (`{ name: ...`, `{}`), and
  otherwise a block.
- **`match`** compares with `==`, from top to bottom. A name fits any value and keeps it, as in Rust and Python. If no
  arm fits, nothing happens.
- **`for`** goes through a list, a range, or the lines of a text. It is the only loop.
- **Nothing is converted silently.** `"5" + 1` and `1kb > 5` are errors, `"1" == 1` is false, and conditions must be
  `true` or `false`.
- **`5 / 2` is 2.5 and `6 / 2` is the whole number 3.** Sizes and durations are never negative.
- **`not a == b` means `not (a == b)`**, as in Python. The original grammar binds `not` tighter.
- **`1..10` includes 10**, and a range that would count down is empty. So `1..count` does nothing when `count` is 0.
- **Calls** look for a function of the user first, and then for a built-in. `greet Ada` calls a function like a command.
  What comes from a `|` is the first argument of a user's function. `sort-by(size)` is the one place where a lone name
  means a field, unless it is a function.
- **As an argument**, a file from `ls` becomes its path, and a list becomes one argument per item. `null` is an error for
  a program, because the text "null" would be a bad surprise.
- **`env.NAME` is `null` when it isn't set.** Any other missing field is an error.

### Data

- **`Value`** (`src/value.rs`) is every piece of data. A table is a list of objects with the same keys, not a type of its
  own. A range is a value too, so `1..1000000000` doesn't fill the memory.
- **As text**, a size or a duration is written with its unit (`1.5kb`, where 1kb is 1024 bytes). In JSON, CSV and YAML
  it is a plain number, in bytes or milliseconds, because that is what other programs can read.
- **Tables are for people** (`src/table.rs`). Lists of objects, and single objects, are printed as a table: with borders
  in a terminal, and only aligned text in a file. Any other list prints one item per line.
- **`ls`** gives `name`, `path`, `type` (`file`, `dir` or `broken link`), `size` and `modified`. The `path` works from
  the current folder, like the paths that wildcards give. `modified` is text like `2026-12-24 18:30:00`, in local time,
  because sorting and comparing it as text already gives the right order.
- **Text has no types, so we guess** in `from csv`, `detect columns` and `parse`: `31` is a number, an empty cell is
  `null`, and what would lose something as a number stays text (`08001`, `+34600`).
- **`detect columns`** uses the positions of the names in the first line. `CONTAINER ID` is one column because nothing
  below it starts under `ID`. A row pushed out of place by a long value is split at its spaces instead.
- **`parse`** leaves out the lines that don't match its template, as logs mix several kinds of lines. Each field takes as
  little text as possible, and there is no way to write a literal `{`.
- **`sort`** goes from small to large, with `null` last, and `reverse` turns any list around. Values of different kinds
  can't be compared, which is an error.

### Data in pipelines

- Between two **programs**, the operating system connects the pipe. The shell never touches the data.
- Between two **built-ins**, a `Value` is passed in memory.
- From a **built-in to a program**, the value is written as text, one line per item. Objects are written as JSON, so
  `ls | jq .name` works.
- From a **program to a built-in**, the built-in receives the running stream and decides how to read it. List commands
  like `sort` and `first` see a list of lines (`src/builtins/input.rs`), and the converters see one text.

### Built-in commands

A built-in is one function in `src/builtins/`: it receives a `BuiltinCall` (arguments, input and the shell) and returns
a `Value` or an error message. Each file lists its own commands in `BUILTINS`, and `mod.rs` lists the files.
