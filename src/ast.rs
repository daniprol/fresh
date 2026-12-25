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
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Block,
}

/// The statements inside `{ ... }`.
pub type Block = Vec<Statement>;

/// One instruction.
///
/// An `enum` is exactly one of its variants, each with its own data.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Pipeline(Pipeline),
    /// `x = 5` or `users[0].name = "Ada"`
    Assignment {
        target: AssignmentTarget,
        value: Expression,
    },
    /// `if count > 10 { ... } else { ... }`
    If {
        condition: Expression,
        then: Block,
        /// Empty when there is no `else`. An `else if` is an `if` inside this block.
        otherwise: Block,
    },
    /// `for host in hosts { ... }`
    For {
        variable: String,
        items: Expression,
        body: Block,
    },
    /// `match extension { "jpg" | "png" => ..., _ => ... }`
    Match {
        value: Expression,
        arms: Vec<MatchArm>,
    },
    /// `fn deploy(target) { ... }`
    Function {
        name: String,
        definition: Arc<FunctionDefinition>,
    },
    /// `return total`, or `return` alone, which gives `null`.
    Return(Option<Expression>),
    /// `try { ... } catch (err) { ... }`
    Try {
        body: Block,
        /// The name between the parentheses, if there is one.
        error_name: Option<String>,
        handler: Block,
    },
    /// `with { DEBUG: "1" } { ... }`
    With {
        variables: Vec<(String, Expression)>,
        body: Block,
        /// Where the variables are, for errors about them.
        span: Span,
    },
}

/// `"jpg" | "png" => echo "Image"`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    /// The arm runs if any of them fits.
    pub patterns: Vec<Pattern>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// `"jpg"`, `5` or `null`: fits only that value.
    Value(Expression),
    /// `other`: fits any value, and keeps it in a variable with this name.
    Name(String),
    /// `_`: fits any value.
    Anything,
}

/// What is on the left of the `=`: a variable, or a place inside it.
///
/// `users[0].name` is the variable `users` with the steps `[0]` and `.name`.
#[derive(Debug, Clone, PartialEq)]
pub struct AssignmentTarget {
    pub variable: String,
    pub steps: Vec<Step>,
    pub span: Span,
}

/// One step into a value.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// `.name`
    Field(String),
    /// `[0]`
    Index(Expression),
}

/// Stages joined by `|`. A single command is a pipeline with one stage.
#[derive(Debug, Clone, PartialEq)]
pub struct Pipeline {
    pub stages: Vec<Stage>,
    pub redirections: Vec<Redirection>,
}

/// `> build.log`
#[derive(Debug, Clone, PartialEq)]
pub struct Redirection {
    pub kind: RedirectionKind,
    pub file: Word,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RedirectionKind {
    /// `> file`: write the output to a file, replacing what it had.
    Output,
    /// `>> file`: add the output to the end of a file.
    AppendOutput,
    /// `err> file`
    Errors,
    /// `all> file`: both the output and the errors.
    All,
    /// `< file`
    Input,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// `grep -i error`
    Command(Command),
    /// `filter(f => f.size > 1mb)`, or a value to start with: `$files` or `(1 + 2)`
    Expression(Expression),
}

/// A command and its arguments, like `git commit -m "First version"`.
#[derive(Debug, Clone, PartialEq)]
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
    /// `$(git branch --show-current)`
    CommandOutput(Box<Pipeline>),
    /// `spawn { npm run dev }`
    Spawn(Arc<Block>),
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
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDefinition {
    /// `None` for arrow functions.
    pub name: Option<String>,
    pub parameters: Vec<Parameter>,
    pub body: FunctionBody,
    /// The code this function comes from. At the prompt, every line is a separate
    /// piece of code, and an error has to show the one with the function.
    pub source: Arc<str>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FunctionBody {
    /// `file => file.size > 1mb`
    Expression(Expression),
    /// `file => rm $file`
    Command(Pipeline),
    /// `fn clean() { ... }` or `file => { ... }`
    Block(Block),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    /// The value after the `=` in `branch = "main"`.
    pub default: Option<Expression>,
}
