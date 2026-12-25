//! Parses pipelines and commands: `ls -la | grep "my file"`.

use super::{Highlight, Parser, TypedWord, unexpected};
use crate::ast::{Command, Expression, ExpressionKind, Pipeline, Redirection, RedirectionKind, Stage, Word, WordPart};
use crate::error::{ErrorKind, Result, Span};
use crate::lexer::{Token, TokenKind, is_name_start, name_length};
use crate::value::{Value, parse_number};

/// The symbols of the redirections.
const REDIRECTIONS: &[(&str, RedirectionKind)] = &[
    (">", RedirectionKind::Output),
    (">>", RedirectionKind::AppendOutput),
    ("err>", RedirectionKind::Errors),
    ("all>", RedirectionKind::All),
    ("<", RedirectionKind::Input),
];

impl Parser<'_> {
    /// `stage | stage | ... > file`
    pub(super) fn parse_pipeline(&mut self) -> Result<Pipeline> {
        let first_token = self.peek_command_token()?;
        if first_token.is("|") {
            return Err(ErrorKind::NothingBeforePipe.at(first_token.span));
        }

        let mut stages = vec![self.parse_stage()?];
        loop {
            let pipe = self.peek_command_token()?;
            if !pipe.is("|") {
                let redirections = self.parse_redirections()?;
                return Ok(Pipeline { stages, redirections });
            }
            self.lexer.next_command_token()?;
            self.add_highlight(pipe.span, Highlight::Operator);

            // A line can end with `|` and go on in the next one.
            while self.peek_command_token()?.kind == TokenKind::Newline {
                self.lexer.next_command_token()?;
            }
            if ends_stage(&self.peek_command_token()?) {
                return Err(ErrorKind::NothingAfterPipe.at(pipe.span));
            }
            stages.push(self.parse_stage()?);
        }
    }

    /// `> output.txt err> errors.txt`
    fn parse_redirections(&mut self) -> Result<Vec<Redirection>> {
        let mut redirections = Vec::new();
        while let Some(kind) = redirection_kind(&self.peek_command_token()?) {
            let symbol = self.lexer.next_command_token()?;
            self.add_highlight(symbol.span, Highlight::Operator);
            // With the symbol in the place of the command, Tab offers files here.
            let symbol = Word {
                parts: vec![WordPart::Bare(symbol_text(&symbol))],
                span: symbol.span,
            };
            let Some(file) = self.parse_word(Some(&symbol))? else {
                return Err(unexpected(&self.peek_command_token()?, "the name of a file"));
            };
            redirections.push(Redirection { kind, file });
        }
        let next = self.peek_command_token()?;
        if next.is("|") && !redirections.is_empty() {
            return Err(ErrorKind::RedirectionBeforePipe.at(next.span));
        }
        Ok(redirections)
    }

    /// One stage: a command like `grep error`, a call like `first(3)`, or a value
    /// like `$files` or `1..10`.
    fn parse_stage(&mut self) -> Result<Stage> {
        let code = self.lexer.upcoming_code()?;
        let stage = if starts_with_call(code) {
            Stage::Expression(self.parse_call_stage()?)
        } else if starts_with_value(code) {
            Stage::Expression(self.parse_expression()?)
        } else {
            let command = self.parse_command()?;
            match value_alone(&command) {
                Some(value) => Stage::Expression(value),
                None => Stage::Command(command),
            }
        };

        let next = self.peek_command_token()?;
        if ends_stage(&next) {
            return Ok(stage);
        }
        if next.is("(") {
            return Err(ErrorKind::ParenthesisInCommand.at(next.span));
        }
        Err(unexpected(&next, "`|` or the end of the statement"))
    }

    /// `filter(f => f.size > 1mb)` or `server.kill()`
    fn parse_call_stage(&mut self) -> Result<Expression> {
        let code = self.lexer.upcoming_code()?;
        let name = &code[..command_name_length(code)];
        if !name.contains('-') {
            return self.parse_postfix();
        }
        // Only the name of a command can contain a `-`, as in `sort-by(size)`.
        // Read as an expression, it would be a subtraction.
        let start = self.lexer.position();
        let span = Span {
            start,
            end: start + name.len(),
        };
        self.lexer.go_back_to(span.end);
        self.add_highlight(span, Highlight::Command);
        let kind = ExpressionKind::Variable(name.to_string());
        self.parse_steps_after(Expression { kind, span })
    }

    /// `name argument argument ...`
    fn parse_command(&mut self) -> Result<Command> {
        let Some(name) = self.parse_word(None)? else {
            return Err(unexpected(&self.peek_command_token()?, "a command"));
        };
        let mut span = name.span;
        let mut arguments = Vec::new();
        while let Some(argument) = self.parse_word(Some(&name))? {
            span.end = argument.span.end;
            arguments.push(argument);
        }
        Ok(Command { name, arguments, span })
    }

    /// The next word of a command, or `None` if something else comes next.
    /// `command` is the name of that command, unless this word is the name.
    fn parse_word(&mut self, command: Option<&Word>) -> Result<Option<Word>> {
        let highlight = match command {
            Some(_) => Highlight::Argument,
            None => Highlight::Command,
        };
        let mut span = self.peek_command_token()?.span;
        let mut parts = Vec::new();
        loop {
            let token = self.peek_command_token()?;
            // A space before this token means that it belongs to the next word.
            if !parts.is_empty() && token.span.start != span.end {
                break;
            }
            let Some(part) = self.parse_word_part(token, highlight)? else {
                break;
            };
            parts.push(part);
            span.end = self.lexer.position();
        }
        if parts.is_empty() {
            return Ok(None);
        }
        let word = Word { parts, span };
        self.last_word = Some(TypedWord {
            word: word.clone(),
            command: command.cloned(),
        });
        Ok(Some(word))
    }

    /// Reads the part of a word that starts with `token`, or gives `None` if a
    /// word can't contain that token.
    fn parse_word_part(&mut self, token: Token, highlight: Highlight) -> Result<Option<WordPart>> {
        let part = match token.kind {
            TokenKind::Bare(text) => {
                self.lexer.next_command_token()?;
                self.add_highlight(token.span, highlight);
                WordPart::Bare(text)
            }
            TokenKind::Quoted(text) => {
                self.lexer.next_command_token()?;
                self.add_highlight(token.span, Highlight::Text);
                WordPart::Quoted(text)
            }
            TokenKind::Symbol("\"") => {
                let text = self.parse_text()?;
                match text.kind {
                    ExpressionKind::Literal(Value::String(text)) => WordPart::Quoted(text),
                    _ => WordPart::Expression(text),
                }
            }
            TokenKind::Symbol("$") => {
                self.lexer.next_command_token()?;
                self.add_highlight(token.span, Highlight::Variable);
                WordPart::Expression(self.parse_variable_in_command()?)
            }
            TokenKind::Symbol("${") => WordPart::Expression(self.parse_interpolation()?),
            TokenKind::Symbol("$(") => WordPart::Expression(self.parse_command_output()?),
            _ => return Ok(None),
        };
        Ok(Some(part))
    }

    /// What follows a `$`: `name`, `file.size` or `files[0].name`.
    ///
    /// Only `.name` and `[...]` belong to it, so `$folder/src` and `$name.` do
    /// what they look like.
    fn parse_variable_in_command(&mut self) -> Result<Expression> {
        let (name, mut span) = self.expect_name("a variable")?;
        self.add_highlight(span, Highlight::Variable);
        let mut expression = Expression {
            kind: ExpressionKind::Variable(name),
            span,
        };
        loop {
            let target = Box::new(expression.clone());
            let kind = if self
                .lexer
                .rest()
                .strip_prefix('.')
                .is_some_and(|name| name.starts_with(is_name_start))
            {
                self.expect(".")?;
                let (name, name_span) = self.expect_name("the name of a field")?;
                self.add_highlight(name_span, Highlight::Field);
                ExpressionKind::Field { target, name }
            } else if self.next_is_attached("[") {
                let index = Box::new(self.parse_index()?);
                ExpressionKind::Index { target, index }
            } else {
                return Ok(expression);
            };
            span.end = self.lexer.position();
            expression = Expression { kind, span };
        }
    }
}

