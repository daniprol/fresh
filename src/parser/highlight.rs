//! Says which piece of the code is what, so the prompt can color it.

use super::Parser;
use crate::error::{ErrorKind, Span};

/// What a piece of code is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Highlight {
    /// The name of a command, or of a function that is called.
    Command,
    /// An unquoted argument of a command, like `-la` or `*.log`.
    Argument,
    /// `true`, `null` or `if`
    Keyword,
    Variable,
    /// `size` in `file.size`
    Field,
    Number,
    Text,
    /// `|`, `+`, `and`, and also brackets and commas.
    Operator,
    Comment,
}

/// The pieces of the code, from left to right.
///
/// It also works while someone is typing: code that is unfinished or wrong gives
/// the pieces up to the error.
pub fn highlight(source: &str) -> Vec<(Span, Highlight)> {
    let mut parser = Parser::new(source);
    let result = parser.parse_program();
    let mut highlights = parser.highlights;

    if let Err(error) = result
        && let ErrorKind::UnclosedQuote(_) = error.kind
    {
        // `"open text` is text up to the end of the code.
        highlights.retain(|(span, _)| span.end <= error.span.start);
        let span = Span {
            start: error.span.start,
            end: source.len(),
        };
        highlights.push((span, Highlight::Text));
    }
    highlights.sort_by_key(|(span, _)| span.start);
    add_comments(source, highlights)
}

/// The parser skips comments, so they are in the gaps between the other pieces.
fn add_comments(source: &str, highlights: Vec<(Span, Highlight)>) -> Vec<(Span, Highlight)> {
    let mut all = Vec::new();
    let mut position = 0;
    let end_of_code = Span {
        start: source.len(),
        end: source.len(),
    };
    let next_starts = highlights.iter().map(|(span, _)| *span).chain([end_of_code]);
    for (index, next) in next_starts.enumerate() {
        for line in source[position..next.start].split_inclusive('\n') {
            let text = line.trim_start();
            if text.starts_with('#') || text.starts_with("//") {
                let start = position + line.len() - text.len();
                let end = start + text.trim_end().len();
                all.push((Span { start, end }, Highlight::Comment));
            }
            position += line.len();
        }
        all.extend(highlights.get(index));
        position = next.end;
    }
    all
}
