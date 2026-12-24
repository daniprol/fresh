//! Splits source code into tokens: words, `|` and the ends of statements.
//!
//! fresh reads code in two modes. In **command mode** `a-b` is one word, like a
//! file name. In **expression mode** (inside `if`, after `=`...) `a - b` will be
//! a subtraction. So the lexer can't split everything up front: the parser asks
//! for one token at a time, in the mode it needs. Only command mode exists today.

use crate::ast::{Word, WordPart};
use crate::error::{ErrorKind, Result, Span};

/// Characters that need a `\` (or quotes) to be used as plain text in a word.
pub const SPECIAL_CHARACTERS: &str = "|;&\"'$(){}<>#*?[]~\\";

#[derive(Debug, PartialEq)]
pub enum Token {
    Word(Word),
    Pipe(Span),
    Semicolon,
    Newline,
    EndOfCode,
}

/// Reads tokens from left to right.
///
/// `'source` is a lifetime: it tells the compiler that the lexer borrows the
/// source code, so the source code has to live at least as long as the lexer.
pub struct Lexer<'source> {
    source: &'source str,
    /// How far we have read, in bytes.
    position: usize,
}

impl<'source> Lexer<'source> {
    pub fn new(source: &'source str) -> Lexer<'source> {
        Lexer { source, position: 0 }
    }

    pub fn position(&self) -> usize {
        self.position
    }

    /// Reads the next token of a command.
    pub fn next_command_token(&mut self) -> Result<Token> {
        self.skip_spaces_and_comments()?;
        let start = self.position;
        match self.peek() {
            None => Ok(Token::EndOfCode),
            Some('\n') => {
                self.advance();
                Ok(Token::Newline)
            }
            Some(';') => {
                self.advance();
                Ok(Token::Semicolon)
            }
            Some('|') => {
                self.advance();
                if self.peek() == Some('|') {
                    self.advance();
                    return Err(ErrorKind::BashOnly {
                        operator: "||",
                        advice: "a failing command stops the script, and `try`/`catch` will handle failures",
                    }
                    .at(self.span_from(start)));
                }
                Ok(Token::Pipe(self.span_from(start)))
            }
            Some(_) => {
                let parts = self.read_word_parts()?;
                let span = self.span_from(start);
                Ok(Token::Word(Word { parts, span }))
            }
        }
    }

    /// Looks at the next token without moving forward.
    pub fn peek_command_token(&mut self) -> Result<Token> {
        let start = self.position;
        let token = self.next_command_token();
        self.position = start;
        token
    }

    /// The code from the start of the next token to the end.
    pub fn upcoming_code(&mut self) -> Result<&'source str> {
        self.skip_spaces_and_comments()?;
        Ok(self.rest())
    }

