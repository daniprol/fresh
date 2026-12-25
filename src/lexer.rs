//! Splits source code into tokens: words, names, numbers, operators...
//!
//! The same characters mean different things in different places, so there are
//! three modes:
//!
//! - **Commands**: `ls -la *.log`. Spaces separate words, and `a-b` is one word.
//! - **Expressions** (after `=`, inside `(...)`): `a - b` is a subtraction, and
//!   so is `a-b`.
//! - **Text** (inside `"..."`): everything is literal, except `${` and `\n`.
//!
//! Only the parser knows where it is, so the lexer never splits the code up
//! front: the parser asks for one token at a time, in the mode it needs.

use crate::error::{Error, ErrorKind, Result, Span};
use crate::value::{Value, parse_number};

/// Characters that need a `\` (or quotes) to be used as plain text in a word.
pub const SPECIAL_CHARACTERS: &str = "|;&\"'$(){}<>#*?[]~\\";

/// Redirections with a name. They need a space before them, so `stderr>` isn't one.
const COMMAND_START_SYMBOLS: &[&str] = &["err>", "all>"];

/// What people know from bash, and what to write instead. These only count at the
/// start of a word: `a2>` isn't the file number 2.
const BASH_REDIRECTIONS: &[(&str, &str)] = &[
    (
        "2>&1",
        "to write the output and the errors to the same file, use `all> file`",
    ),
    ("2>", "write errors to a file with `err> file`"),
    ("1>", "write the output to a file with `> file`"),
    ("&>", "write the output and the errors to a file with `all> file`"),
    ("<<", "send text to a command with `\"text\" | command`"),
];

/// The operators and punctuation of expressions. The longer ones come first, so
/// that `==` isn't read as two `=`.
const EXPRESSION_SYMBOLS: &[&str] = &[
    "=>", "==", "!=", "<=", ">=", "..", "$(", "(", ")", "[", "]", "{", "}", ",", ":", ";", ".", "|", "\"", "<", ">",
    "=", "+", "-", "*", "/", "%",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// Unquoted text in a command, like `-la` or `*.log`.
    Bare(String),
    /// Text that is taken literally: from quotes, or after a `\`.
    Quoted(String),
    /// A name in an expression, like `count`, and also `and` or `true`.
    Name(String),
    /// A number in an expression, with or without a unit: `5`, `1.5mb`.
    Number(Value),
    /// An operator or punctuation, like `|` or `=>`.
    Symbol(&'static str),
    Newline,
    EndOfCode,
}

impl Token {
    pub fn is(&self, symbol: &str) -> bool {
        matches!(self.kind, TokenKind::Symbol(found) if found == symbol)
    }
}

/// Reads tokens from left to right.
///
/// `'source` is a lifetime: it tells the compiler that the lexer borrows the
/// source code, so the source code has to live at least as long as the lexer.
pub struct Lexer<'source> {
    source: &'source str,
    /// How far we have read, in bytes.
    position: usize,
    /// Whether a comma ends a command, as in the arms of a `match`:
    /// `1 => echo one, 2 => echo two`. Elsewhere it is plain text.
    pub comma_ends_command: bool,
}

impl<'source> Lexer<'source> {
    pub fn new(source: &'source str) -> Lexer<'source> {
        Lexer {
            source,
            position: 0,
            comma_ends_command: false,
        }
    }

    pub fn position(&self) -> usize {
        self.position
    }

    /// Goes back to an earlier position, to read the code again in another way.
    pub fn go_back_to(&mut self, position: usize) {
        self.position = position;
    }

    /// The code that has not been read yet.
    pub fn rest(&self) -> &'source str {
        &self.source[self.position..]
    }

