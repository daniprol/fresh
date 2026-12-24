//! Turns source code into a syntax tree (see `ast.rs`).
//!
//! It is a "recursive descent" parser: one method per piece of the language,
//! each calling the methods of the smaller pieces inside it.

use crate::ast::{Command, Pipeline, Program, Statement, Word};
use crate::error::{ErrorKind, Result, Span};
use crate::lexer::{Lexer, Token};

/// Parses a whole script, or one line typed at the prompt.
pub fn parse(source: &str) -> Result<Program> {
    let mut parser = Parser {
        lexer: Lexer::new(source),
    };
    parser.parse_program()
}

struct Parser<'source> {
    lexer: Lexer<'source>,
}

impl Parser<'_> {
    fn parse_program(&mut self) -> Result<Program> {
        let mut statements = Vec::new();
        loop {
            match self.lexer.peek_command_token()? {
                Token::EndOfCode => return Ok(Program { statements }),
                Token::Newline | Token::Semicolon => {
                    self.lexer.next_command_token()?;
                }
                Token::Word(_) | Token::Pipe(_) => statements.push(self.parse_statement()?),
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
        Ok(Statement::Pipeline(self.parse_pipeline()?))
    }

    /// `command | command | ...`
    fn parse_pipeline(&mut self) -> Result<Pipeline> {
        let mut stages = Vec::new();
        match self.parse_command()? {
            Some(command) => stages.push(command),
            None => return Err(ErrorKind::NothingBeforePipe.at(self.next_token_span()?)),
        }
        while let Token::Pipe(pipe_span) = self.lexer.peek_command_token()? {
            self.lexer.next_command_token()?;
            // A line can end with `|` and go on in the next one.
            while self.lexer.peek_command_token()? == Token::Newline {
                self.lexer.next_command_token()?;
            }
            match self.parse_command()? {
                Some(command) => stages.push(command),
                None => return Err(ErrorKind::NothingAfterPipe.at(pipe_span)),
            }
        }
        Ok(Pipeline { stages })
    }

    /// A command name and its arguments, or `None` when there isn't a word next.
    fn parse_command(&mut self) -> Result<Option<Command>> {
        let Some(name) = self.parse_word()? else {
            return Ok(None);
        };
        let mut span = name.span;
        let mut arguments = Vec::new();
        while let Some(argument) = self.parse_word()? {
            span.end = argument.span.end;
            arguments.push(argument);
        }
        Ok(Some(Command { name, arguments, span }))
    }

    /// The next token if it is a word. Any other token is left for the caller.
    fn parse_word(&mut self) -> Result<Option<Word>> {
        match self.lexer.peek_command_token()? {
            Token::Word(word) => {
                self.lexer.next_command_token()?;
                Ok(Some(word))
            }
            _ => Ok(None),
        }
    }

    fn next_token_span(&mut self) -> Result<Span> {
        match self.lexer.peek_command_token()? {
            Token::Word(Word { span, .. }) | Token::Pipe(span) => Ok(span),
            _ => {
                let position = self.lexer.position();
                Ok(Span {
                    start: position,
                    end: position,
                })
            }
        }
    }
}

/// If `code` starts with a statement that a later version will bring, its name
/// for the error message and how many bytes to point at.
///
/// Without this, `x = 5` would try to run a program called `x`.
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
        _ => {
            let target_length = assignment_target_length(code)?;
            return Some(("assigning variables with `=` is", target_length));
        }
    };
    Some((construct, first_word.len()))
}

