//! Answers the questions the line editor (`rustyline`) asks while someone types.

use std::borrow::Cow;

use rustyline::completion::{Completer, Pair};
use rustyline::highlight::{CmdKind, Highlighter};
use rustyline::hint::HistoryHinter;
use rustyline::validate::{ValidationContext, ValidationResult, Validator};
use rustyline::{Context, Helper, Hinter};

use super::colors::{GRAY, paint};
use super::complete::complete;
use super::highlight::highlight;
use crate::env::Environment;
use crate::parser;

/// Each `impl` below is one feature of the editor. The two `derive`s write the
/// ones that need no code of ours.
#[derive(Helper, Hinter)]
pub struct LineHelper {
    environment: Environment,
    /// Suggests the end of the last line in the history that starts like this
    /// one. The right arrow key accepts it.
    #[rustyline(Hinter)]
    history_hinter: HistoryHinter,
}

impl LineHelper {
    pub fn new(environment: Environment) -> LineHelper {
        LineHelper {
            environment,
            history_hinter: HistoryHinter::new(),
        }
    }
}

/// Colors the line. A `Cow` is text that is either borrowed or, like here, new.
impl Highlighter for LineHelper {
    fn highlight<'line>(&self, line: &'line str, _cursor: usize) -> Cow<'line, str> {
        Cow::Owned(highlight(line, &self.environment))
    }

    fn highlight_hint<'hint>(&self, hint: &'hint str) -> Cow<'hint, str> {
        Cow::Owned(paint(hint, GRAY))
    }

    /// Whether the line needs new colors: after every change, but not when only
    /// the cursor moves.
    fn highlight_char(&self, _line: &str, _cursor: usize, change: CmdKind) -> bool {
        change != CmdKind::MoveCursor
    }
}

/// Decides what Tab offers.
impl Completer for LineHelper {
    type Candidate = Pair;

    fn complete(&self, line: &str, cursor: usize, _: &Context<'_>) -> rustyline::Result<(usize, Vec<Pair>)> {
        // What is after the cursor stays as it is.
        Ok(complete(&line[..cursor], &self.environment))
    }
}

/// Decides what Enter does. Unfinished code, like an open quote, continues on a
/// new line. Anything else runs.
impl Validator for LineHelper {
    fn validate(&self, context: &mut ValidationContext) -> rustyline::Result<ValidationResult> {
        match parser::parse(context.input()) {
            Err(error) if error.is_unfinished_code() => Ok(ValidationResult::Incomplete),
            _ => Ok(ValidationResult::Valid(None)),
        }
    }
}