    /// The code from the start of the next token to the end.
    pub fn upcoming_code(&mut self) -> Result<&'source str> {
        self.skip_spaces_and_comments()?;
        Ok(self.rest())
    }

    /// Reads the next token of a command.
    ///
    /// Tokens without a space between them belong to the same word: `"my file".txt`
    /// is a quoted token followed by a bare one.
    pub fn next_command_token(&mut self) -> Result<Token> {
        self.skip_spaces_and_comments()?;
        let start = self.position;
        let rest = self.rest();
        let Some(character) = self.peek() else {
            return Ok(self.token_from(start, TokenKind::EndOfCode));
        };

        self.reject_bash_operator()?;

        let word_start_symbol = COMMAND_START_SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol));
        if let Some(symbol) = word_start_symbol
            && self.is_at_word_start()
        {
            let kind = self.read_symbol(symbol);
            return Ok(self.token_from(start, kind));
        }
        let kind = match character {
            '\n' => {
                self.advance();
                TokenKind::Newline
            }
            '|' => self.read_symbol("|"),
            ';' => self.read_symbol(";"),
            '(' => self.read_symbol("("),
            ')' => self.read_symbol(")"),
            '}' => self.read_symbol("}"),
            '{' if braces_without_spaces(rest).is_none() => self.read_symbol("{"),
            '>' if rest.starts_with(">>") => self.read_symbol(">>"),
            '>' => self.read_symbol(">"),
            '<' => self.read_symbol("<"),
            ',' if self.is_final_comma() => self.read_symbol(","),
            '"' => self.read_symbol("\""),
            '\'' => self.read_raw_until('\'')?,
            'r' if rest.starts_with("r\"") && self.is_at_word_start() => {
                self.advance();
                self.read_raw_until('"')?
            }
            '\\' if starts_with_escape(rest) => self.read_escaped_character(),
            '$' if rest.starts_with("${") => self.read_symbol("${"),
            '$' if rest.starts_with("$(") => self.read_symbol("$("),
            '$' if starts_with_variable(rest) => self.read_symbol("$"),
            _ => self.read_bare_text(),
        };
        Ok(self.token_from(start, kind))
    }

    /// Reads the next token of an expression.
    pub fn next_expression_token(&mut self) -> Result<Token> {
        self.skip_spaces_and_comments()?;
        let start = self.position;
        let rest = self.rest();
        let Some(character) = self.peek() else {
            return Ok(self.token_from(start, TokenKind::EndOfCode));
        };

        let kind = if character == '\n' {
            self.advance();
            TokenKind::Newline
        } else if character == '\'' {
            self.read_raw_until('\'')?
        } else if rest.starts_with("r\"") {
            self.advance();
            self.read_raw_until('"')?
        } else if character.is_ascii_digit() {
            self.read_number()?
        } else if is_name_start(character) {
            let length = name_length(rest);
            self.position += length;
            TokenKind::Name(rest[..length].to_string())
        } else {
            self.reject_foreign_operator()?;
            let symbol = EXPRESSION_SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol));
            match symbol {
                Some(symbol) => self.read_symbol(symbol),
                None => return Err(ErrorKind::UnexpectedCharacter(character).at(self.next_character_span())),
            }
        };
        Ok(self.token_from(start, kind))
    }

    /// Reads the next piece of a `"..."`: literal text, a `${`, or the closing `"`.
    pub fn next_text_token(&mut self) -> Result<Token> {
        let start = self.position;
        let mut text = String::new();
        loop {
            let is_symbol = self.rest().starts_with("${") || self.rest().starts_with('"');
            if self.rest().is_empty() || is_symbol {
                break;
            }
            let escape_start = self.position;
            match self.advance() {
                Some('\\') => match self.advance() {
                    None => {}
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('r') => text.push('\r'),
                    Some(character @ ('"' | '\\' | '$')) => text.push(character),
                    Some(other) => return Err(ErrorKind::UnknownEscape(other).at(self.span_from(escape_start))),
                },
                Some(character) => text.push(character),
                None => {}
            }
        }

        let kind = if self.position > start {
            TokenKind::Quoted(text)
        } else if self.rest().is_empty() {
            TokenKind::EndOfCode
        } else if self.peek() == Some('"') {
            self.read_symbol("\"")
        } else {
            self.read_symbol("${")
        };
        Ok(self.token_from(start, kind))
    }

    /// Skips what separates tokens. A newline is not skipped, because it ends a
    /// statement, unless there is a `\` right before it.
    fn skip_spaces_and_comments(&mut self) -> Result<()> {
        loop {
            let rest = self.rest();
            let is_comment = rest.starts_with('#') || rest.starts_with("//");
            if is_comment && self.is_at_word_start() {
                self.position += rest.find('\n').unwrap_or(rest.len());
            } else if let Some(line_break) = line_continuation(rest) {
                if line_break == "\\" {
                    return Err(ErrorKind::NothingAfterBackslash.at(self.next_character_span()));
                }
                self.position += line_break.len();
            } else if self.peek().is_some_and(is_space) {
                self.advance();
            } else {
                return Ok(());
            }
        }
    }

    /// Whether a new word could start here. In `"issue"#12` and `$host//path`,
    /// the `#` and the `//` are inside a word, so they don't start a comment.
    fn is_at_word_start(&self) -> bool {
        match self.source[..self.position].chars().next_back() {
            None => true,
            Some(previous) => previous.is_whitespace() || "|;({".contains(previous),
        }
    }

    /// Moves past a symbol that the caller has already seen.
    fn read_symbol(&mut self, symbol: &'static str) -> TokenKind {
        self.position += symbol.len();
        TokenKind::Symbol(symbol)
    }

    /// Reads the unquoted text up to the next space or special character.
    fn read_bare_text(&mut self) -> TokenKind {
        let start = self.position;
        // The first character is text even if it can't continue a word: the
        // caller has checked that it is nothing else.
        while self.position == start || !self.bare_text_ends() {
            if let Some(braces) = braces_without_spaces(self.rest()) {
                self.position += braces.len();
            } else {
                self.advance();
            }
        }
        TokenKind::Bare(self.source[start..self.position].to_string())
    }

    fn bare_text_ends(&self) -> bool {
        let rest = self.rest();
        let Some(character) = self.peek() else {
            return true;
        };
        match character {
            '|' | ';' | '"' | '\'' | '(' | ')' | '<' | '>' | '}' => true,
            '{' => braces_without_spaces(rest).is_none(),
            '$' => starts_with_variable(rest) || rest.starts_with("${") || rest.starts_with("$("),
            '\\' => starts_with_escape(rest) || line_continuation(rest).is_some(),
            '&' => rest.starts_with("&&") || is_final_ampersand(rest),
            ',' => self.is_final_comma(),
            _ => character.is_whitespace(),
        }
    }

    /// Whether the next comma ends a command. In `echo a,b` it is part of the text.
    fn is_final_comma(&self) -> bool {
        let after = self.rest()[1..].chars().next();
        self.comma_ends_command && after.is_none_or(|character| character.is_whitespace() || character == '}')
    }

    /// Reads quoted text where nothing is special except the closing quote.
    fn read_raw_until(&mut self, quote: char) -> Result<TokenKind> {
        let opening_quote = self.next_character_span();
        self.advance();
        let rest = self.rest();
        match rest.find(quote) {
            Some(length) => {
                self.position += length + quote.len_utf8();
                Ok(TokenKind::Quoted(rest[..length].to_string()))
            }
            None => Err(ErrorKind::UnclosedQuote(quote).at(opening_quote)),
        }
    }

    /// Reads a number and its unit: `5`, `1.5`, `50mb`.
    fn read_number(&mut self) -> Result<TokenKind> {
        let start = self.position;
        self.skip_digits();
        // The `.` belongs to the number only before a digit: `1..10` is a range.
        let mut after = self.rest().chars();
        if after.next() == Some('.') && after.next().is_some_and(|character| character.is_ascii_digit()) {
            self.advance();
            self.skip_digits();
        }
        self.position += name_length(self.rest());

        let text = &self.source[start..self.position];
        match parse_number(text) {
            Some(number) => Ok(TokenKind::Number(number)),
            None => Err(ErrorKind::BadNumber(text.to_string()).at(self.span_from(start))),
        }
    }

    fn skip_digits(&mut self) {
        while self.peek().is_some_and(|character| character.is_ascii_digit()) {
            self.advance();
        }
    }

    /// Reads `\` and the character it protects, as in `My\ Documents`.
    fn read_escaped_character(&mut self) -> TokenKind {
        self.advance();
        let escaped = self.advance().map_or(String::new(), String::from);
        TokenKind::Quoted(escaped)
    }

    /// Some of bash's operators would change what a line means, so they are
    /// errors. Any other `&` is plain text, as in `http://localhost?a=1&b=2`.
    fn reject_bash_operator(&self) -> Result<()> {
        let rest = self.rest();
        if rest.starts_with("||") {
            return Err(self.bash_only(
                "||",
                "a failing command stops the script, unless it is inside `try { ... }`",
            ));
        }
        if rest.starts_with("&&") {
            return Err(self.bash_only("&&", "use `;`, which already stops when a command fails"));
        }
        if is_final_ampersand(rest) {
            return Err(self.bash_only("&", "`spawn { ... }` runs commands in the background"));
        }
        if self.is_at_word_start() {
            for (operator, advice) in BASH_REDIRECTIONS {
                if rest.starts_with(operator) {
                    return Err(self.bash_only(operator, advice));
                }
            }
        }
        Ok(())
    }

    /// Explains the operators that people bring from other languages.
    fn reject_foreign_operator(&self) -> Result<()> {
        let rest = self.rest();
        if rest.starts_with("&&") {
            return Err(self.bash_only("&&", "write `and`"));
        }
        if rest.starts_with("||") {
            return Err(self.bash_only("||", "write `or`"));
        }
        if rest.starts_with('!') && !rest.starts_with("!=") {
            return Err(self.bash_only("!", "write `not`"));
        }
        if starts_with_variable(rest) || rest.starts_with("${") {
            return Err(self.bash_only(
                "$",
                "it marks variables in commands. In expressions, write only the name",
            ));
        }
        Ok(())
    }

    fn bash_only(&self, operator: &'static str, advice: &'static str) -> Error {
        let span = Span {
            start: self.position,
            end: self.position + operator.len(),
        };
        ErrorKind::BashOnly { operator, advice }.at(span)
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Moves past the next character and returns it.
    fn advance(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        Some(character)
    }

    fn token_from(&self, start: usize, kind: TokenKind) -> Token {
        let span = self.span_from(start);
        Token { kind, span }
    }

    fn span_from(&self, start: usize) -> Span {
        Span {
            start,
            end: self.position,
        }
    }

    fn next_character_span(&self) -> Span {
        Span {
            start: self.position,
            end: self.position + self.peek().map_or(0, char::len_utf8),
        }
    }
}

