//! fresh: an ergonomic, user-friendly shell.
//!
//! What happens to a line of code, and where:
//!
//! | File         | Job                                                       |
//! |--------------|-----------------------------------------------------------|
//! | `main.rs`    | the command line: prompt, script or `-c`                  |
//! | `repl.rs`    | the interactive prompt                                    |
//! | `lexer.rs`   | code to tokens                                            |
//! | `parser.rs`  | tokens to a syntax tree                                   |
//! | `ast.rs`     | the types of that tree                                    |
//! | `eval.rs`    | runs the tree                                             |
//! | `expand.rs`  | `~` and wildcards like `*.log`                            |
//! | `builtins/`  | the commands inside the shell, like `cd`                  |
//! | `exec.rs`    | external programs: starting, pipes, waiting, Ctrl+C       |
//! | `value.rs`   | the data that goes through pipelines                      |
//! | `shell.rs`   | what the shell remembers, like variables                  |
//! | `env.rs`     | environment variables                                     |
//! | `error.rs`   | everything that can go wrong                              |

mod ast;
mod builtins;
mod env;
mod error;
mod eval;
mod exec;
mod expand;
mod lexer;
mod parser;
mod repl;
mod shell;
mod value;

use std::io::{IsTerminal, Read};
use std::path::PathBuf;

use clap::Parser;

use crate::error::line_and_column;
use crate::shell::Shell;

/// An ergonomic, user-friendly shell.
///
/// Without arguments, it starts the interactive prompt.
// `clap` reads this struct to parse the arguments and to write `--help`, like
// Python's `argparse` or `typer`.
#[derive(Parser)]
#[command(name = "fresh", version)]
struct CommandLine {
    /// Run this code and exit.
    #[arg(short = 'c', value_name = "CODE", conflicts_with = "script")]
    code: Option<String>,

    /// Run this script and exit.
    script: Option<PathBuf>,
}

fn main() {
    let command_line = CommandLine::parse();
    std::process::exit(run(command_line));
}

/// Does what the command line asks and returns the exit code.
fn run(command_line: CommandLine) -> i32 {
    let mut shell = Shell::new();
    exec::survive_ctrl_c();

    if let Some(code) = command_line.code {
        return run_source("-c", &code, &mut shell);
    }
    if let Some(path) = command_line.script {
        let name = path.display().to_string();
        return match std::fs::read_to_string(&path) {
            Ok(source) => run_source(&name, &source, &mut shell),
            Err(error) => {
                eprintln!("fresh: can't read {name}: {error}");
                127
            }
        };
    }
    if !std::io::stdin().is_terminal() {
        // Code from a pipe: `echo "git status" | fresh`.
        let mut source = String::new();
        if let Err(error) = std::io::stdin().read_to_string(&mut source) {
            eprintln!("fresh: can't read the code: {error}");
            return 1;
        }
        return run_source("stdin", &source, &mut shell);
    }

    match repl::run(&mut shell) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("fresh: {error}");
            1
        }
    }
}

/// Runs a script and returns its exit code. An error is shown with its place:
/// `deploy.fresh:3:1: command not found: gti`.
fn run_source(name: &str, source: &str, shell: &mut Shell) -> i32 {
    let result = parser::parse(source).and_then(|program| eval::run_program(&program, shell));
    match result {
        Ok(()) => 0,
        Err(error) => {
            let (line, column) = line_and_column(source, error.span.start);
            eprintln!("{name}:{line}:{column}: {}", error.kind);
            error.exit_code()
        }
    }
}
