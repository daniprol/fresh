//! fresh: an ergonomic, user-friendly shell.
//!
//! What happens to a line of code, and where:
//!
//! | File            | Job                                                     |
//! |-----------------|---------------------------------------------------------|
//! | `main.rs`       | the command line: prompt, script or `-c`                |
//! | `repl/`         | the interactive prompt: colors, suggestions, completion |
//! | `lexer.rs`      | code to tokens                                          |
//! | `parser/`       | tokens to a syntax tree                                 |
//! | `ast.rs`        | the types of that tree                                  |
//! | `eval/`         | runs the tree                                           |
//! | `expand.rs`     | `~` and wildcards like `*.log`                          |
//! | `builtins/`     | the commands inside the shell, like `cd`                |
//! | `exec.rs`       | external programs: starting, pipes, waiting, Ctrl+C     |
//! | `background.rs` | `spawn { ... }`                                         |
//! | `streams.rs`    | where output goes: the terminal, a file or a variable   |
//! | `value.rs`      | the data that goes through pipelines                    |
//! | `shell.rs`      | what the shell remembers, like variables                |
//! | `table.rs`      | shows that data to people                               |
//! | `env.rs`        | environment variables                                   |
//! | `error.rs`      | everything that can go wrong                            |
//! | `report.rs`     | shows an error and its place in the code                |

mod ast;
mod background;
mod builtins;
mod env;
mod error;
mod eval;
mod exec;
mod expand;
mod lexer;
mod parser;
mod repl;
mod report;
mod shell;
mod streams;
mod table;
mod value;

use std::io::{IsTerminal, Read};
use std::path::PathBuf;

use clap::Parser;

use crate::error::{ErrorKind, system_reason};
use crate::shell::{STACK_SIZE, Shell};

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
    // Only a new thread can choose its stack size, so the whole shell runs in one.
    let shell = std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(|| run(command_line));
    // `join` fails if the thread crashed, which has already printed a message.
    let exit_code = shell.map(|thread| thread.join().unwrap_or(1));
    background::kill_all();
    std::process::exit(exit_code.expect("the system can start a thread"));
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
                eprintln!("fresh: can't read {name}: {}", system_reason(&error));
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
        Ok(exit_code) => exit_code,
        Err(error) => {
            eprintln!("fresh: {error}");
            1
        }
    }
}

/// Runs a script and returns its exit code. `name` says where the code comes from.
fn run_source(name: &str, source: &str, shell: &mut Shell) -> i32 {
    let result = parser::parse(source).and_then(|program| eval::run_program(&program, shell));
    match result {
        Ok(()) => 0,
        Err(error) => {
            if let ErrorKind::Exit(exit_code) = error.kind {
                return exit_code;
            }
            report::show_script_error(&error, name, source);
            error.exit_code()
        }
    }
}
