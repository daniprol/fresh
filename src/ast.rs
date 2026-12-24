//! The syntax tree: what the parser understood, before anything runs.
//!
//! `ls -la | grep "my file"` becomes:
//!
//! ```text
//! Pipeline
//! ├── Command: ls, -la
//! └── Command: grep, "my file"
//! ```

use crate::error::Span;

/// A whole script, or one line typed at the prompt.
#[derive(Debug, PartialEq)]
pub struct Program {
    pub statements: Vec<Statement>,
}

/// One instruction.
///
/// An `enum` is exactly one of its variants. There is a single one today;
/// `if`, `for`, `fn`, assignments and the rest of the language join it later.
#[derive(Debug, PartialEq)]
pub enum Statement {
    Pipeline(Pipeline),
}

/// Commands joined by `|`. A single command is a pipeline with one stage.
#[derive(Debug, PartialEq)]
pub struct Pipeline {
    pub stages: Vec<Command>,
}

/// A command and its arguments, like `git commit -m "First version"`.
#[derive(Debug, PartialEq)]
pub struct Command {
    pub name: Word,
    pub arguments: Vec<Word>,
    /// Where the whole command is in the source code.
    pub span: Span,
}

/// One word of a command. Its parts are glued together when it runs:
/// `--name="my file"` is the bare part `--name=` and the quoted part `my file`.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub parts: Vec<WordPart>,
    pub span: Span,
}

impl Word {
    /// The word without its quotes, before `~` and wildcards are expanded.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for part in &self.parts {
            match part {
                WordPart::Bare(part) | WordPart::Quoted(part) => text.push_str(part),
            }
        }
        text
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WordPart {
    /// Text typed without quotes, where `~` and wildcards like `*` have a meaning.
    Bare(String),
    /// Text from quotes or after a `\`, always taken literally.
    Quoted(String),
}
