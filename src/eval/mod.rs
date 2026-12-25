//! Runs the syntax tree.
//!
//! A failing command is an error, like an exception: it stops the script (or the
//! rest of the line, at the prompt), unless it is inside a `try`. So
//! `cd build; rm -r *` never deletes the wrong files because the `cd` failed.
//!
//! | File             | Runs                                             |
//! |------------------|--------------------------------------------------|
//! | `statements.rs`  | `x = 5`, `if`, `for`, `match`, `fn`, `try`...    |
//! | `pipeline.rs`    | `ls | grep log > logs.txt` and `$(...)`          |
//! | `expressions.rs` | everything that gives a value                    |
//! | `calls.rs`       | `greet("Ada")`, `first(3)`, `server.kill()`      |
//! | `operators.rs`   | `1mb + 512kb`, `a == b`                          |
//! | `fields.rs`      | `file.size` and `files[0]`, to read or to change |

mod calls;
mod expressions;
pub mod fields;
mod operators;
mod pipeline;
mod statements;

use crate::ast::Program;
use crate::error::Result;
use crate::exec;
use crate::shell::Shell;

pub use calls::call_function;
pub use expressions::evaluate;
pub use fields::get_item;

/// Runs a whole script, or one line typed at the prompt.
pub fn run_program(program: &Program, shell: &mut Shell) -> Result<()> {
    exec::forget_interruption();
    statements::run_block(&program.statements, shell)?;
    Ok(())
}