/// Whether `code` starts with a value that can't be the name of a program: a
/// number like `1..10`, a list like `[1, 2]`, anything in `(...)`, or a `spawn`.
fn starts_with_value(code: &str) -> bool {
    // `[ -f file ]` is a Unix program, so a list has no space after its `[`.
    let is_list = code.strip_prefix('[').is_some_and(|rest| !rest.starts_with(' '));
    let word_end = code
        .find(|character: char| character.is_whitespace() || "|;)".contains(character))
        .unwrap_or(code.len());
    let number = code[..word_end].split("..").next().unwrap_or_default();
    // `7z` is a program: `z` isn't a unit.
    let is_spawn = code[..word_end].trim_end_matches('{') == "spawn";
    code.starts_with('(') || is_list || is_spawn || parse_number(number).is_some()
}

fn ends_stage(token: &Token) -> bool {
    token.is("|") || redirection_kind(token).is_some() || super::ends_statement(token)
}

fn symbol_text(token: &Token) -> String {
    match token.kind {
        TokenKind::Symbol(symbol) => symbol.to_string(),
        _ => String::new(),
    }
}

fn redirection_kind(token: &Token) -> Option<RedirectionKind> {
    let (_, kind) = REDIRECTIONS.iter().find(|(symbol, _)| token.is(symbol))?;
    Some(*kind)
}

