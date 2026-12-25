# Notes for contributors and coding agents

fresh is an ergonomic, intentionally non-POSIX shell. Read this and
[`DESIGN.md`](DESIGN.md) before changing how the language behaves.

## The main rule: anyone can read this code

Many readers know Python or TypeScript and have never used Rust. They should
feel at home.

- **Plain names, no abbreviations**: `arguments`, `environment`, `exit_code`,
  not `args`, `env`, `rc`. The same thing has the same name everywhere.
- **Straight-line code.** Prefer a `for` loop, an `if` or a `match` to clever
  generics, macros or long iterator chains.
- **No abstractions for later.** Build what is needed now.
- **Comments explain why, not what.** Explain a Rust feature briefly where a
  Python or TypeScript developer would be surprised by it.
- Every file starts with a `//!` comment that says what it does. One job per
  file. The map of files is at the top of `src/main.rs`: keep it up to date.
- **Error messages help.** Say what is wrong in plain words and, when it isn't
  obvious, what to do instead.

## Workflow

- `cargo test` runs everything. `prek install` sets up the git hooks
  (`prek.toml`), and CI runs the same ones.
- Unit tests live at the end of the file they test. `tests/commands.rs`
  and `tests/language.rs` run code through the real program, and
  `tests/interactive.rs` types into a real prompt.
- The scripts in `examples/` are tests too: `tests/commands.rs` runs them.
- A change in behavior comes with a test, and with an update of the README or
  the docs when users can notice it.