    /// Skips what separates tokens. A newline is not skipped, because it ends a
    /// statement, unless there is a `\` right before it.
    fn skip_spaces_and_comments(&mut self) -> Result<()> {
        loop {
            let rest = self.rest();
            if rest.starts_with('#') || rest.starts_with("//") {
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

    /// Reads one word, up to the next space, `|` or `;`.
    fn read_word_parts(&mut self) -> Result<Vec<WordPart>> {
        let mut parts = Vec::new();
        // The unquoted text read since the last quoted part.
        let mut bare = String::new();

        while let Some(character) = self.peek() {
            let rest = self.rest();
            let is_word_start = parts.is_empty() && bare.is_empty();

            if character.is_whitespace() || matches!(character, '|' | ';') || line_continuation(rest).is_some() {
                break;
            }
            if let Some(construct) = construct_not_supported_yet(rest) {
                return Err(ErrorKind::NotSupportedYet(construct).at(self.next_character_span()));
            }

            let quoted = match character {
                '"' => Some(self.read_double_quoted()?),
                '\'' => Some(self.read_raw_until('\'')?),
                'r' if is_word_start && rest.starts_with("r\"") => {
                    self.advance();
                    Some(self.read_raw_until('"')?)
                }
                '\\' => self.read_escaped_character(),
                _ => None,
            };
            if let Some(text) = quoted {
                if !bare.is_empty() {
                    // `take` hands over the text and leaves an empty string behind.
                    parts.push(WordPart::Bare(std::mem::take(&mut bare)));
                }
                parts.push(WordPart::Quoted(text));
                continue;
            }

            if character == '&' {
                self.reject_bash_ampersand()?;
            }
            if let Some(braces) = braces_without_spaces(rest) {
                bare.push_str(braces);
                self.position += braces.len();
            } else {
                bare.push(character);
                self.advance();
            }
        }

        if !bare.is_empty() {
            parts.push(WordPart::Bare(bare));
        }
        Ok(parts)
    }

    /// Reads `"text"`, where `\n`, `\"` and the like are escapes.
    fn read_double_quoted(&mut self) -> Result<String> {
        let opening_quote = self.next_character_span();
        self.advance();
        let mut text = String::new();
        loop {
            if self.rest().starts_with("${") {
                return Err(ErrorKind::NotSupportedYet("`${...}` inside text is").at(self.next_character_span()));
            }
            let escape_start = self.position;
            match self.advance() {
                None => return Err(ErrorKind::UnclosedQuote('"').at(opening_quote)),
                Some('"') => return Ok(text),
                Some('\\') => {
                    let character = match self.advance() {
                        None => return Err(ErrorKind::UnclosedQuote('"').at(opening_quote)),
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some(character @ ('"' | '\\' | '$')) => character,
                        Some(other) => {
                            return Err(ErrorKind::UnknownEscape(other).at(self.span_from(escape_start)));
                        }
                    };
                    text.push(character);
                }
                Some(character) => text.push(character),
            }
        }
    }

    /// Reads quoted text where nothing is special except the closing quote.
    fn read_raw_until(&mut self, quote: char) -> Result<String> {
        let opening_quote = self.next_character_span();
        self.advance();
        let rest = self.rest();
        match rest.find(quote) {
            Some(length) => {
                self.position += length + quote.len_utf8();
                Ok(rest[..length].to_string())
            }
            None => Err(ErrorKind::UnclosedQuote(quote).at(opening_quote)),
        }
    }

    /// Reads `\` and the character it protects, as in `My\ Documents`. Before
    /// any other character the `\` is plain text, so `C:\Users` stays as typed.
    fn read_escaped_character(&mut self) -> Option<String> {
        let escaped = self.rest().chars().nth(1)?;
        if !is_space(escaped) && !SPECIAL_CHARACTERS.contains(escaped) {
            return None;
        }
        self.advance();
        self.advance();
        Some(escaped.to_string())
    }

    /// Bash's `&&` and a final `&` would change what a line means, so they are
    /// errors. Any other `&` is plain text, as in `http://localhost?a=1&b=2`.
    fn reject_bash_ampersand(&self) -> Result<()> {
        let after = self.rest()[1..].chars().next();
        if after == Some('&') {
            let span = Span {
                start: self.position,
                end: self.position + 2,
            };
            return Err(ErrorKind::BashOnly {
                operator: "&&",
                advice: "use `;`, which already stops when a command fails",
            }
            .at(span));
        }
        if after.is_none_or(|character| character.is_whitespace() || matches!(character, '|' | ';')) {
            return Err(ErrorKind::BashOnly {
                operator: "&",
                advice: "`spawn { ... }` will run commands in the background",
            }
            .at(self.next_character_span()));
        }
        Ok(())
    }

    /// The code that has not been read yet.
    fn rest(&self) -> &'source str {
        &self.source[self.position..]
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

/// If `code` starts with syntax that a later version will bring, its name for
/// the error message. An error is safer than passing `>` to a command as text.
fn construct_not_supported_yet(code: &str) -> Option<&'static str> {
    let mut characters = code.chars();
    let first = characters.next()?;
    let second = characters.next();
    match first {
        '<' | '>' => Some("redirections are"),
        '(' | ')' => Some("function calls are"),
        '{' if braces_without_spaces(code).is_none() => Some("`{ ... }` blocks are"),
        '}' => Some("`{ ... }` blocks are"),
        '$' if second == Some('(') => Some("`$(...)` is"),
        // A `$` before anything else is plain text, as in `grep end$`.
        '$' if second.is_some_and(|character| character.is_alphabetic() || matches!(character, '_' | '{')) => {
            Some("variables are")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of every word in `source`.
    fn words(source: &str) -> Vec<Vec<WordPart>> {
        let mut lexer = Lexer::new(source);
        let mut words = Vec::new();
        loop {
            match lexer.next_command_token().unwrap() {
                Token::Word(word) => words.push(word.parts),
                Token::EndOfCode => return words,
                _ => {}
            }
        }
    }

    fn first_error(source: &str) -> ErrorKind {
        let mut lexer = Lexer::new(source);
        loop {
            match lexer.next_command_token() {
                Err(error) => return error.kind,
                Ok(Token::EndOfCode) => panic!("no error in {source:?}"),
                Ok(_) => {}
            }
        }
    }

    fn bare(text: &str) -> WordPart {
        WordPart::Bare(text.to_string())
    }

    fn quoted(text: &str) -> WordPart {
        WordPart::Quoted(text.to_string())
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
            assert_eq!(words(word), [[bare(word)]], "for {word:?}");
        }
    }

    #[test]
    fn reads_quotes() {
        assert_eq!(words(r#""my file""#), [[quoted("my file")]]);
        assert_eq!(words(r#""a \"b\"\n""#), [[quoted("a \"b\"\n")]]);
        assert_eq!(words(r"'no $escapes \n'"), [[quoted(r"no $escapes \n")]]);
        assert_eq!(words(r#"r"\d+\.\d+""#), [[quoted(r"\d+\.\d+")]]);
        assert_eq!(words(r#""""#), [[quoted("")]]);
        assert_eq!(
            words(r#"--name="my file".txt"#),
            [[bare("--name="), quoted("my file"), bare(".txt")]]
        );
    }

    #[test]
    fn a_backslash_protects_special_characters() {
        assert_eq!(words(r"My\ Files"), [[bare("My"), quoted(" "), bare("Files")]]);
        assert_eq!(words(r"\*.log"), [[quoted("*"), bare(".log")]]);
        assert_eq!(words("git \\\n status"), [[bare("git")], [bare("status")]]);
        assert_eq!(words("git\\\r\nstatus"), [[bare("git")], [bare("status")]]);
    }

    #[test]
    fn skips_comments() {
        let source = "#!/usr/bin/env fresh\ngit status # why\n// also a comment\nissue#12";
        assert_eq!(words(source), [[bare("git")], [bare("status")], [bare("issue#12")]]);
    }

    #[test]
    fn explains_what_is_not_supported() {
        assert_eq!(first_error("ls > out"), ErrorKind::NotSupportedYet("redirections are"));
        assert_eq!(first_error("ls 2>&1"), ErrorKind::NotSupportedYet("redirections are"));
        assert_eq!(first_error("echo $name"), ErrorKind::NotSupportedYet("variables are"));
        assert_eq!(first_error("echo $(date)"), ErrorKind::NotSupportedYet("`$(...)` is"));
        assert_eq!(
            first_error("filter(f => f)"),
            ErrorKind::NotSupportedYet("function calls are")
        );
        assert_eq!(
            first_error("spawn { ls }"),
            ErrorKind::NotSupportedYet("`{ ... }` blocks are")
        );
        for (source, expected) in [("a && b", "&&"), ("a || b", "||"), ("server &", "&")] {
            match first_error(source) {
                ErrorKind::BashOnly { operator, .. } => assert_eq!(operator, expected),
                other => panic!("unexpected error for {source:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn reports_bad_quotes() {
        assert_eq!(first_error("echo \"open"), ErrorKind::UnclosedQuote('"'));
        assert_eq!(first_error("echo 'open"), ErrorKind::UnclosedQuote('\''));
        assert_eq!(first_error(r#"echo "\d""#), ErrorKind::UnknownEscape('d'));
        assert_eq!(first_error("echo \\"), ErrorKind::NothingAfterBackslash);
    }
}
