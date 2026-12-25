---
description: Build the fresh shell from source with Git and Rust 1.95 or newer.
---

# Install

There are no releases or packages yet, so you build fresh from source. It takes a few commands on Linux or macOS.

## Before you start

You need two things:

- [Git](https://git-scm.com/), to download the code.
- Rust 1.95 or newer. Install it from [rustup.rs](https://rustup.rs/), or run `rustup update` if you have it.
  On Linux, Rust also needs a C linker, which comes with a package such as `gcc` or `build-essential`.

Check that both are there:

```console
$ git --version
$ cargo --version
```

If either command is not found, install the missing tool and open a new terminal.

fresh compiles on Windows too, but it is only tested in full on Linux and macOS.

## Build and run

Download the code and build it:

```console
$ git clone https://github.com/daniprol/fresh.git
$ cd fresh
$ cargo build --release
```

The first build also downloads and compiles the libraries fresh depends on, so it is the slowest one.
When it finishes, start the shell:

```console
$ ./target/release/fresh
```

You are now inside fresh. Type `exit` to go back to the shell you came from.

## Put it on your PATH

To start fresh from any folder, install it with Cargo. Run this inside the cloned folder:

```console
$ cargo install --path . --locked
```

`--locked` builds with the exact versions of the libraries that fresh is tested with. Cargo puts the program in its own `bin` folder, which is `~/.cargo/bin` by default. The rustup
installer normally adds that folder to your `PATH`, so you can now type:

```console
$ fresh
```

You can also run code or a script without opening the prompt:

```console
$ fresh -c "git status"
$ fresh deploy.fresh
```

If your shell cannot find `fresh`, open a new terminal. If that does not help, check that
`~/.cargo/bin` is on your `PATH`.

## Keep your current login shell

!!! warning "Do not make fresh your login shell yet"

    Start fresh from the shell you already use.

There are three reasons:

- **Other programs rely on your login shell.** For example, `ssh host command` runs the command
  through the login shell on the remote machine. Many tools expect that shell to understand POSIX
  syntax, and fresh does not aim to.
- **Some habits don't work here.** There is no startup file, no `alias` and no `fg`. See
  [what is left out](../roadmap.md#left-out-for-now).
- **A bug could lock you out.** If your login shell fails to start, you may not be able to open a
  terminal to fix it. If fresh fails inside another shell, you are back at your old prompt.

## Update

Get the latest code and install it again, from the cloned folder:

```console
$ git pull
$ cargo install --path . --locked
```

If you run fresh from `target/release` instead, replace the second command with
`cargo build --release`.

## Uninstall

If you used `cargo install`, remove the program with:

```console
$ cargo uninstall fresh
```

Then delete the cloned folder. The command history is in `~/.fresh_history`, which you can delete too.

## Next step

Take the [five-minute tour](first-steps.md).
