//! Colors the code while it is typed: commands that exist in green, the ones
//! that don't in red, quoted text in yellow and comments in gray.

use super::colors::{GRAY, GREEN, RED, YELLOW, paint};
use super::programs::command_exists;
use crate::env::Environment;
use crate::error::{ErrorKind, Span};
use crate::lexer::{Lexer, Token};

/// A piece of the code and its color.
type ColoredPiece = (Span, &'static str);

/// The same code, with colors. The code can be unfinished or wrong.
pub fn highlight(code: &str, environment: &Environment) -> String {
    let mut colored = String::new();
    let mut position = 0;
    for (span, color) in colored_pieces(code, environment) {
        colored.push_str(&code[position..span.start]);
        colored.push_str(&paint(&code[span.start..span.end], color));
        position = span.end;
    }
    colored.push_str(&code[position..]);
    colored
}

/// The pieces that get a color, from left to right.
fn colored_pieces(code: &str, environment: &Environment) -> Vec<ColoredPiece> {
    let mut pieces = Vec::new();
    let mut lexer = Lexer::new(code);
    // The first word of a command is its name, and the others are arguments.
    let mut expects_command_name = true;

    loop {
        let previous_end = lexer.position();
        // It fails if the code ends with a `\`: there is nothing left to color.
        let Ok(upcoming) = lexer.upcoming_code() else {
            return pieces;
        };
        let token_start = code.len() - upcoming.len();
        add_comments(code, previous_end, token_start, &mut pieces);

        match lexer.next_command_token() {
            Ok(Token::Word(word)) => {
                let is_quoted = ["\"", "'", "r\""].iter().any(|quote| upcoming.starts_with(quote));
                if expects_command_name {
                    let exists = command_exists(&word.text(), environment);
                    pieces.push((word.span, if exists { GREEN } else { RED }));
                } else if is_quoted {
                    pieces.push((word.span, YELLOW));
                }
                expects_command_name = false;
            }
            Ok(Token::Pipe(_) | Token::Semicolon | Token::Newline) => expects_command_name = true,
            Ok(Token::EndOfCode) => return pieces,
            Err(error) => {
                let start = error.span.start;
                pieces.push(match error.kind {
                    // The closing quote isn't typed yet: the rest is quoted text.
                    ErrorKind::UnclosedQuote(_) => (Span { start, end: code.len() }, YELLOW),
                    _ => (error.span, RED),
                });
                return pieces;
            }
        }
    }
}

/// Adds the comments between two tokens. Only spaces and comments can be there,
/// so a `#` or a `/` is always the start of a comment.
fn add_comments(code: &str, start: usize, end: usize, pieces: &mut Vec<ColoredPiece>) {
    let mut line_start = start;
    for line in code[start..end].split_inclusive('\n') {
        let line_end = line_start + line.len();
        if let Some(comment_start) = line.find(['#', '/']) {
            let span = Span {
                start: line_start + comment_start,
                end: line_end,
            };
            pieces.push((span, GRAY));
        }
        line_start = line_end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colored pieces, as text and the name of the color.
    fn colors(code: &str) -> Vec<(&str, &str)> {
        // Without `PATH`, only the built-in commands exist.
        let environment = Environment {
            variables: Default::default(),
        };
        let mut colors = Vec::new();
        for (span, color) in colored_pieces(code, &environment) {
            let name = match color {
                GREEN => "green",
                RED => "red",
                YELLOW => "yellow",
                GRAY => "gray",
                _ => panic!("unexpected color {color:?}"),
            };
            colors.push((&code[span.start..span.end], name));
        }
        colors
    }

    #[test]
    fn colors_command_names() {
        assert_eq!(colors("echo cd"), [("echo", "green")]);
        assert_eq!(colors("ech"), [("ech", "red")]);
        assert_eq!(
            colors("cd src; gti | echo"),
            [("cd", "green"), ("gti", "red"), ("echo", "green")]
        );
    }

    #[test]
    fn colors_quotes_and_comments() {
        assert_eq!(
            colors("echo \"a b\" 'c' plain # why\ncd // go"),
            [
                ("echo", "green"),
                ("\"a b\"", "yellow"),
                ("'c'", "yellow"),
                ("# why", "gray"),
                ("cd", "green"),
                ("// go", "gray"),
            ]
        );
        assert_eq!(colors("cd http://a#b"), [("cd", "green")]);
    }

    #[test]
    fn colors_unfinished_and_wrong_code() {
        assert_eq!(colors("echo \"a | b"), [("echo", "green"), ("\"a | b", "yellow")]);
        assert_eq!(colors("cd a && cd b"), [("cd", "green"), ("&&", "red")]);
        assert_eq!(colors("cd \\"), [("cd", "green")]);
        assert_eq!(colors(""), []);
    }

    #[test]
    fn only_adds_colors() {
        let environment = Environment {
            variables: Default::default(),
        };
        let colored = highlight("echo \"año\" | x", &environment);
        assert_eq!(colored, "\x1b[32mecho\x1b[0m \x1b[33m\"año\"\x1b[0m | \x1b[31mx\x1b[0m");
    }
}