/// If `code` starts with an assignment like `x = 5` or `env.MODE = "test"`, the
/// length of the part before the `=`.
fn assignment_target_length(code: &str) -> Option<usize> {
    if !code.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_') {
        return None;
    }
    let is_in_target = |character: char| character.is_ascii_alphanumeric() || "_.[]".contains(character);
    let target_length = code.find(|character: char| !is_in_target(character))?;
    let after_target = code[target_length..].trim_start_matches([' ', '\t']);
    let is_assignment = after_target.starts_with('=') && !after_target.starts_with("==");
    is_assignment.then_some(target_length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::WordPart;

    /// The program as plain text: one list of words per command, one list of
    /// commands per pipeline. Easier to compare than the full tree.
    fn outline(source: &str) -> Vec<Vec<Vec<String>>> {
        let word_text = |word: &Word| -> String {
            let texts = word.parts.iter().map(|part| match part {
                WordPart::Bare(text) | WordPart::Quoted(text) => text.as_str(),
            });
            texts.collect()
        };
        let mut pipelines = Vec::new();
        for Statement::Pipeline(pipeline) in parse(source).unwrap().statements {
            let mut commands = Vec::new();
            for command in &pipeline.stages {
                let mut words = vec![word_text(&command.name)];
                words.extend(command.arguments.iter().map(word_text));
                commands.push(words);
            }
            pipelines.push(commands);
        }
        pipelines
    }

    fn error(source: &str) -> ErrorKind {
        parse(source).unwrap_err().kind
    }

    #[test]
    fn parses_pipelines() {
        assert_eq!(
            outline("ls -la | grep Cargo"),
            [[vec!["ls", "-la"], vec!["grep", "Cargo"]]]
        );
        assert_eq!(outline("ls|wc"), [[vec!["ls"], vec!["wc"]]]);
        assert_eq!(outline("ls |\n\n  wc -l"), [[vec!["ls"], vec!["wc", "-l"]]]);
    }

    #[test]
    fn newlines_and_semicolons_separate_statements() {
        let expected = [[vec!["cd", "src"]], [vec!["ls"]]];
        assert_eq!(outline("cd src\nls"), expected);
        assert_eq!(outline("cd src; ls;"), expected);
        assert_eq!(outline("\n# go there\ncd src # now\n\n;ls\n"), expected);
        assert!(outline("  \n # nothing").is_empty());
    }

    #[test]
    fn a_command_knows_where_it_is() {
        let source = "cd src; grep \"a b\" file | wc";
        let program = parse(source).unwrap();
        let Statement::Pipeline(pipeline) = &program.statements[1];
        let span = pipeline.stages[0].span;
        assert_eq!(&source[span.start..span.end], "grep \"a b\" file");
    }

    #[test]
    fn reports_missing_commands_around_a_pipe() {
        assert_eq!(error("| wc"), ErrorKind::NothingBeforePipe);
        assert_eq!(error("ls |"), ErrorKind::NothingAfterPipe);
        assert_eq!(error("ls | ; wc"), ErrorKind::NothingAfterPipe);
        assert_eq!(error("ls | | wc"), ErrorKind::NothingAfterPipe);
    }

    #[test]
    fn tells_statements_and_commands_apart() {
        for source in ["x = 5", "x=5", "env.MODE = \"test\"", "items[0] = 1"] {
            assert_eq!(
                error(source),
                ErrorKind::NotSupportedYet("assigning variables with `=` is"),
                "for {source:?}"
            );
        }
        assert_eq!(error("if a { b }"), ErrorKind::NotSupportedYet("`if` is"));

        // These only look similar: they are ordinary commands.
        assert_eq!(outline("echo x = 5"), [[vec!["echo", "x", "=", "5"]]]);
        assert_eq!(outline("dd if=disk.img"), [[vec!["dd", "if=disk.img"]]]);
        assert_eq!(outline("format disk"), [[vec!["format", "disk"]]]);
    }

    #[test]
    fn knows_when_code_is_unfinished() {
        for source in ["ls |", "echo \"open", "echo 'open", "git \\", "ls |\n"] {
            assert!(parse(source).unwrap_err().is_unfinished_code(), "for {source:?}");
        }
        assert!(!parse("| ls").unwrap_err().is_unfinished_code());
    }
}