/// Whitespace inside a line. A newline is not one: it ends the statement.
fn is_space(character: char) -> bool {
    character.is_whitespace() && character != '\n'
}

pub fn is_name_start(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_'
}

/// How many bytes of `code` can belong to a name: letters, digits and `_`.
pub fn name_length(code: &str) -> usize {
    code.find(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .unwrap_or(code.len())
}

/// `$name`. A `$` before anything else is plain text, as in `grep end$`.
fn starts_with_variable(code: &str) -> bool {
    code.strip_prefix('$')
        .is_some_and(|name| name.starts_with(is_name_start))
}

/// A `\` before a space or a special character makes it plain text. Before any
/// other character, the `\` itself is plain text, so `C:\Users` stays as typed.
fn starts_with_escape(code: &str) -> bool {
    let escaped = code.strip_prefix('\\').and_then(|after| after.chars().next());
    escaped.is_some_and(|character| is_space(character) || SPECIAL_CHARACTERS.contains(character))
        && line_continuation(code).is_none()
}

/// Bash's `command &`, which runs a command in the background.
fn is_final_ampersand(code: &str) -> bool {
    code.strip_prefix('&').is_some_and(|after| {
        after.is_empty() || after.starts_with(|character: char| character.is_whitespace() || "|;)".contains(character))
    })
}

/// If `code` starts with a `\` at the end of a line, that `\` and its line break
/// (or only the `\`, when it is the last character and the next line isn't typed yet).
fn line_continuation(code: &str) -> Option<&str> {
    ["\\\r\n", "\\\n"]
        .into_iter()
        .find(|line_break| code.starts_with(line_break))
        .or((code == "\\").then_some("\\"))
}

/// If `code` starts with braces that have no spaces inside, those braces. They
/// are plain text, as in `stash@{0}` or `find . -exec rm {} +`.
fn braces_without_spaces(code: &str) -> Option<&str> {
    if !code.starts_with('{') {
        return None;
    }
    let end = code.find(|character: char| character == '}' || character.is_whitespace())?;
    if code[end..].starts_with('}') {
        Some(&code[..=end])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::TokenKind::*;
    use super::*;

    /// All the tokens of a command, without the end of the code.
    fn command(source: &str) -> Vec<TokenKind> {
        all_tokens(source, |lexer| lexer.next_command_token()).unwrap()
    }

    /// All the tokens of an expression, without the end of the code.
    fn expression(source: &str) -> Vec<TokenKind> {
        all_tokens(source, |lexer| lexer.next_expression_token()).unwrap()
    }

    fn all_tokens(source: &str, next_token: fn(&mut Lexer) -> Result<Token>) -> Result<Vec<TokenKind>> {
        let mut lexer = Lexer::new(source);
        let mut tokens = Vec::new();
        loop {
            match next_token(&mut lexer)?.kind {
                EndOfCode => return Ok(tokens),
                kind => tokens.push(kind),
            }
        }
    }

    fn command_error(source: &str) -> ErrorKind {
        all_tokens(source, |lexer| lexer.next_command_token()).unwrap_err().kind
    }

    fn expression_error(source: &str) -> ErrorKind {
        all_tokens(source, |lexer| lexer.next_expression_token())
            .unwrap_err()
            .kind
    }

    fn bare(text: &str) -> TokenKind {
        Bare(text.to_string())
    }

    fn quoted(text: &str) -> TokenKind {
        Quoted(text.to_string())
    }

    fn name(text: &str) -> TokenKind {
        Name(text.to_string())
    }

    #[test]
    fn keeps_command_text_as_typed() {
        // Each of these is one bare word, although it has characters that mean
        // something in expressions or in bash.
        for word in [
            "-la",
            "./logs/app.log",
            "*.png",
            "~/code",
            "HEAD~1",
            "stash@{0}",
            "{}",
            "a=b",
            "end$",
            "http://localhost:3000/?a=1&b=2",
            r"C:\Users",
            "año",
        ] {
            assert_eq!(command(word), [bare(word)], "for {word:?}");
        }
    }

    #[test]
    fn reads_the_same_text_in_two_ways() {
        assert_eq!(command("a-b"), [bare("a-b")]);
        assert_eq!(expression("a-b"), [name("a"), Symbol("-"), name("b")]);
    }

    #[test]
    fn reads_quotes() {
        assert_eq!(command(r"'no $escapes \n'"), [quoted(r"no $escapes \n")]);
        assert_eq!(command(r#"r"\d+\.\d+""#), [quoted(r"\d+\.\d+")]);
        assert_eq!(expression(r#"r"\d+""#), [quoted(r"\d+")]);
        assert_eq!(command("a'b c'd"), [bare("a"), quoted("b c"), bare("d")]);
    }

    #[test]
    fn reads_the_inside_of_text() {
        let mut lexer = Lexer::new(r#"a \"b\"\n${name}""#);
        assert_eq!(lexer.next_text_token().unwrap().kind, quoted("a \"b\"\n"));
        assert_eq!(lexer.next_text_token().unwrap().kind, Symbol("${"));
        assert_eq!(lexer.next_expression_token().unwrap().kind, name("name"));
        assert_eq!(lexer.next_expression_token().unwrap().kind, Symbol("}"));
        assert_eq!(lexer.next_text_token().unwrap().kind, Symbol("\""));

        let unknown_escape = Lexer::new(r"\d").next_text_token().unwrap_err();
        assert_eq!(unknown_escape.kind, ErrorKind::UnknownEscape('d'));
    }

    #[test]
    fn a_backslash_protects_special_characters() {
        assert_eq!(command(r"My\ Files"), [bare("My"), quoted(" "), bare("Files")]);
        assert_eq!(command(r"\*.log"), [quoted("*"), bare(".log")]);
        assert_eq!(command("git \\\n status"), [bare("git"), bare("status")]);
        assert_eq!(command("git\\\r\nstatus"), [bare("git"), bare("status")]);
    }

    #[test]
    fn finds_variables_in_commands() {
        assert_eq!(command("a$b"), [bare("a"), Symbol("$"), bare("b")]);
        assert_eq!(command("${"), [Symbol("${")]);
        assert_eq!(command("$5 $"), [bare("$5"), bare("$")]);
    }

    #[test]
    fn finds_redirections() {
        assert_eq!(command("ls>a"), [bare("ls"), Symbol(">"), bare("a")]);
        assert_eq!(command("ls >> a"), [bare("ls"), Symbol(">>"), bare("a")]);
        assert_eq!(
            command("ls err> a all> b"),
            [bare("ls"), Symbol("err>"), bare("a"), Symbol("all>"), bare("b")]
        );
        assert_eq!(command("err all"), [bare("err"), bare("all")]);
    }

    #[test]
    fn skips_comments() {
        let source = "#!/usr/bin/env fresh\ngit # why\n// also a comment\nissue#12 'a'#b";
        let expected = [
            Newline,
            bare("git"),
            Newline,
            Newline,
            bare("issue#12"),
            quoted("a"),
            bare("#b"),
        ];
        assert_eq!(command(source), expected);
    }

    #[test]
    fn reads_numbers() {
        assert_eq!(expression("5"), [Number(Value::Int(5))]);
        assert_eq!(expression("1.5kb"), [Number(Value::Size(1536))]);
        assert_eq!(
            expression("1..10"),
            [Number(Value::Int(1)), Symbol(".."), Number(Value::Int(10))]
        );
        assert_eq!(expression_error("5x"), ErrorKind::BadNumber("5x".to_string()));
    }

    #[test]
    fn reads_the_longest_operator() {
        assert_eq!(
            expression("a==b=>c<=d=e"),
            [
                name("a"),
                Symbol("=="),
                name("b"),
                Symbol("=>"),
                name("c"),
                Symbol("<="),
                name("d"),
                Symbol("="),
                name("e"),
            ]
        );
    }

    #[test]
    fn explains_operators_of_other_languages() {
        for (source, expected) in [
            ("a && b", "&&"),
            ("a || b", "||"),
            ("server &", "&"),
            ("a&&b", "&&"),
            ("ls 2>&1", "2>&1"),
            ("ls 2> errors", "2>"),
            ("cat << END", "<<"),
        ] {
            match command_error(source) {
                ErrorKind::BashOnly { operator, .. } => assert_eq!(operator, expected),
                other => panic!("unexpected error for {source:?}: {other:?}"),
            }
        }
        for (source, expected) in [("a && b", "&&"), ("a || b", "||"), ("!a", "!"), ("$a", "$")] {
            match expression_error(source) {
                ErrorKind::BashOnly { operator, .. } => assert_eq!(operator, expected),
                other => panic!("unexpected error for {source:?}: {other:?}"),
            }
        }
        assert_eq!(expression_error("a ? b"), ErrorKind::UnexpectedCharacter('?'));
    }

    #[test]
    fn reports_unfinished_code() {
        assert_eq!(command_error("echo 'open"), ErrorKind::UnclosedQuote('\''));
        assert_eq!(command_error("echo \\"), ErrorKind::NothingAfterBackslash);
    }
}
