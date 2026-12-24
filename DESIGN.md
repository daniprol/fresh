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

- **Two modes.** `a-b` is one word in a command, and a subtraction in an expression. Only the parser knows which one it
  is reading, so the lexer never splits the code up front. The parser asks for the next token in the mode it needs, and
  peeking rewinds the lexer instead of storing a token. Expression mode will be a second method,
  `next_expression_token`.
- **Statements end** at a newline or a `;`. A line continues after a final `|` or `\`, and inside open quotes.
- **Comments** start with `#` or `//` at the start of a word. `issue#12` and `http://...` are ordinary words.
- **In a command, everything is text unless marked.** A word may contain any character except spaces and
  `| ; " ' $ ( ) { } < >`, and quotes or a `\` protect those too. Parts written together form one word:
  `--name="my file".txt`.
- **`$` marks a variable in a command**, also for the environment: `echo $env.HOME`. In `echo env.HOME`, `env.HOME` is
  text, like the file name `main.rs`.
- **Braces without spaces are text**, because programs use them: `stash@{0}`, `find . -exec rm {} +`. A block needs
  spaces inside its braces: `{ ls }`.
- **Not built yet means an error**, never text passed to a program by accident.

### Running commands

- **A failing command is an error**, like an exception. It stops the script, or the rest of the line at the prompt, and
  `try`/`catch` will catch it. There is no `&&` or `||`.
- **Any stage can fail a pipeline.** The one exception is a program that was cut short because the next one stopped
  reading, like `yes` in `yes | head -1`.
- **Built-ins win over programs with the same name, except when the first argument is a flag.** `echo hi` is built in
  and `echo -n hi` is the Unix program. `ls -la`, `sort -n`, `sleep --help` and the `open -a` of macOS follow the same
  rule (`has_unix_twin` in `src/builtins/mod.rs`).
- **Wildcards** skip hidden files. A pattern that matches nothing is passed on as typed, because URLs contain `?`.
- **Environment variables** live in the shell's own `Environment`, which every program receives. Changing the variables
  of the process itself is unsafe in Rust while other threads run, and a copy also makes `with { ... }` simple: change
  it, run the block, and put the old one back.
- **Ctrl+C** ends the running programs, never the shell. The commands then count as failed (code 130), which stops a
  script. Loops, when they exist, will also have to stop when no program is running.

### Showing errors

- **In a terminal**, an error underlines its place in the code. **Anywhere else**, like a log, it is one line that is easy
  to search: `deploy.fresh:3:1: command not found: gti`.
- **At the prompt, a program that fails gets a single line without the code.** It has usually explained itself, and
  `grep` also "fails" when it finds nothing.

### The prompt

- **Nothing is remembered between key presses.** Colors and completion look at the disk each time, so a program that was
  just installed is known at once.
- **The prompt reads code with the shell's own lexer**, so colors never disagree with what will run.

### Data

- **`Value`** (`src/value.rs`) is every piece of data. A table is a list of objects with the same keys, not a type of its
  own. The language will add ranges, functions and process handles as new variants.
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

A built-in is one function in `src/builtins/`: it receives a `BuiltinCall` (arguments, input and environment) and returns
a `Value` or an error message. Each file lists its own commands in `BUILTINS`, and `mod.rs` lists the files.

## Open questions

The original specification leaves these open, or its grammar and examples disagree. Each has a suggested answer, to be
confirmed by the change that builds it.

| Question | Suggestion |
|---|---|
| `sort-by(size)`: names have no `-` in the grammar, and `size` looks like a variable | Allow `-` in the name of a command call. `sort-by` alone reads a lone name as a field |
| `server.kill()` doesn't match "a name followed by `(`" | Also accept a chain of names before the `(` |
| `$(cmd)` has `.code`, but a failing command is an error | Inside `$(...)`, a failure is stored in `.code` instead |
| `convert $img`, where `img` is a file object from `ls` | A file object becomes its `path` when used as an argument |
| Does `1..10` include 10? | Yes, as people read it |
| Is a name in a `match` pattern compared, or does it catch any value? | It catches any value, as in Rust and Python |
| `err.stderr` in a `catch`, when errors normally go straight to the terminal | Inside `try`, copy them while still showing them |
