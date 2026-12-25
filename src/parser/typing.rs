//! Answers the questions of the prompt about code that someone is still typing:
//! what each piece is, to color it, and which word to complete with Tab.
//!
//! Only the parser can answer them. In `ls -a` the `-a` is an argument, and in
//! `x = b -a` it is a subtraction.

use super::Parser;
use crate::ast::Word;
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
    /// Code that can't be right, whatever is typed after it.
    Mistake,
}

/// The pieces of the code, from left to right. If the code is unfinished or
/// wrong, they are the pieces up to there.
pub fn highlight(source: &str) -> Vec<(Span, Highlight)> {
    let mut parser = Parser::new(source);
    let result = parser.parse_program();
    let mut highlights = parser.highlights;

    if let Err(error) = result {
        let last = match error.kind {
            // The closing quote isn't typed yet: the rest is quoted text.
            ErrorKind::UnclosedQuote(_) => {
                let start = error.span.start;
                let end = source.len();
                Some((Span { start, end }, Highlight::Text))
            }
            _ if error.is_unfinished_code() => None,
            _ => Some((error.span, Highlight::Mistake)),
        };
        if let Some((last_span, _)) = last {
            highlights.retain(|(span, _)| span.end <= last_span.start);
        }
        highlights.extend(last);
    }
    highlights.sort_by_key(|(span, _)| span.start);
    add_comments(source, &highlights)
}

/// The parser skips comments, so they are in the gaps between the other pieces.
fn add_comments(source: &str, highlights: &[(Span, Highlight)]) -> Vec<(Span, Highlight)> {
    let mut all = Vec::new();
    let mut position = 0;
    for (span, highlight) in highlights {
        all.extend(comments_between(source, position, span.start));
        all.push((*span, *highlight));
        position = span.end;
    }
    all.extend(comments_between(source, position, source.len()));
    all
}

/// The comments in a gap. There can be one at the end of each line.
fn comments_between(source: &str, start: usize, end: usize) -> Vec<(Span, Highlight)> {
    let mut comments = Vec::new();
    let mut line_start = start;
    for line in source[start..end].split_inclusive('\n') {
        let text = line.trim_start();
        if text.starts_with('#') || text.starts_with("//") {
            let start = line_start + line.len() - text.len();
            let end = start + text.trim_end().len();
            comments.push((Span { start, end }, Highlight::Comment));
        }
        line_start += line.len();
    }
    comments
}

/// A word of a command.
#[derive(Debug, PartialEq)]
pub struct TypedWord {
    pub word: Word,
    /// The name of the command it is an argument of, or `None` if it is itself
    /// the name of a command.
    pub command: Option<Word>,
}

/// The last word of the last command in the code, also when it is inside
/// something that isn't finished, like `x = $(git sta`.
pub fn last_word(source: &str) -> Option<TypedWord> {
    let mut parser = Parser::new(source);
    // An error only means that the code isn't finished yet.
    let _ = parser.parse_program();
    parser.last_word
}

#[cfg(test)]
mod tests {
    use super::Highlight::*;
    use super::*;

    /// The pieces as text.
    fn pieces(source: &str) -> Vec<(&str, Highlight)> {
        let to_text = |(span, highlight): (Span, Highlight)| (&source[span.start..span.end], highlight);
        highlight(source).into_iter().map(to_text).collect()
    }

    #[test]
    fn tells_commands_and_expressions_apart() {
        assert_eq!(
            pieces("ls -a | filter(f => f.size > 1mb) # big"),
            [
                ("ls", Command),
                ("-a", Argument),
                ("|", Operator),
                ("filter", Command),
                ("(", Operator),
                ("f", Variable),
                ("=>", Operator),
                ("f", Variable),
                (".", Operator),
                ("size", Field),
                (">", Operator),
                ("1mb", Number),
                (")", Operator),
                ("# big", Comment),
            ]
        );
        assert_eq!(
            pieces("x = b -a"),
            [
                ("x", Variable),
                ("=", Operator),
                ("b", Variable),
                ("-", Operator),
                ("a", Variable)
            ]
        );
    }

    #[test]
    fn finds_keywords_and_blocks() {
        assert_eq!(
            pieces("if x { ls > a.txt }"),
            [
                ("if", Keyword),
                ("x", Variable),
                ("{", Operator),
                ("ls", Command),
                (">", Operator),
                ("a.txt", Argument),
                ("}", Operator),
            ]
        );
        // Only a whole word at the start of a statement is a keyword.
        assert_eq!(pieces("echo if"), [("echo", Command), ("if", Argument)]);
        assert_eq!(pieces("for.sh"), [("for.sh", Command)]);
    }

    #[test]
    fn looks_inside_text() {
        assert_eq!(
            pieces("echo \"a ${b}\""),
            [
                ("echo", Command),
                ("\"", Text),
                ("a ", Text),
                ("${", Operator),
                ("b", Variable),
                ("}", Operator),
                ("\"", Text),
            ]
        );
    }

    #[test]
    fn handles_unfinished_and_wrong_code() {
        assert_eq!(pieces("x = (1 +"), pieces("x = (1 +  "));
        assert_eq!(
            pieces("echo \"a ${b"),
            [
                ("echo", Command),
                ("\"", Text),
                ("a ", Text),
                ("${", Operator),
                ("b", Variable)
            ]
        );
        assert_eq!(pieces("echo \"a b"), [("echo", Command), ("\"a b", Text)]);
        assert_eq!(pieces("ls && x"), [("ls", Command), ("&&", Mistake)]);
    }

    #[test]
    fn finds_the_last_word() {
        let find = |source| {
            let typed = last_word(source)?;
            let command = typed.command.and_then(|command| command.text());
            Some((typed.word.text().unwrap(), command))
        };
        assert_eq!(find("git sta"), Some(("sta".to_string(), Some("git".to_string()))));
        assert_eq!(find("ls | gr"), Some(("gr".to_string(), None)));
        assert_eq!(
            find("x = $(git sta"),
            Some(("sta".to_string(), Some("git".to_string())))
        );
        assert_eq!(find("if x { gi"), Some(("gi".to_string(), None)));
        // The file of a redirection is completed like an argument.
        assert_eq!(find("ls > no"), Some(("no".to_string(), Some(">".to_string()))));
        assert_eq!(find("x = 5"), None);
    }
}
