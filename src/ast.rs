//! The syntax tree: what the parser understood, before anything runs.
//!
//! `ls | filter(f => f.size > 1mb)` becomes:
//!
//! ```text
//! Pipeline
//! ├── Command: ls
//! └── Call: filter
//!     └── Function: f
//!         └── Binary: >
//!             ├── Field: f, size
//!             └── Literal: 1mb
//! ```
//!
//! A `Box<Expression>` below is simply an expression inside another one. Rust
//! needs the box to know how much memory the outer one takes.

use std::sync::Arc;

use crate::error::Span;
use crate::value::Value;

/// A whole script, or one line typed at the prompt.
#[derive(Debug, PartialEq)]
pub struct Program {
    pub statements: Vec<Statement>,
}

/// One instruction.
///
/// An `enum` is exactly one of its variants, each with its own data.
#[derive(Debug, PartialEq)]
pub enum Statement {
    Pipeline(Pipeline),
    /// `x = 5` or `users[0].name = "Ada"`
    Assignment {
        target: AssignmentTarget,
        value: Expression,
    },
}

/// What is on the left of the `=`: a variable, or a place inside it.
///
/// `users[0].name` is the variable `users` with the steps `[0]` and `.name`.
#[derive(Debug, PartialEq)]
pub struct AssignmentTarget {
    pub variable: String,
    pub steps: Vec<Step>,
    pub span: Span,
}

/// One step into a value.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// `.name`
    Field(String),
    /// `[0]`
    Index(Expression),
}

/// Stages joined by `|`. A single command is a pipeline with one stage.
#[derive(Debug, PartialEq)]
pub struct Pipeline {
    pub stages: Vec<Stage>,
}

#[derive(Debug, PartialEq)]
pub enum Stage {
    /// `grep -i error`
    Command(Command),
    /// `filter(f => f.size > 1mb)`, or a value to start with: `$files` or `(1 + 2)`
    Expression(Expression),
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
    /// The word without its quotes, before `~` and wildcards are expanded, or
    /// `None` when it depends on a variable.
    pub fn text(&self) -> Option<String> {
        let mut text = String::new();
        for part in &self.parts {
            match part {
                WordPart::Bare(part) | WordPart::Quoted(part) => text.push_str(part),
                WordPart::Expression(_) => return None,
            }
        }
        Some(text)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WordPart {
    /// Text typed without quotes, where `~` and wildcards like `*` have a meaning.
    Bare(String),
    /// Text from quotes or after a `\`, always taken literally.
    Quoted(String),
    /// `$name`, `${1 + 2}` or `"Hello ${name}"`
    Expression(Expression),
}

/// Code that gives a value.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    /// `5`, `1.5mb`, `"text"`, `true` or `null`
    Literal(Value),
    /// `"Hello ${name}"`
    Text(Vec<TextPart>),
    /// `name`
    Variable(String),
    /// `[1, 2, 3]`
    List(Vec<Expression>),
    /// `{name: "Ada", age: 36}`
    Object(Vec<(String, Expression)>),
    /// `-size` or `not ready`
    Unary {
        operator: UnaryOperator,
        operand: Box<Expression>,
    },
    /// `1 + 2`
    Binary {
        operator: BinaryOperator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    /// `file.size`
    Field { target: Box<Expression>, name: String },
    /// `files[0]`
    Index {
        target: Box<Expression>,
        index: Box<Expression>,
    },
    /// `greet("Ada")`
    Call {
        function: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// `file => file.size > 1mb`
    Function(Arc<FunctionDefinition>),
}

/// A piece of `"Hello ${name}"`.
#[derive(Debug, Clone, PartialEq)]
pub enum TextPart {
    Literal(String),
    Expression(Expression),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnaryOperator {
    Not,
    Negate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryOperator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Range,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

/// A function as written in the code.
#[derive(Debug, PartialEq)]
pub struct FunctionDefinition {
    pub parameters: Vec<Parameter>,
    pub body: Expression,
}

#[derive(Debug, PartialEq)]
pub struct Parameter {
    pub name: String,
}
