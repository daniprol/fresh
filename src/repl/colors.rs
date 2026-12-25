//! The colors of the prompt.
//!
//! A program changes the color of a terminal by writing a special code before
//! the text, and another one after it to go back to normal.

pub const RED: &str = "\x1b[31m";
pub const GREEN: &str = "\x1b[32m";
pub const YELLOW: &str = "\x1b[33m";
pub const MAGENTA: &str = "\x1b[35m";
pub const CYAN: &str = "\x1b[36m";
pub const GRAY: &str = "\x1b[90m";
const RESET: &str = "\x1b[0m";

/// The text in a color.
pub fn paint(text: &str, color: &str) -> String {
    format!("{color}{text}{RESET}")
}