/// If the command is only `$files` or `${1 + 2}`, that value. It is there to be
/// shown or piped, not to be run as a program: `$files | first(3)`.
fn value_alone(command: &Command) -> Option<Expression> {
    if !command.arguments.is_empty() {
        return None;
    }
    match command.name.parts.as_slice() {
        // Quotes mean that it is the name of a program: `"$folder/build.sh"`.
        [WordPart::Expression(expression)] if !matches!(expression.kind, ExpressionKind::Text(_)) => {
            Some(expression.clone())
        }
        _ => None,
    }
}

/// How many bytes the name of a command call takes: `sort-by` in `sort-by(size)`.
fn command_name_length(code: &str) -> usize {
    code.find(|character: char| !character.is_ascii_alphanumeric() && !"_-".contains(character))
        .unwrap_or(code.len())
}

/// Whether `code` starts with a name attached to a `(`: `first(3)`, `sort-by(size)`
/// or `server.kill()`.
fn starts_with_call(code: &str) -> bool {
    if !code.starts_with(is_name_start) {
        return false;
    }
    let mut rest = &code[command_name_length(code)..];
    while let Some(after_point) = rest.strip_prefix('.') {
        let length = name_length(after_point);
        if length == 0 {
            return false;
        }
        rest = &after_point[length..];
    }
    rest.starts_with('(')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Statement;
    use crate::parser::parse;

    /// The words of each command, for code with a single pipeline of commands.
    fn commands(source: &str) -> Vec<Vec<String>> {
        let mut commands = Vec::new();
        for stage in stages(source) {
            let Stage::Command(command) = stage else {
                panic!("not a command: {stage:?}");
            };
            let words = std::iter::once(&command.name).chain(&command.arguments);
            commands.push(words.map(|word| word.text().unwrap()).collect());
        }
        commands
    }

    fn stages(source: &str) -> Vec<Stage> {
        match parse(source).unwrap().statements.remove(0) {
            Statement::Pipeline(pipeline) => pipeline.stages,
            other => panic!("not a pipeline: {other:?}"),
        }
    }

    fn error(source: &str) -> ErrorKind {
        parse(source).unwrap_err().kind
    }

    #[test]
    fn parses_pipelines() {
        assert_eq!(
            commands("ls -la | grep Cargo"),
            [vec!["ls", "-la"], vec!["grep", "Cargo"]]
        );
        assert_eq!(commands("ls|wc"), [["ls"], ["wc"]]);
        assert_eq!(commands("ls |\n\n  wc -l"), [vec!["ls"], vec!["wc", "-l"]]);
    }

    #[test]
    fn joins_the_parts_of_a_word() {
        assert_eq!(
            commands(r#"x --name="my file".txt """#),
            [["x", "--name=my file.txt", ""]]
        );
        assert_eq!(commands(r"cd My\ Files"), [["cd", "My Files"]]);
    }

    #[test]
    fn a_command_knows_where_it_is() {
        let source = "grep \"a b\" file | wc";
        let Stage::Command(command) = &stages(source)[0] else {
            panic!("not a command");
        };
        assert_eq!(&source[command.span.start..command.span.end], "grep \"a b\" file");
    }

    #[test]
    fn tells_calls_and_commands_apart() {
        for source in [
            "first(3)",
            "sort-by(size)",
            "server.kill()",
            "(1 + 2) * 3",
            "1..10",
            "5 + 5",
            "[1, 2]",
            "$files",
            "${a.b}",
        ] {
            assert!(matches!(stages(source)[0], Stage::Expression(_)), "for {source:?}");
        }
        for source in [
            "first 3",
            "7z x a.7z",
            "[ -f a ]",
            "sort-by size",
            "./first",
            "$editor file",
            "\"$HOME\"",
            "${a}/run.sh",
        ] {
            assert!(matches!(stages(source)[0], Stage::Command(_)), "for {source:?}");
        }
    }

    #[test]
    fn reports_missing_commands_around_a_pipe() {
        assert_eq!(error("| wc"), ErrorKind::NothingBeforePipe);
        assert_eq!(error("ls |"), ErrorKind::NothingAfterPipe);
        assert_eq!(error("ls | ; wc"), ErrorKind::NothingAfterPipe);
        assert_eq!(error("ls | | wc"), ErrorKind::NothingAfterPipe);
        assert_eq!(error("echo a (b)"), ErrorKind::ParenthesisInCommand);
    }
}
