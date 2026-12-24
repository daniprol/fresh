# fresh

An ergonomic, user-friendly shell written in Rust. Commands work the way you know from bash, without its traps.

> **Early days.** The core shell works: you can move around, run programs and connect them with pipes. Variables,
> structured data (`ls | filter(f => f.size > 1mb)`), `if`/`for`/`fn` and redirections (`>`) come next.

## Quickstart

You need [Rust](https://rustup.rs) 1.95 or newer, on Linux or macOS.

```bash
git clone https://github.com/daniprol/fresh
cd fresh
cargo run --release
```

Then use it like any shell:

```bash
~/fresh ❯ ls -la | grep Cargo
~/fresh ❯ cd src
~/fresh/src ❯ echo "wildcards work too:" *.rs
~/fresh/src ❯ cd -
~/fresh ❯ exit
```

The prompt helps while you type:

- **Colors** tell you if a command exists (green) or not (red) before you run it.
- **Suggestions** from your history appear in gray. Press <kbd>→</kbd> to accept one.
- <kbd>Tab</kbd> completes commands and files.
- **Errors** point at the exact spot:

  ```text
  ~/fresh ❯ ls -la | gerp Cargo
    × command not found: gerp
     ╭────
   1 │ ls -la | gerp Cargo
     ·          ────
     ╰────
  ```

It also runs code and scripts:

```bash
fresh -c "git status"
fresh deploy.fresh
```

## What is different from bash

- **A failure stops the rest.** `cd build; rm -r *` deletes nothing if there is no `build` folder. You don't need
  `&&` or `set -e`.
- **A failure anywhere in a pipeline counts**, not only in the last command.
- **Errors say where they happened**, and a script with a syntax error doesn't run at all.
- **Quotes are simple.** `'text'` and `r"text"` are taken literally, and `"text"` understands escapes like `\n`.

fresh is not POSIX compatible, on purpose. Your existing scripts still run, because their first line (`#!/bin/bash`)
picks the program that runs them.

## Development

```bash
cargo test
uv tool install prek && prek install   # git hooks: format and check on commit, lint and test on push
```

The code is meant to be easy to read even if you have never used Rust. Start with the map at the top of
[`src/main.rs`](src/main.rs). [`DESIGN.md`](DESIGN.md) explains the design choices.

## License

[MIT](LICENSE)
