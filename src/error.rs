//! The one error type of fresh.
//!
//! Rust functions that can fail return `Result<T>`: either `Ok(value)` or
//! `Err(error)`. It plays the role of raising an exception in Python or
//! JavaScript. The `?` after a call means "if this failed, return the error to
//! my caller now".

use std::sync::Arc;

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
    /// The code that the span is about, when it isn't the code that is running:
    /// at the prompt, a function comes from an earlier line.
    pub source: Option<Arc<str>>,
}

/// The exit code of a program that Ctrl+C ended: 128 plus the number of the signal.
pub const INTERRUPTED_EXIT_CODE: i32 = 130;

/// Shorthand for "a value of type `T`, or a fresh [`Error`]".
pub type Result<T> = std::result::Result<T, Error>;

/// The same for functions that don't know which code they work for. Their caller
/// does, and adds the place with [`ErrorKind::at`].
pub type ResultWithoutPlace<T> = std::result::Result<T, ErrorKind>;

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

    /// The code stops where something is still missing, like a closing `)`.
    #[error("the code ends too early: expected {expected}")]
    UnexpectedEnd { expected: String },

    #[error("unexpected {found}: expected {expected}")]
    Unexpected { found: String, expected: String },

    #[error("unexpected `{0}`: text needs quotes, like \"{0}\"")]
    UnexpectedCharacter(char),

    #[error("unexpected `(`: to use it as text, put it in quotes. To call a function, write `(` right after its name")]
    ParenthesisInCommand,

    #[error("`{0}` is not a number: the units are b, kb, mb, gb for sizes, and ms, s, m, h for durations")]
    BadNumber(String),

    #[error("`{0}` is a word of the language, so it can't be a name")]
    ReservedWord(String),

    #[error(
        "expected a single value after `=`. Text needs quotes, and `x = $(command)` keeps the output of a command. \
         To set an environment variable, write `env.NAME = \"value\"`"
    )]
    CommandAfterEquals,

    #[error(
        "expected `{{` after the condition. To check if a command works, write `if $(command).code == 0 {{ ... }}`"
    )]
    CommandAsCondition,

    #[error("redirections go at the end of the pipeline, after the last command")]
    RedirectionBeforePipe,

    #[error("`return` only works inside a function")]
    ReturnOutsideFunction,

    #[error("there are two parameters called `{0}`")]
    RepeatedParameter(String),

    #[error("`{0}` needs a default value too, or a place before the parameters that have one")]
    ParameterAfterDefault(String),

    #[error("this can never run, because `{0}` already fits any value. Text needs quotes, like \"{0}\"")]
    UnreachableArm(String),

    #[error("the name of a field can't contain `${{...}}`")]
    CodeInFieldName,

    #[error("unknown escape `\\{0}`: write `\\\\{0}`, or use a raw string like r\"\\{0}\"")]
    UnknownEscape(char),

    /// Something people know from bash or other languages that fresh leaves out on purpose.
    #[error("`{syntax}` is not part of fresh: {advice}")]
    LeftOut { syntax: &'static str, advice: &'static str },

    // --- An expression could not be evaluated. ---
    #[error("there is no variable called `{0}`. Text needs quotes, like \"{0}\", and a command needs `$({0})`")]
    UnknownVariable(String),

    #[error("there is no function or built-in command called `{0}`")]
    UnknownFunction(String),

    #[error("write `env.NAME = \"value\"` to set an environment variable")]
    WrongEnvironmentTarget,

    // --- A command could not be started, or it failed. ---
    #[error("command not found: {0}")]
    CommandNotFound(String),

    #[error("`{0}` is a variable, not a command. To see it, write `${0}`")]
    VariableAsCommand(String),

    #[error("cannot run {name}: {reason}")]
    CannotRun { name: String, reason: String },

    /// A command ran and reported a failure through its exit code.
    #[error("{name} failed with exit code {exit_code}")]
    CommandFailed {
        name: String,
        exit_code: i32,
        /// What it wrote as errors. Only known inside `try` and `$(...)`.
        stderr: String,
    },

    #[error("interrupted")]
    Interrupted,

    /// Anything else, already explained in words, like `can't add text and a number`.
    #[error("{0}")]
    Message(String),

    /// `exit 3`. It isn't a mistake, but it has to leave every block and function
    /// in the same way as an error. `try` doesn't catch it.
    #[error("`exit {0}` ended the code")]
    Exit(i32),

    /// An error that already knows its place. A built-in like `filter` gives it
    /// when the function it calls fails, to point inside that function.
    #[error("{}", .0.kind)]
    Located(Box<Error>),
}

impl ErrorKind {
    /// Adds the place in the source code, which turns the kind into a full [`Error`].
    pub fn at(self, span: Span) -> Error {
        match self {
            ErrorKind::Located(error) => *error,
            kind => Error {
                kind,
                span,
                source: None,
            },
        }
    }
}

/// Lets `?` turn an [`Error`] into an [`ErrorKind`], for the built-ins that call functions.
impl From<Error> for ErrorKind {
    fn from(error: Error) -> ErrorKind {
        ErrorKind::Located(Box::new(error))
    }
}

impl Error {
    /// The exit code the shell reports for this error, following Unix habits:
    /// 2 for bad syntax, 126 for "cannot run it" and 127 for "not found".
    pub fn exit_code(&self) -> i32 {
        match &self.kind {
            ErrorKind::CommandFailed { exit_code, .. } | ErrorKind::Exit(exit_code) => *exit_code,
            ErrorKind::Interrupted => INTERRUPTED_EXIT_CODE,
            ErrorKind::CommandNotFound(_) | ErrorKind::VariableAsCommand(_) => 127,
            ErrorKind::CannotRun { .. } => 126,
            ErrorKind::Message(_) | ErrorKind::UnknownVariable(_) | ErrorKind::UnknownFunction(_) => 1,
            _ => 2,
        }
    }

    /// `true` when the code is fine so far but stops too early, like an open
    /// quote. The interactive shell then lets you go on typing on a new line.
    pub fn is_unfinished_code(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::UnclosedQuote(_)
                | ErrorKind::NothingAfterBackslash
                | ErrorKind::NothingAfterPipe
                | ErrorKind::UnexpectedEnd { .. }
        )
    }
}

/// Why the operating system refused something, without the code that Rust adds to
/// it: `No such file or directory`, not `No such file or directory (os error 2)`.
pub fn system_reason(error: &std::io::Error) -> String {
    let message = error.to_string();
    match message.split_once(" (os error") {
        Some((reason, _)) => reason.to_string(),
        None => message,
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
