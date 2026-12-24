---
description: How fresh turns a line of input into running processes, explained for readers who do not know Rust.
---

# Architecture

This page follows one command from the moment you press ++enter++ to the moment its processes run:

```fresh
git log | grep fix
```

You do not need to know Rust to read it. If you have never seen how a shell or an interpreter works, this
is a small one to start with.

## The journey of a line

```mermaid
flowchart TD
    input["Your input: git log | grep fix"] --> lexer
    lexer["Lexer: splits text into tokens"] --> parser
    parser["Parser: builds a tree"] --> evaluator
    evaluator["Evaluator: walks the tree"] --> executor
    executor["Executor: starts processes"] --> git["git log"]
    executor --> grep["grep fix"]
    git -- "OS pipe" --> grep
    grep --> terminal["Your terminal"]
```

Each step has one job and hands its result to the next. This is the same shape as most language
interpreters, with one addition at the end: a shell has to start other programs.

### 1. The lexer finds the words

The lexer reads characters and groups them into tokens, the smallest pieces that mean something:

```text
word "git"   word "log"   pipe   word "grep"   word "fix"
```

It works in one of two modes. In command mode, `-la` or `./logs/app.log` is a single word. In expression
mode, `-` is subtraction and `/` is division. Only command mode exists today. The
[grammar reference](../reference/grammar.md) explains how the mode is chosen.

### 2. The parser builds a tree

The parser asks the lexer for one token at a time and works out the structure. Only the parser knows whether
it is reading a command or an expression, so it also tells the lexer which mode to use.

```text
Pipeline
├── command "git"   arguments: "log"
└── command "grep"  arguments: "fix"
```

This tree is called an abstract syntax tree, or AST. The later steps read the tree and never look at the
original text again. The parser is a *recursive-descent* parser: there is roughly one function for each
rule of the grammar, so you can read the two side by side.

### 3. The evaluator decides what to run

The evaluator walks the tree. For each command it expands `~` and wildcards such as `*.rs`, then checks
whether the name is a built-in command. `git` and `grep` are not, so they go to the executor.

Later phases add more work here: replacing `$branch` with its value, and running `if`, `for` and function
calls.

### 4. The executor starts the processes

The executor asks the operating system for a pipe: a channel with a write end and a read end. Then it:

1. starts `git log` with its output connected to the write end
2. starts `grep fix` with its input connected to the read end, and its output going to your terminal
3. closes its own copies of both ends, so that `grep` sees the end of the input when `git` finishes
4. waits for the processes, and reports an error if one of them failed

Both programs run at the same time, and the text goes from one to the other without passing through fresh.
If you press ++ctrl+c++, the running command stops and the shell keeps going.

A few commands cannot be separate programs. A process can only change its own working directory, so if `cd`
were a child process, it would change directory, exit, and leave the shell where it was. `cd` and `exit`
therefore run inside the shell. They are called built-ins. Others, such as `echo`, are built in so that they
can work with values instead of text.

## Source modules

Each file in [`src/`](https://github.com/daniprol/fresh/tree/main/src) has one job. This is the order in which
a line of code passes through them:

| File | What it is for |
| --- | --- |
| `main.rs` | Entry point: the prompt, a script file, or `-c` |
| `repl.rs` | The interactive prompt and its history |
| `lexer.rs` | Text to tokens |
| `parser.rs` | Tokens to a tree |
| `ast.rs` | The types that make up the tree |
| `eval.rs` | Walks the tree and runs it |
| `expand.rs` | `~` and wildcards |
| `builtins/` | The commands inside the shell, such as `cd` |
| `exec.rs` | External programs: starting, pipes, waiting, ++ctrl+c++ |
| `value.rs` | The data that goes through pipelines |
| `env.rs` | Environment variables |
| `error.rs` | Everything that can go wrong |

[`DESIGN.md`](https://github.com/daniprol/fresh/blob/main/DESIGN.md) records the detailed rules for people who
change the code.

## Values and pipeline data

!!! planned "Planned for phase 2"

    The types exist in the code, but most kinds of values have no syntax yet.

Every variable, expression result and table cell is a `Value`. It is one type with a fixed set of kinds:
null, booleans, integers, floats, sizes, durations, strings, bytes, lists, objects, ranges, functions and
process handles. If you use TypeScript, think of a union type. A table has no kind of its own. It is a list
of objects with the same keys. [Types and units](../reference/types-and-units.md) covers each kind.

External programs do not know about `Value`. They read and write bytes. So what travels through a pipeline
is one of two things:

```rust
enum PipelineData {
    // Typed data, already in memory.
    Value(Value),
    // The output of an external program, read piece by piece as it arrives.
    ByteStream(Box<dyn Read + Send>),
}
```

`Box<dyn Read + Send>` means "anything that bytes can be read from, and that can move between threads".

## Bridging built-in and external commands

!!! planned "Planned for phases 2 and 3"

    The commands that make the most of this, such as `detect columns`, are not available yet.

Each `|` joins two stages, and either one can be built-in or external. That gives four cases:

| From | To | What happens |
| --- | --- | --- |
| Built-in | Built-in | The `Value` is handed over in memory. Nothing is turned into text. |
| External | External | An OS pipe connects the two processes directly. |
| Built-in | External | The `Value` is turned into text and written to the program's input. |
| External | Built-in | The built-in receives a `ByteStream`. A converter reads it and produces a `Value`. |

This pipeline uses two of them:

```fresh
docker ps | detect columns | first(3)
```

`docker` is external, so `detect columns` receives its output as a stream of bytes and turns it into a
table. `first(3)` is built-in too, so it receives that table as it is.

The reasons behind these choices, and what they cost, are in [Design decisions](design-decisions.md).
