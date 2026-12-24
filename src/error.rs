//! The one error type of fresh.
//!
//! Rust functions that can fail return `Result<T>`: either `Ok(value)` or
//! `Err(error)`. It plays the role of raising an exception in Python or
//! JavaScript. The `?` after a call means "if this failed, return the error to
//! my caller now".

/// A piece of the source code: the bytes from `start` up to (not including) `end`.
///
/// Tokens and commands carry one, so an error can say where it happened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Something that went wrong, and where.
#[derive(Debug, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    pub span: Span,
}

/// Shorthand for "a value of type `T`, or a fresh [`Error`]".
pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong.
///
/// `#[error("...")]` (from the `thiserror` crate) writes the message shown to
/// users, like `__str__` on a Python exception.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum ErrorKind {
    // --- The code could not be understood. ---
    #[error("this text is missing its closing {0}")]
    UnclosedQuote(char),

    #[error("the line ends with `\\`, but nothing follows it")]
    NothingAfterBackslash,

    #[error("expected a command after `|`")]
    NothingAfterPipe,

    #[error("expected a command before `|`")]
    NothingBeforePipe,

    #[error("unknown escape `\\{0}`: write `\\\\{0}`, or use a raw string like r\"\\{0}\"")]
    UnknownEscape(char),

    /// An operator people know from bash that fresh leaves out on purpose.
    #[error("`{operator}` is not part of fresh: {advice}")]
    BashOnly {
        operator: &'static str,
        advice: &'static str,
    },

    /// Part of the language design, but not built yet.
    #[error("{0} not supported yet")]
    NotSupportedYet(&'static str),

    // --- A command could not be started, or it failed. ---
    #[error("command not found: {0}")]
    CommandNotFound(String),

    #[error("cannot run {name}: {reason}")]
    CannotRun { name: String, reason: String },

    /// A command ran and reported a failure through its exit code.
    #[error("{name} failed with exit code {exit_code}")]
    CommandFailed { name: String, exit_code: i32 },

    /// A built-in command failed, with its own message.
    #[error("{0}")]
    Builtin(String),
}

impl ErrorKind {
    /// Adds the place in the source code, which turns the kind into a full [`Error`].
    pub fn at(self, span: Span) -> Error {
        Error { kind: self, span }
    }
}

impl Error {
    /// The exit code the shell reports for this error, following Unix habits:
    /// 2 for bad syntax, 126 for "cannot run it" and 127 for "not found".
    pub fn exit_code(&self) -> i32 {
        match &self.kind {
            ErrorKind::CommandFailed { exit_code, .. } => *exit_code,
            ErrorKind::CommandNotFound(_) => 127,
            ErrorKind::CannotRun { .. } => 126,
            ErrorKind::Builtin(_) => 1,
            _ => 2,
        }
    }

    /// `true` when the code is fine so far but stops too early, like an open
    /// quote. The interactive shell then lets you go on typing on a new line.
    pub fn is_unfinished_code(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::UnclosedQuote(_) | ErrorKind::NothingAfterBackslash | ErrorKind::NothingAfterPipe
        )
    }
}

/// Turns a byte position into the line and column people see in an editor (both start at 1).
pub fn line_and_column(source: &str, position: usize) -> (usize, usize) {
    let before = &source[..position];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_line_and_column() {
        let source = "cd src\necho é x";
        assert_eq!(line_and_column(source, 0), (1, 1));
        assert_eq!(line_and_column(source, source.find("echo").unwrap()), (2, 1));
        // `é` takes two bytes but counts as one column.
        assert_eq!(line_and_column(source, source.find('x').unwrap()), (2, 8));
    }
}
