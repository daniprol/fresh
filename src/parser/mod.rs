//! Turns source code into a syntax tree (see `ast.rs`).
//!
//! It is a "recursive descent" parser: one method per piece of the language,
//! each calling the methods of the smaller pieces inside it.
//!
//! | File             | Reads                                          |
//! |------------------|------------------------------------------------|
//! | `mod.rs`         | statements, and the helpers all files use      |
//! | `commands.rs`    | pipelines, commands and their words            |
//! | `expressions.rs` | `a + b`, `[1, 2]`, `"Hello ${name}"`, `x => x` |
//! | `typing.rs`      | what the prompt asks while someone types       |

mod commands;
mod expressions;
mod typing;

use crate::ast::{AssignmentTarget, Program, Statement, Step};
use crate::error::{Error, ErrorKind, Result, Span};
use crate::lexer::{Lexer, Token, TokenKind};

pub use typing::{Highlight, TypedWord, highlight, last_word};

/// Words that belong to the language, so they can't be the name of a variable.
const RESERVED_WORDS: &[&str] = &[
    "if", "else", "for", "in", "fn", "return", "match", "try", "catch", "with", "spawn", "and", "or", "not", "true",
    "false", "null", "env",
];

/// Parses a whole script, or one line typed at the prompt.
pub fn parse(source: &str) -> Result<Program> {
    Parser::new(source).parse_program()
}

struct Parser<'source> {
    lexer: Lexer<'source>,
    /// Whether we are inside the `(...)`, `[...]` or `{...}` of an expression.
    /// A newline means nothing there. Elsewhere it ends the statement.
    inside_brackets: bool,
    /// What each piece of the code read so far is.
    highlights: Vec<(Span, Highlight)>,
    /// The last word of a command that was read.
    last_word: Option<TypedWord>,
}

impl<'source> Parser<'source> {
    fn new(source: &'source str) -> Parser<'source> {
        Parser {
            lexer: Lexer::new(source),
            inside_brackets: false,
            highlights: Vec::new(),
            last_word: None,
        }
    }

    // --- Statements ---

    fn parse_program(&mut self) -> Result<Program> {
        let mut statements = Vec::new();
        loop {
            let token = self.peek_command_token()?;
            match token.kind {
                TokenKind::EndOfCode => return Ok(Program { statements }),
                TokenKind::Newline | TokenKind::Symbol(";") => {
                    self.lexer.next_command_token()?;
                }
                _ => {
                    statements.push(self.parse_statement()?);
                    self.expect_end_of_statement()?;
                }
            }
        }
    }

    fn parse_statement(&mut self) -> Result<Statement> {
        let code = self.lexer.upcoming_code()?;
        if let Some((construct, length)) = statement_not_supported_yet(code) {
            let start = self.lexer.position();
            let span = Span {
                start,
                end: start + length,
            };
            return Err(ErrorKind::NotSupportedYet(construct).at(span));
        }
        if let Some(assignment) = self.parse_assignment()? {
            return Ok(assignment);
        }
        Ok(Statement::Pipeline(self.parse_pipeline()?))
    }

    /// `x = 5`, or `None` when the code is something else.
    ///
    /// `x = 5` and the command `x 5` start in the same way. So this reads the
    /// left side first, and goes back to the start if no `=` follows it.
    fn parse_assignment(&mut self) -> Result<Option<Statement>> {
        let start = self.lexer.position();
        let highlight_count = self.highlights.len();

        let target = self.parse_assignment_target();
        let is_assignment = target.is_ok() && self.peek_token().is_ok_and(|token| token.is("="));
        if !is_assignment {
            self.lexer.go_back_to(start);
            self.highlights.truncate(highlight_count);
            return Ok(None);
        }

        let target = target?;
        if RESERVED_WORDS.contains(&target.variable.as_str()) && target.variable != "env" {
            return Err(ErrorKind::ReservedWord(target.variable).at(target.span));
        }
        self.expect("=")?;
        self.skip_newlines()?;
        let value = self.parse_expression()?;

        // `x = git status` is a common slip, and so is bash's `DEBUG=1 npm start`.
        let next = self.peek_token()?;
        if !ends_statement(&next) {
            return Err(ErrorKind::CommandAfterEquals.at(next.span));
        }
        Ok(Some(Statement::Assignment { target, value }))
    }

    /// `users[0].name`
    fn parse_assignment_target(&mut self) -> Result<AssignmentTarget> {
        let (variable, mut span) = self.expect_name("a variable")?;
        self.add_highlight(span, Highlight::Variable);
        let mut steps = Vec::new();
        loop {
            if self.accept(".")? {
                let (name, name_span) = self.expect_name("the name of a field")?;
                self.add_highlight(name_span, Highlight::Field);
                steps.push(Step::Field(name));
            } else if self.next_is_attached("[") {
                steps.push(Step::Index(self.parse_index()?));
            } else {
                break;
            }
            span.end = self.lexer.position();
        }
        Ok(AssignmentTarget { variable, steps, span })
    }

    fn expect_end_of_statement(&mut self) -> Result<()> {
        let token = self.peek_command_token()?;
        if ends_statement(&token) {
            Ok(())
        } else {
            Err(unexpected(&token, "the end of the statement"))
        }
    }

    // --- Helpers for tokens. Unless their name says "command", they read expressions. ---

    fn next_token(&mut self) -> Result<Token> {
        let mut token = self.lexer.next_expression_token()?;
        while self.inside_brackets && token.kind == TokenKind::Newline {
            token = self.lexer.next_expression_token()?;
        }
        Ok(token)
    }

    /// Looks at the next token without moving forward.
    fn peek_token(&mut self) -> Result<Token> {
        let start = self.lexer.position();
        let token = self.next_token();
        self.lexer.go_back_to(start);
        token
    }

    fn peek_command_token(&mut self) -> Result<Token> {
        let start = self.lexer.position();
        let token = self.lexer.next_command_token();
        self.lexer.go_back_to(start);
        token
    }

    /// Moves past `symbol` if it comes next. Returns whether it did.
    fn accept(&mut self, symbol: &str) -> Result<bool> {
        let token = self.peek_token()?;
        if !token.is(symbol) {
            return Ok(false);
        }
        self.next_token()?;
        self.add_highlight(token.span, Highlight::Operator);
        Ok(true)
    }

    /// Moves past `symbol`, which must come next.
    fn expect(&mut self, symbol: &'static str) -> Result<()> {
        if self.accept(symbol)? {
            return Ok(());
        }
        Err(unexpected(&self.peek_token()?, &format!("`{symbol}`")))
    }

    /// Moves past a name and returns it. `what` says what it names, for the error.
    fn expect_name(&mut self, what: &str) -> Result<(String, Span)> {
        let token = self.next_token()?;
        match token.kind {
            TokenKind::Name(name) => Ok((name, token.span)),
            _ => Err(unexpected(&token, what)),
        }
    }

    /// Whether `symbol` comes next, without a space before it. `files[0]` takes
    /// an item of a list, while `files [0]` doesn't.
    fn next_is_attached(&self, symbol: &str) -> bool {
        self.lexer.rest().starts_with(symbol)
    }

    fn skip_newlines(&mut self) -> Result<()> {
        while self.peek_token()?.kind == TokenKind::Newline {
            self.next_token()?;
        }
        Ok(())
    }

    fn add_highlight(&mut self, span: Span, highlight: Highlight) {
        self.highlights.push((span, highlight));
    }
}

fn ends_statement(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::Newline | TokenKind::EndOfCode | TokenKind::Symbol(";")
    )
}

