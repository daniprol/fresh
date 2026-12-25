//! Colors the code while it is typed.
//!
//! Commands that exist are green, and mistakes and unknown commands are red.
//! Keywords are magenta, variables cyan, text and numbers yellow, and comments gray.

use super::colors::{CYAN, GRAY, GREEN, MAGENTA, RED, YELLOW, paint};
use super::programs::command_exists;
use crate::builtins;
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
    // The variables so far. In `double = n => n * 2; double(4)`, the function
    // doesn't exist yet, but it will when the call runs.
    let mut variables_in_code = Vec::new();

    for (span, highlight) in parser::highlight(code) {
        let text = &code[span.start..span.end];
        let is_call = code[span.end..].starts_with('(');
        let color = match highlight {
            Highlight::Command => {
                // Functions can be called in both ways: `greet("Ada")` and `greet Ada`.
                let exists = variables_in_code.contains(&text)
                    || function_exists(text, shell)
                    || !is_call && command_exists(text, shell);
                if exists { GREEN } else { RED }
            }
            Highlight::Variable => {
                variables_in_code.push(text);
                CYAN
            }
            Highlight::Mistake => RED,
            Highlight::Keyword => MAGENTA,
            Highlight::Text | Highlight::Number => YELLOW,
            Highlight::Comment => GRAY,
            Highlight::Argument | Highlight::Field | Highlight::Operator => continue,
        };
        pieces.push((span, color));
    }
    pieces
}

/// Whether `name(...)` works: for the functions of the user and the built-in
/// commands, but not for programs.
fn function_exists(name: &str, shell: &Shell) -> bool {
    match shell.variables.get(name) {
        Some(value) => matches!(value, Value::Function(_)),
        None => builtins::names().any(|builtin| builtin == name),
    }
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
                MAGENTA => "magenta",
                CYAN => "cyan",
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
    fn colors_expressions() {
        assert_eq!(
            colors("big = ls | filter(f => f.size > 1mb and true)")[..1],
            [("big", "cyan")]
        );
        assert_eq!(
            colors("ls | filter(f => f.size > 1mb and true)"),
            [
                ("ls", "green"),
                ("filter", "green"),
                ("f", "cyan"),
                ("f", "cyan"),
                ("1mb", "yellow"),
                ("true", "magenta"),
            ]
        );
    }

    #[test]
    fn colors_calls() {
        assert_eq!(colors("first(3)")[0], ("first", "green"));
        assert_eq!(colors("gti(3)")[0], ("gti", "red"));
        assert_eq!(
            colors("fn greet(name) { ls }; greet Ada").last(),
            Some(&("greet", "green"))
        );
        assert_eq!(
            colors("double = n => n; double(4)"),
            [
                ("double", "cyan"),
                ("n", "cyan"),
                ("n", "cyan"),
                ("double", "green"),
                ("4", "yellow")
            ]
        );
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
