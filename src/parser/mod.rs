//! Turns source code into a syntax tree (see `ast.rs`).
//!
//! It is a "recursive descent" parser: one method per piece of the language,
//! each calling the methods of the smaller pieces inside it.
//!
//! | File             | Reads                                          |
//! |------------------|------------------------------------------------|
//! | `mod.rs`         | the helpers that all files use                 |
//! | `statements.rs`  | `x = 5`, `if`, `for`, `fn`, `try`...           |
//! | `commands.rs`    | pipelines, commands and their words            |
//! | `expressions.rs` | `a + b`, `[1, 2]`, `"Hello ${name}"`, `x => x` |
//! | `typing.rs`      | what the prompt asks while someone types       |

mod commands;
mod expressions;
mod statements;
mod typing;

use std::sync::Arc;

use crate::ast::Program;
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
    /// The code, for the functions defined in it.
    source: Arc<str>,
    /// Whether we are inside the `(...)`, `[...]` or `{...}` of an expression.
    /// A newline means nothing there. Elsewhere it ends the statement.
    inside_brackets: bool,
    /// Whether a `}` ends the statements we are reading.
    inside_block: bool,
    /// Whether `return` makes sense here.
    inside_function: bool,
    /// What each piece of the code read so far is.
    highlights: Vec<(Span, Highlight)>,
    /// The last word of a command that was read.
    last_word: Option<TypedWord>,
}

impl<'source> Parser<'source> {
    fn new(source: &'source str) -> Parser<'source> {
        Parser {
            lexer: Lexer::new(source),
            source: source.into(),
            inside_block: false,
            inside_function: false,
            inside_brackets: false,
            highlights: Vec::new(),
            last_word: None,
        }
    }

    fn parse_program(&mut self) -> Result<Program> {
        let statements = self.parse_statements()?;
        Ok(Program { statements })
    }

    /// Runs `parse` with the rules of commands. Even inside the brackets of an
    /// expression, the commands of a block or a `$(...)` end at the end of the line.
    fn reading_commands<Content>(&mut self, parse: impl FnOnce(&mut Self) -> Result<Content>) -> Result<Content> {
        let was_inside_brackets = std::mem::replace(&mut self.inside_brackets, false);
        let comma_ended_command = std::mem::replace(&mut self.lexer.comma_ends_command, false);
        let content = parse(self);
        self.inside_brackets = was_inside_brackets;
        self.lexer.comma_ends_command = comma_ended_command;
        content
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

    /// Doesn't look at what follows, which can be a command or an expression.
    fn skip_newlines(&mut self) -> Result<()> {
        while self.lexer.upcoming_code()?.starts_with(['\r', '\n']) {
            self.next_token()?;
        }
        Ok(())
    }

    fn add_highlight(&mut self, span: Span, highlight: Highlight) {
        self.highlights.push((span, highlight));
    }
}

/// The closing brackets belong to a block or a `$(...)` around the statement, and
/// the comma to the arm of a `match`.
fn ends_statement(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::Newline | TokenKind::EndOfCode | TokenKind::Symbol(";" | "}" | ")" | ",")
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Statement;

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

    /// The only statement of the code.
    fn statement(source: &str) -> Statement {
        let mut all = statements(source);
        assert_eq!(all.len(), 1, "for {source:?}");
        all.remove(0)
    }

    fn error(source: &str) -> ErrorKind {
        parse(source).unwrap_err().kind
    }

    #[test]
    fn parses_blocks() {
        for source in ["if a { ls }", "if a {ls}", "if a {\n ls\n}\n", "if (a) { ls; }"] {
            let Statement::If { then, otherwise, .. } = statement(source) else {
                panic!("not an if: {source:?}");
            };
            assert_eq!((then.len(), otherwise.len()), (1, 0), "for {source:?}");
        }
        statement("if a { b } else if c { d } else { e }");
        statement("if a { b }\nelse { c }");
        statement("try { a } catch { b }");
        statement("try {\n a\n}\ncatch (err) {\n b\n}");
        statement("for x in [1, 2] { echo $x }");
        statement("with { A: 1, B: a } { npm start }");
        statement("fn f(a, b = 1) { if a { return }; return b }");
        assert_eq!(statements("if a { b }\n./run").len(), 2);
        assert_eq!(statements("for.sh; with-lock a; format").len(), 3);
    }

    #[test]
    fn commas_separate_the_arms_of_a_match() {
        for source in [
            "match x { 1 | 2 => echo a, b => echo c, }",
            "match x {\n 1 => echo a,b\n b => { ls; ls }\n}",
            "match x { 1 => y = 5, _ => echo \"a\", }",
            "match x { 1 => { echo a, b }, _ => ls }",
        ] {
            let Statement::Match { arms, .. } = statement(source) else {
                panic!("not a match: {source:?}");
            };
            assert_eq!(arms.len(), 2, "for {source:?}");
        }
        assert_eq!(
            error("match x { a => ls, _ => ls }"),
            ErrorKind::UnreachableArm("a".to_string())
        );
    }

    #[test]
    fn explains_the_keywords_of_other_languages() {
        for (source, expected) in [
            ("while true { ls }", "while"),
            ("let x = 5", "let"),
            ("export A=5", "export"),
        ] {
            match error(source) {
                ErrorKind::LeftOut { syntax, .. } => assert_eq!(syntax, expected),
                other => panic!("unexpected error for {source:?}: {other:?}"),
            }
        }
        assert_eq!(error("if grep -q a b.txt { ls }"), ErrorKind::CommandAsCondition);
        // They are not reserved, so they still work as names.
        statement("function = 5");
        statement("./while true");
    }

    #[test]
    fn rejects_statements_out_of_place() {
        assert_eq!(error("return 5"), ErrorKind::ReturnOutsideFunction);
        for source in ["ls }", "if a { b } c", "echo )", "x = 5 }"] {
            assert!(!parse(source).unwrap_err().is_unfinished_code(), "for {source:?}");
        }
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
        for source in [
            "ls |",
            "echo \"open",
            "echo 'open",
            "git \\",
            "ls |\n",
            "if a {",
            "fn f(",
            "try { ls }",
            "x = $(ls",
            "match a { 1 =>",
            "match a {\n _ => ls\n",
            "ls >",
        ] {
            assert!(parse(source).unwrap_err().is_unfinished_code(), "for {source:?}");
        }
        assert!(!parse("| ls").unwrap_err().is_unfinished_code());
    }

    /// Every example of the documentation has to be valid code.
    #[test]
    fn parses_the_examples_in_the_docs() {
        let mut examples = 0;
        for page in glob::glob("docs/**/*.md").unwrap() {
            let page = page.unwrap();
            // Git may write the files with the line ends of Windows.
            let text = std::fs::read_to_string(&page).unwrap().replace("\r\n", "\n");
            for block in text.split("```fresh\n").skip(1) {
                let example = block.split("```").next().unwrap();
                if let Err(error) = parse(example) {
                    panic!("{}: {}, in:\n{example}", page.display(), error.kind);
                }
                examples += 1;
            }
        }
        assert!(examples > 100, "found only {examples} examples");
    }
}