/// The error for a token that can't be where it is.
fn unexpected(token: &Token, expected: &str) -> Error {
    let expected = expected.to_string();
    let found = match &token.kind {
        TokenKind::EndOfCode => return ErrorKind::UnexpectedEnd { expected }.at(token.span),
        TokenKind::Newline => "the end of the line".to_string(),
        TokenKind::Bare(text) | TokenKind::Quoted(text) | TokenKind::Name(text) => format!("`{text}`"),
        TokenKind::Number(value) => format!("`{value}`"),
        TokenKind::Symbol(symbol) => format!("`{symbol}`"),
    };
    ErrorKind::Unexpected { found, expected }.at(token.span)
}

/// If `code` starts with a statement that a later version will bring, its name
/// for the error message and how many bytes to point at.
fn statement_not_supported_yet(code: &str) -> Option<(&'static str, usize)> {
    let first_word = code.split_whitespace().next()?;
    let construct = match first_word {
        "if" => "`if` is",
        "for" => "`for` is",
        "fn" => "`fn` is",
        "match" => "`match` is",
        "try" => "`try` is",
        "with" => "`with` is",
        "return" => "`return` is",
        "spawn" => "`spawn` is",
        _ => return None,
    };
    Some((construct, first_word.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statements(source: &str) -> Vec<Statement> {
        parse(source).unwrap().statements
    }

    #[test]
    fn newlines_and_semicolons_separate_statements() {
        assert_eq!(statements("cd src\nls").len(), 2);
        assert_eq!(statements("cd src; ls;").len(), 2);
        assert_eq!(statements("\n# go there\ncd src # now\n\n;ls\n").len(), 2);
        assert!(statements("  \n # nothing").is_empty());
    }

    #[test]
    fn tells_assignments_and_commands_apart() {
        for source in ["x = 5", "x=5", "env.MODE = \"test\"", "items[0].name = 1"] {
            let statement = &statements(source)[0];
            assert!(matches!(statement, Statement::Assignment { .. }), "for {source:?}");
        }
        for source in ["echo x = 5", "dd if=disk.img", "x == 5", "format disk", "./x = 5"] {
            let statement = &statements(source)[0];
            assert!(matches!(statement, Statement::Pipeline(_)), "for {source:?}");
        }
    }

    #[test]
    fn knows_when_code_is_unfinished() {
        for source in ["ls |", "echo \"open", "echo 'open", "git \\", "ls |\n"] {
            assert!(parse(source).unwrap_err().is_unfinished_code(), "for {source:?}");
        }
        assert!(!parse("| ls").unwrap_err().is_unfinished_code());
    }
}
