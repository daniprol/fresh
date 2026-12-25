# fresh

An ergonomic, user-friendly shell written in Rust. Commands work the way you know from bash, without its traps.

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
- <kbd>Tab</kbd> completes commands, files, variables and the fields of an object.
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

## Structured data

`ls` and `open` give data, not text. It shows as a table:

```text
~/fresh ❯ ls src/builtins | first 3
╭────────────┬─────────────────────────┬──────┬───────┬─────────────────────╮
│ name       │ path                    │ type │ size  │ modified            │
├────────────┼─────────────────────────┼──────┼───────┼─────────────────────┤
│ core.rs    │ src/builtins/core.rs    │ file │ 5.1kb │ 2026-12-24 18:30:00 │
│ files.rs   │ src/builtins/files.rs   │ file │ 4.8kb │ 2026-12-24 18:30:00 │
│ formats.rs │ src/builtins/formats.rs │ file │  12kb │ 2026-12-24 18:30:00 │
╰────────────┴─────────────────────────┴──────┴───────┴─────────────────────╯
```

Ask for what you want, with functions like the ones in JavaScript:

```bash
ls | filter(f => f.size > 1mb) | sort-by(size) | map(f => f.name)

limit = 500kb
large = f => f.size > limit
ls src | filter(large) | first(3)
```

The output of any program can become data too:

```bash
open Cargo.toml                                    # also JSON, YAML and CSV
docker ps | detect columns                         # text in columns
cat /etc/passwd | parse "{user}:{_}:{uid}:{rest}"  # a template for each line
curl -s https://api.github.com/repos/daniprol/fresh | from json
ps aux | detect columns | last 5 | to json         # or csv, yaml
```

With a flag, `ls -la` and `sort -n` are the Unix programs you know.

## Scripts

It reads like Python or JavaScript, and runs commands like a shell:

```bash
fn deploy(target, branch = "main") {
    try {
        git checkout $branch
        npm run build > build.log
        rsync -a dist/ "${target}:/var/www"
    } catch (err) {
        echo "${target} failed with code ${err.code}: ${err.stderr}"
        exit 1
    }
}

for host in ["web-1", "web-2"] {
    deploy $host
}

branch = $(git branch --show-current)       # the output of a command
server = spawn { npm run dev }              # in the background
ls *.png | parallel(f => convert $f "${f.stem}.webp")   # on every core
server.kill()
```

The [guide](https://daniprol.github.io/fresh/guide/control-flow/) explains each part.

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
