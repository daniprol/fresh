//! The commands that are part of the shell itself, not separate programs.
//!
//! | File           | Commands                               |
//! |----------------|----------------------------------------|
//! | `core.rs`      | `cd`, `echo`, `exit`, `sleep`          |
//! | `files.rs`     | `ls`, `open`                           |
//! | `formats.rs`   | `from json`, `to json`...              |
//! | `functions.rs` | `filter`, `map`, `sort-by`, `parallel` |
//! | `lists.rs`     | `sort`, `reverse`, `first`, `last`     |
//! | `text.rs`      | `detect columns`, `parse`              |
//!
//! To add one, write its function in the file it belongs to and add it to the
//! `BUILTINS` list at the top of that file. A new file also goes in [`GROUPS`].
//! `input.rs` helps them read what the previous stage gives.

mod core;
mod files;
pub mod formats;
mod functions;
pub mod input;
mod lists;
mod text;

use crate::error::ErrorKind;
use crate::shell::Shell;
use crate::value::{PipelineData, Value};

/// A built-in command.
pub struct Builtin {
    pub name: &'static str,
    /// The function that does the work.
    pub run: fn(BuiltinCall) -> BuiltinResult,
    /// `true` when Unix has a program with the same name. That program runs
    /// instead when the first argument is a flag: `echo -n hi` works as people
    /// know it, and the built-in doesn't have to copy every flag.
    pub has_unix_twin: bool,
}

/// What a built-in command receives. A struct, so that adding something to it
/// doesn't change every command.
pub struct BuiltinCall<'shell> {
    pub arguments: Vec<Value>,
    /// What the previous stage of the pipeline gives, or `None` for the first stage.
    pub input: Option<PipelineData>,
    /// The running shell. `&mut` means "may be modified": `cd` changes its
    /// environment variables, and `filter` calls a function with it.
    pub shell: &'shell mut Shell,
}

/// The value a built-in gives to the next stage, or what went wrong. The place
/// in the source code is added by the caller.
pub type BuiltinResult = std::result::Result<Value, ErrorKind>;

/// The built-ins of each file.
const GROUPS: &[&[Builtin]] = &[
    core::BUILTINS,
    files::BUILTINS,
    formats::BUILTINS,
    functions::BUILTINS,
    lists::BUILTINS,
    text::BUILTINS,
];

/// The name of every built-in command.
pub fn names() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().copied().flatten().map(|builtin| builtin.name)
}

/// The built-in that should run this command, or `None` if it is an external program.
pub fn find(name: &str, arguments: &[Value]) -> Option<&'static Builtin> {
    let builtin = GROUPS.iter().copied().flatten().find(|builtin| builtin.name == name)?;
    let first_is_flag = matches!(arguments.first(), Some(Value::String(text)) if text.starts_with('-'));
    if builtin.has_unix_twin && first_is_flag {
        return None;
    }
    Some(builtin)
}

/// Each argument as text.
fn texts(arguments: &[Value]) -> Vec<String> {
    arguments.iter().map(Value::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flag_picks_the_unix_program() {
        let find_with =
            |name, argument: &str| find(name, &[Value::String(argument.to_string())]).map(|builtin| builtin.name);
        assert_eq!(find_with("echo", "hi"), Some("echo"));
        assert_eq!(find_with("echo", "-n"), None);
        assert_eq!(find_with("cd", "-"), Some("cd"));
        assert_eq!(find_with("git", "status"), None);
    }
}
