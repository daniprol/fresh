//! Colors the code while it is typed: commands that exist in green, the ones
//! that don't in red, quoted text in yellow and comments in gray.

use super::colors::{GRAY, GREEN, RED, YELLOW, paint};
use super::programs::command_exists;
use crate::error::Span;
use crate::parser::{self, Highlight};
use crate::shell::Shell;
use crate::value::Value;

/// A piece of the code and its color.
type ColoredPiece = (Span, &'static str);

/// The same code, with colors. The code can be unfinished or wrong.
pub fn highlight(code: &str, shell: &Shell) -> String {
    let mut colored = String::new();
    let mut position = 0;
    for (span, color) in colored_pieces(code, shell) {
        colored.push_str(&code[position..span.start]);
        colored.push_str(&paint(&code[span.start..span.end], color));
        position = span.end;
    }
    colored.push_str(&code[position..]);
    colored
}

/// The pieces that get a color, from left to right.
fn colored_pieces(code: &str, shell: &Shell) -> Vec<ColoredPiece> {
    let mut pieces = Vec::new();
    for (span, highlight) in parser::highlight(code) {
        let color = match highlight {
            Highlight::Command if can_run(&code[span.start..span.end], shell) => GREEN,
            Highlight::Command | Highlight::Mistake => RED,
            Highlight::Text => YELLOW,
            Highlight::Comment => GRAY,
            _ => continue,
        };
        pieces.push((span, color));
    }
    pieces
}

/// Whether this is a command, or a function of the user.
fn can_run(name: &str, shell: &Shell) -> bool {
    let is_function = matches!(shell.variables.get(name), Some(Value::Function(_)));
    is_function || command_exists(name, &shell.environment)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without `PATH`, only the built-in commands exist.
    fn shell_without_programs() -> Shell {
        let mut shell = Shell::new();
        shell.environment.variables.clear();
        shell
    }

    /// The colored pieces, as text and the name of the color.
    fn colors(code: &str) -> Vec<(&str, &str)> {
        let shell = shell_without_programs();
        let mut colors = Vec::new();
        for (span, color) in colored_pieces(code, &shell) {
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
                ("\"", "yellow"),
                ("a b", "yellow"),
                ("\"", "yellow"),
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
        let shell = shell_without_programs();
        let colored = highlight("echo \"año\" | x", &shell);
        assert_eq!(
            colored,
            "\x1b[32mecho\x1b[0m \x1b[33m\"\x1b[0m\x1b[33maño\x1b[0m\x1b[33m\"\x1b[0m | \x1b[31mx\x1b[0m"
        );
    }
}
