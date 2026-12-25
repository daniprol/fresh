# fresh

[![CI](https://github.com/daniprol/fresh/actions/workflows/ci.yml/badge.svg)](https://github.com/daniprol/fresh/actions/workflows/ci.yml)

**A friendlier shell, written in Rust.** Commands and pipes work the way you know from Bash. Scripts read like Python or
JavaScript, tables are real data, and a failed command stops the rest.

**[Documentation](https://daniprol.github.io/fresh/)** · **[Five-minute tour](https://daniprol.github.io/fresh/getting-started/first-steps/)** · **[Quickstart](#quickstart)**

![A recording of the prompt: ls gives a table that is filtered by size, Tab completes a field of Cargo.toml, and a mistyped cd stops the rm after it](docs/images/demo.gif)

## Why another shell?

**You ask for what you want, by name.** `ls` gives a table, and a size is a size. These list the files over 1 MB,
smallest first:

```bash
ls | filter(f => f.size > 1mb) | sort-by(size)                         # fresh
find . -maxdepth 1 -type f -size +1M -printf '%s %f\n' | sort -n       # Bash
```

**Mistakes stop early.** In `cd build; rm -r *`, Bash still runs `rm` when there is no `build` folder. fresh doesn't.

**Your programs keep working.** `git`, `docker` and `grep` run as always. So do your Bash scripts, because their first
line (`#!/bin/bash`) picks the shell that runs them.

## Quickstart

You need Linux or macOS, [Git](https://git-scm.com) and [Rust](https://rustup.rs) 1.95 or newer.

```bash
git clone https://github.com/daniprol/fresh
cd fresh
cargo run --release
```

The first build takes a minute or two. Then you are in the shell, where all of these work:

```bash
git status                                                            # any program
ls -la | grep Cargo                                                   # pipes
ls src | sort-by(size) | last 3                                       # the three largest files
open Cargo.toml                                                       # also JSON, YAML and CSV
df | detect columns | first 3                                         # the text of a program, as a table
git log "--format=%an: %s" | parse "{author}: {title}" | first 3      # or with a template
ls | to json                                                          # and back to text
exit
```

Commands turn green while you type if they exist, <kbd>Tab</kbd> completes, and <kbd>→</kbd> accepts the gray suggestion
from your history.

To start it from anywhere with `fresh`, run `cargo install --path . --locked`. Keep your current login shell, though:
fresh is young.

## Scripts

Save this as `deploy.fresh`, and run it with `fresh deploy.fresh`:

```bash
fn deploy(host, folder = "/var/www") {
    try {
        rsync -a dist/ "${host}:${folder}"
        echo "${host} is up to date"
    } catch (err) {
        echo "${host} failed with code ${err.code}"
        exit 1
    }
}

branch = $(git branch --show-current)          # the output of a command
if branch != "main" {
    echo "Switch to main first, this is ${branch}"
    exit 1
}

npm run build > build.log                      # stops here if the build fails
for host in ["web-1", "web-2"] {
    deploy $host
}
```

[`examples/`](examples) has two complete scripts. Work can also run at the same time:

```bash
server = spawn { npm run dev }                             # in the background
ls *.png | parallel(f => convert $f "${f.stem}.webp")      # on every core
server.kill()
```

## Coming from Bash

| Bash | fresh |
| --- | --- |
| `name="Ada"` | `name = "Ada"` |
| `rm "$file"` | `rm $file`, which is safe with spaces |
| `export PORT=3000` | `env.PORT = 3000` |
| `build && deploy` | `build; deploy` |
| `npm test > all.log 2>&1` | `npm test all> all.log` |
| `if [[ $count -gt 10 ]]; then ... fi` | `if count > 10 { ... }` |

fresh is not POSIX compatible, on purpose. The [cheat sheet](https://daniprol.github.io/fresh/getting-started/coming-from-bash/)
has the rest, and the [design decisions](https://daniprol.github.io/fresh/internals/design-decisions/) explain what each
choice costs.

## How it works

```text
code ──lexer──▶ tokens ──parser──▶ syntax tree ──evaluator──▶ built-in commands
                                                         └──▶ external programs
```

- **Written to be read**, also if you have never used Rust. Start with the map at the top of [`src/main.rs`](src/main.rs).
- **Two kinds of pipes.** Built-in commands hand each other values in memory. Programs are connected by the operating
  system, so a 10 GB log never fills the memory of the shell.
- **Tested from the outside.** Besides the unit tests, there are tests that run scripts through the real program and
  type into a real prompt. Another one checks the syntax of every example in the docs.

The [architecture page](https://daniprol.github.io/fresh/internals/architecture/) follows one command from the key press
to the running programs, and [`DESIGN.md`](DESIGN.md) lists the detailed rules.

## Development

```bash
cargo test
uv tool install prek && prek install    # checks on every commit and push
uvx zensical serve                      # preview the docs
```

## License

[MIT](LICENSE)
