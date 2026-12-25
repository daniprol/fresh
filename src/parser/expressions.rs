//! Parses expressions: code that gives a value, like `files[0].size > 1mb`.

use std::sync::Arc;

use super::{Highlight, Parser, RESERVED_WORDS, unexpected};
use crate::ast::{
    BinaryOperator, Expression, ExpressionKind, FunctionBody, FunctionDefinition, Parameter, TextPart, UnaryOperator,
};
use crate::error::{ErrorKind, Result, Span};
use crate::lexer::{Token, TokenKind, is_name_start, name_length};
use crate::value::Value;

/// The operators between two values, by precedence. The first ones bind the
/// loosest: `a or b and c` is `a or (b and c)`, and `1 + 2 * 3` is `1 + (2 * 3)`.
const BINARY_OPERATORS: &[&[(&str, BinaryOperator)]] = &[
    &[("or", BinaryOperator::Or)],
    &[("and", BinaryOperator::And)],
    &[("==", BinaryOperator::Equal), ("!=", BinaryOperator::NotEqual)],
    &[
        ("<", BinaryOperator::Less),
        ("<=", BinaryOperator::LessOrEqual),
        (">", BinaryOperator::Greater),
        (">=", BinaryOperator::GreaterOrEqual),
    ],
    &[("..", BinaryOperator::Range)],
    &[("+", BinaryOperator::Add), ("-", BinaryOperator::Subtract)],
    &[
        ("*", BinaryOperator::Multiply),
        ("/", BinaryOperator::Divide),
        ("%", BinaryOperator::Remainder),
    ],
];

/// The place of `==` in the list above. `not a == b` means `not (a == b)`.
const EQUALITY_PRECEDENCE: usize = 2;

impl Parser<'_> {
    pub(super) fn parse_expression(&mut self) -> Result<Expression> {
        self.parse_binary(0)
    }

    /// Reads the operators of one precedence. The values between them are read
    /// by the next precedence, which binds tighter.
    fn parse_binary(&mut self, precedence: usize) -> Result<Expression> {
        let Some(operators) = BINARY_OPERATORS.get(precedence) else {
            return self.parse_unary();
        };
        let mut left = self.parse_binary(precedence + 1)?;
        while let Some(operator) = self.accept_operator(operators)? {
            // A line can end with an operator and go on in the next one.
            self.skip_newlines()?;
            let right = self.parse_binary(precedence + 1)?;
            let span = Span {
                start: left.span.start,
                end: right.span.end,
            };
            let kind = ExpressionKind::Binary {
                operator,
                left: Box::new(left),
                right: Box::new(right),
            };
            left = Expression { kind, span };
        }
        Ok(left)
    }

    /// Moves past the next token if it is one of these operators.
    fn accept_operator(&mut self, operators: &[(&str, BinaryOperator)]) -> Result<Option<BinaryOperator>> {
        let token = self.peek_token()?;
        let text = match &token.kind {
            TokenKind::Symbol(symbol) => symbol,
            TokenKind::Name(name) => name.as_str(),
            _ => return Ok(None),
        };
        let Some((_, operator)) = operators.iter().find(|(name, _)| *name == text) else {
            return Ok(None);
        };
        self.next_token()?;
        self.add_highlight(token.span, Highlight::Operator);
        Ok(Some(*operator))
    }

    /// `-size`, `not ready`, or a value without any operator before it.
    pub(super) fn parse_unary(&mut self) -> Result<Expression> {
        let start = self.peek_token()?;
        let (operator, operand) = if start.is("-") {
            self.expect("-")?;
            (UnaryOperator::Negate, self.parse_unary()?)
        } else if start.kind == TokenKind::Name("not".to_string()) {
            self.next_token()?;
            self.add_highlight(start.span, Highlight::Operator);
            (UnaryOperator::Not, self.parse_binary(EQUALITY_PRECEDENCE)?)
        } else {
            return self.parse_postfix();
        };
        let span = Span {
            start: start.span.start,
            end: operand.span.end,
        };
        let operand = Box::new(operand);
        let kind = ExpressionKind::Unary { operator, operand };
        Ok(Expression { kind, span })
    }

    /// A value and what is attached to it: `files[0].name`, `greet("Ada")`.
    pub(super) fn parse_postfix(&mut self) -> Result<Expression> {
        let expression = self.parse_primary()?;
        self.parse_steps_after(expression)
    }

    /// The `.name`, `[index]` and `(arguments)` after an expression.
    pub(super) fn parse_steps_after(&mut self, mut expression: Expression) -> Result<Expression> {
        loop {
            let start = expression.span.start;
            let kind = if self.next_is_attached("(") {
                let arguments = self.parse_items("(", ")", Parser::parse_expression)?;
                self.highlight_as_function(&expression);
                let function = Box::new(expression);
                ExpressionKind::Call { function, arguments }
            } else if self.next_is_attached("[") {
                let index = Box::new(self.parse_index()?);
                let target = Box::new(expression);
                ExpressionKind::Index { target, index }
            } else if self.accept(".")? {
                let (name, name_span) = self.expect_name("the name of a field")?;
                self.add_highlight(name_span, Highlight::Field);
                let target = Box::new(expression);
                ExpressionKind::Field { target, name }
            } else {
                return Ok(expression);
            };
            let end = self.lexer.position();
            let span = Span { start, end };
            expression = Expression { kind, span };
        }
    }

    /// In `first(3)`, `first` was read as a variable, but it is shown as a command.
    fn highlight_as_function(&mut self, function: &Expression) {
        let mut latest_first = self.highlights.iter_mut().rev();
        if let Some((_, highlight)) = latest_first.find(|(span, _)| *span == function.span) {
            *highlight = Highlight::Command;
        }
    }

    /// `[index]`
    pub(super) fn parse_index(&mut self) -> Result<Expression> {
        self.between_brackets("[", "]", Parser::parse_expression)
    }

    /// The smallest pieces: a number, a name, a list, something in `(...)`...
    fn parse_primary(&mut self) -> Result<Expression> {
        let token = self.peek_token()?;
        let kind = match token.kind {
            TokenKind::Number(ref number) => {
                self.next_token()?;
                self.add_highlight(token.span, Highlight::Number);
                ExpressionKind::Literal(number.clone())
            }
            TokenKind::Quoted(ref text) => {
                self.next_token()?;
                self.add_highlight(token.span, Highlight::Text);
                ExpressionKind::Literal(Value::String(text.clone()))
            }
            TokenKind::Name(ref name) if name == "spawn" => {
                self.next_token()?;
                self.add_highlight(token.span, Highlight::Keyword);
                // A `return` would have nowhere to go: the function has gone on.
                let was_inside_function = std::mem::replace(&mut self.inside_function, false);
                let block = self.parse_block();
                self.inside_function = was_inside_function;
                ExpressionKind::Spawn(Arc::new(block?))
            }
            TokenKind::Name(ref name) => {
                if self.starts_with_function()? {
                    return self.parse_function();
                }
                self.next_token()?;
                self.name_to_expression(name, &token)?
            }
            TokenKind::Symbol("\"") => return self.parse_text(),
            TokenKind::Symbol("(") => {
                if self.starts_with_function()? {
                    return self.parse_function();
                }
                return self.between_brackets("(", ")", Parser::parse_expression);
            }
            TokenKind::Symbol("[") => ExpressionKind::List(self.parse_items("[", "]", Parser::parse_expression)?),
            TokenKind::Symbol("{") => ExpressionKind::Object(self.parse_items("{", "}", Parser::parse_object_entry)?),
            TokenKind::Symbol("$(") => return self.parse_command_output(),
            _ => return Err(unexpected(&token, "a value")),
        };
        let span = Span {
            start: token.span.start,
            end: self.lexer.position(),
        };
        Ok(Expression { kind, span })
    }

    /// What a single name means: `true`, `null` or a variable.
    fn name_to_expression(&mut self, name: &str, token: &Token) -> Result<ExpressionKind> {
        let literal = match name {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "null" => Value::Null,
            "env" => {
                self.add_highlight(token.span, Highlight::Variable);
                return Ok(ExpressionKind::Variable(name.to_string()));
            }
            name if RESERVED_WORDS.contains(&name) => return Err(unexpected(token, "a value")),
            name => {
                self.add_highlight(token.span, Highlight::Variable);
                return Ok(ExpressionKind::Variable(name.to_string()));
            }
        };
        self.add_highlight(token.span, Highlight::Keyword);
        Ok(ExpressionKind::Literal(literal))
    }

    /// `name: value` or `"any text": value`
    pub(super) fn parse_object_entry(&mut self) -> Result<(String, Expression)> {
        let token = self.peek_token()?;
        let name = match token.kind {
            TokenKind::Name(name) | TokenKind::Quoted(name) => {
                self.next_token()?;
                self.add_highlight(token.span, Highlight::Field);
                name
            }
            TokenKind::Symbol("\"") => match self.parse_text()?.kind {
                ExpressionKind::Literal(Value::String(name)) => name,
                _ => return Err(ErrorKind::CodeInFieldName.at(token.span)),
            },
            _ => return Err(unexpected(&token, "the name of a field")),
        };
        self.expect(":")?;
        Ok((name, self.parse_expression()?))
    }

    // --- Functions ---

    /// Whether `x =>` or `(x, y) =>` comes next. Only the `=>` tells `(x)` and
    /// `(x) => x` apart, so this reads ahead and goes back.
    fn starts_with_function(&mut self) -> Result<bool> {
        let start = self.lexer.position();
        let highlight_count = self.highlights.len();
        let found = self.parse_parameters().is_ok() && self.peek_token().is_ok_and(|token| token.is("=>"));
        self.lexer.go_back_to(start);
        self.highlights.truncate(highlight_count);
        Ok(found)
    }

    /// `x => x * 2` or `(x, y) => x + y`
    fn parse_function(&mut self) -> Result<Expression> {
        let start = self.peek_token()?.span.start;
        let parameters = self.parse_parameters()?;
        self.expect("=>")?;
        self.skip_newlines()?;

        let code = self.lexer.upcoming_code()?;
        let body = if looks_like_command(code, &parameters) {
            FunctionBody::Command(self.reading_commands(Parser::parse_pipeline)?)
        } else if code.starts_with('{') && !self.starts_with_object() {
            FunctionBody::Block(self.parse_function_block()?)
        } else {
            FunctionBody::Expression(self.parse_expression()?)
        };
        let end = self.lexer.position();
        let span = Span { start, end };
        let definition = FunctionDefinition {
            name: None,
            parameters,
            body,
            source: self.source.clone(),
        };
        let kind = ExpressionKind::Function(Arc::new(definition));
        Ok(Expression { kind, span })
    }

    /// Whether the next `{` starts an object, like `{}` or `{name: ...}`, and not a
    /// block of statements.
    fn starts_with_object(&mut self) -> bool {
        let start = self.lexer.position();
        let is_object = self.ignoring_newlines(|parser| {
            parser.next_token()?;
            let first = parser.next_token()?;
            let is_name = matches!(first.kind, TokenKind::Name(_) | TokenKind::Quoted(_));
            Ok(first.is("}") || first.is("\"") || is_name && parser.next_token()?.is(":"))
        });
        self.lexer.go_back_to(start);
        // Code that can't be an expression, like a path, belongs to a block.
        is_object.unwrap_or(false)
    }

    /// `x` or `(x, y)`
    fn parse_parameters(&mut self) -> Result<Vec<Parameter>> {
        if self.peek_token()?.is("(") {
            return self.parse_parameter_list();
        }
        Ok(vec![self.parse_parameter()?])
    }

    /// `(target, branch = "main")`
    pub(super) fn parse_parameter_list(&mut self) -> Result<Vec<Parameter>> {
        let opening = self.peek_token()?;
        let parameters = self.parse_items("(", ")", Parser::parse_parameter)?;
        for (index, parameter) in parameters.iter().enumerate() {
            let earlier = &parameters[..index];
            if earlier.iter().any(|other| other.name == parameter.name) {
                return Err(ErrorKind::RepeatedParameter(parameter.name.clone()).at(opening.span));
            }
            if parameter.default.is_none() && earlier.iter().any(|other| other.default.is_some()) {
                return Err(ErrorKind::ParameterAfterDefault(parameter.name.clone()).at(opening.span));
            }
        }
        Ok(parameters)
    }

    /// `branch` or `branch = "main"`
    fn parse_parameter(&mut self) -> Result<Parameter> {
        let name = self.parse_new_name("the name of a parameter")?;
        let default = if self.accept("=")? {
            Some(self.parse_expression()?)
        } else {
            None
        };
        Ok(Parameter { name, default })
    }

    // --- Text ---

    /// `"Hello ${name}"`. Without any `${...}`, it is a plain literal.
    pub(super) fn parse_text(&mut self) -> Result<Expression> {
        let opening_quote = self.next_token()?.span;
        self.add_highlight(opening_quote, Highlight::Text);
        let mut parts = Vec::new();
        loop {
            let token = self.lexer.next_text_token()?;
            match token.kind {
                TokenKind::Quoted(text) => {
                    self.add_highlight(token.span, Highlight::Text);
                    parts.push(TextPart::Literal(text));
                }
                TokenKind::Symbol("${") => {
                    self.lexer.go_back_to(token.span.start);
                    parts.push(TextPart::Expression(self.parse_interpolation()?));
                }
                TokenKind::Symbol(_) => {
                    self.add_highlight(token.span, Highlight::Text);
                    break;
                }
                _ => return Err(ErrorKind::UnclosedQuote('"').at(opening_quote)),
            }
        }

        let kind = match parts.as_slice() {
            [] => ExpressionKind::Literal(Value::String(String::new())),
            [TextPart::Literal(text)] => ExpressionKind::Literal(Value::String(text.clone())),
            _ => ExpressionKind::Text(parts),
        };
        let span = Span {
            start: opening_quote.start,
            end: self.lexer.position(),
        };
        Ok(Expression { kind, span })
    }

    /// `${expression}`, in text or in a command.
    pub(super) fn parse_interpolation(&mut self) -> Result<Expression> {
        let opening = self.lexer.next_command_token()?;
        self.add_highlight(opening.span, Highlight::Operator);
        let expression = self.ignoring_newlines(Parser::parse_expression)?;
        self.ignoring_newlines(|parser| parser.expect("}"))?;
        Ok(expression)
    }

    /// `$(command)`, in an expression or in a command.
    pub(super) fn parse_command_output(&mut self) -> Result<Expression> {
        let start = self.peek_token()?.span.start;
        self.expect("$(")?;
        let pipeline = self.reading_commands(|parser| {
            parser.skip_newlines()?;
            parser.parse_pipeline()
        })?;
        self.ignoring_newlines(|parser| parser.expect(")"))?;
        let end = self.lexer.position();
        let kind = ExpressionKind::CommandOutput(Box::new(pipeline));
        let span = Span { start, end };
        Ok(Expression { kind, span })
    }

    // --- Brackets ---

    /// `opening item, item, ... closing`. A final comma is allowed.
    ///
    /// `parse_item` is the method that reads one item, received as a parameter.
    pub(super) fn parse_items<Item>(
        &mut self,
        opening: &'static str,
        closing: &'static str,
        parse_item: fn(&mut Self) -> Result<Item>,
    ) -> Result<Vec<Item>> {
        self.between_brackets(opening, closing, |parser| {
            let mut items = Vec::new();
            while !parser.peek_token()?.is(closing) {
                items.push(parse_item(parser)?);
                if !parser.accept(",")? {
                    break;
                }
            }
            Ok(items)
        })
    }

    /// Reads `opening`, then the content, then `closing`.
    fn between_brackets<Content>(
        &mut self,
        opening: &'static str,
        closing: &'static str,
        parse_content: impl FnOnce(&mut Self) -> Result<Content>,
    ) -> Result<Content> {
        self.expect(opening)?;
        self.ignoring_newlines(|parser| {
            let content = parse_content(parser)?;
            parser.expect(closing)?;
            Ok(content)
        })
    }

    /// Runs `parse` with the rule of brackets: newlines don't end anything.
    fn ignoring_newlines<Content>(&mut self, parse: impl FnOnce(&mut Self) -> Result<Content>) -> Result<Content> {
        let was_inside_brackets = std::mem::replace(&mut self.inside_brackets, true);
        let content = parse(self);
        self.inside_brackets = was_inside_brackets;
        content
    }
}

/// Whether the body of a function is a command, as in `file => rm $file`, and
/// not an expression, as in `file => size * 2`.
///
/// It is a command when it starts with a name that isn't a parameter, followed by
/// a space and something that isn't an operator. An operator has a space on both
/// sides, so `wc -l` is a command and `total - 1` is a subtraction.
fn looks_like_command(code: &str, parameters: &[Parameter]) -> bool {
    // No expression starts like a path or like `$files | sort`. `$(...)` can be both.
    let starts_with_dollar = code.starts_with('$') && !code.starts_with("$(");
    if code.starts_with(['.', '/', '~']) || starts_with_dollar {
        return true;
    }
    let name = &code[..name_length(code)];
    let is_name = name.starts_with(is_name_start) && !RESERVED_WORDS.contains(&name);
    if !is_name || parameters.iter().any(|parameter| parameter.name == name) {
        return false;
    }
    let after_name = &code[name.len()..];
    let argument = after_name.trim_start_matches([' ', '\t']);
    if argument.len() == after_name.len() || argument.starts_with([')', ']', '}', ',', ';', '\r', '\n']) {
        return false;
    }
    // `total * 2` is an expression, but `ls *` and `cd ..` are commands: an
    // operator has a value after it.
    let mut words = argument.split_whitespace();
    let next_word = words.next().unwrap_or_default();
    let is_operator = next_word == "=>"
        || BINARY_OPERATORS
            .iter()
            .copied()
            .flatten()
            .any(|(operator, _)| *operator == next_word);
    !next_word.is_empty() && !(is_operator && words.next().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Statement;
    use crate::parser::parse;

    /// An expression with every operation in parentheses, to see how it was understood.
    fn outline(source: &str) -> String {
        let program = parse(&format!("x = {source}")).unwrap();
        match &program.statements[0] {
            Statement::Assignment { value, .. } => describe(value),
            other => panic!("not an assignment: {other:?}"),
        }
    }

    fn describe(expression: &Expression) -> String {
        let describe_all = |items: &[Expression]| items.iter().map(describe).collect::<Vec<_>>().join(", ");
        match &expression.kind {
            ExpressionKind::Literal(value) => value.to_string(),
            ExpressionKind::Variable(name) => name.clone(),
            ExpressionKind::List(items) => format!("[{}]", describe_all(items)),
            ExpressionKind::Unary { operator, operand } => format!("({operator:?} {})", describe(operand)),
            ExpressionKind::Binary { operator, left, right } => {
                format!("({} {operator:?} {})", describe(left), describe(right))
            }
            ExpressionKind::Field { target, name } => format!("{}.{name}", describe(target)),
            ExpressionKind::Index { target, index } => format!("{}[{}]", describe(target), describe(index)),
            ExpressionKind::Call { function, arguments } => {
                format!("{}({})", describe(function), describe_all(arguments))
            }
            ExpressionKind::Function(definition) => {
                let names: Vec<&str> = definition
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.as_str())
                    .collect();
                format!("({}) => {}", names.join(", "), describe_body(&definition.body))
            }
            other => format!("{other:?}"),
        }
    }

    fn describe_body(body: &FunctionBody) -> String {
        match body {
            FunctionBody::Expression(expression) => describe(expression),
            FunctionBody::Command(_) => "command".to_string(),
            FunctionBody::Block(_) => "block".to_string(),
        }
    }

    fn error(source: &str) -> ErrorKind {
        parse(source).unwrap_err().kind
    }

    #[test]
    fn respects_the_order_of_operators() {
        assert_eq!(outline("1 + 2 * 3"), "(1 Add (2 Multiply 3))");
        assert_eq!(outline("a - b - c"), "((a Subtract b) Subtract c)");
        assert_eq!(outline("(a - b) * c"), "((a Subtract b) Multiply c)");
        assert_eq!(outline("a or b and c"), "(a Or (b And c))");
        assert_eq!(outline("not a == b and c"), "((Not (a Equal b)) And c)");
        assert_eq!(outline("1..n + 1"), "(1 Range (n Add 1))");
        assert_eq!(outline("-a.b"), "(Negate a.b)");
        assert_eq!(outline("a.b[0](1, 2).c"), "a.b[0](1, 2).c");
    }

    #[test]
    fn parses_functions() {
        assert_eq!(outline("f => f.size > 1kb"), "(f) => (f.size Greater 1kb)");
        assert_eq!(outline("(a, b) => a + b"), "(a, b) => (a Add b)");
        assert_eq!(outline("() => 5"), "() => 5");
        assert_eq!(outline("a => b => a"), "(a) => (b) => a");
        assert_eq!(outline("(a)"), "a");
        assert_eq!(outline("(a, b = 1) => a"), "(a, b) => a");
        assert_eq!(outline("f => rm $f"), "(f) => command");
        assert_ne!(outline("f => { a: 1 }"), "(f) => block");
        for block in ["f => { rm $f }", "f => {\n x = 1; return x }", "f => { ./run $f }"] {
            assert_eq!(outline(block), "(f) => block", "for {block:?}");
        }
    }

    #[test]
    fn newlines_mean_nothing_inside_brackets() {
        assert_eq!(outline("[\n 1,\n 2,\n]"), "[1, 2]");
        assert_eq!(outline("(1\n + 2)"), "(1 Add 2)");
        assert_eq!(outline("1 +\n 2"), "(1 Add 2)");
    }

    #[test]
    fn explains_mistakes() {
        assert_eq!(error("x = git status"), ErrorKind::CommandAfterEquals);
        assert_eq!(error("DEBUG=1 npm start"), ErrorKind::CommandAfterEquals);
        assert_eq!(error("not = 5"), ErrorKind::ReservedWord("not".to_string()));
        assert_eq!(error("fn f(a, a) { }"), ErrorKind::RepeatedParameter("a".to_string()));
        assert_eq!(
            error("fn f(a = 1, b) { }"),
            ErrorKind::ParameterAfterDefault("b".to_string())
        );
        assert_eq!(error("echo \"open ${a}"), ErrorKind::UnclosedQuote('"'));
        for source in [
            "x = (1 + 2",
            "x = [1,",
            "x =",
            "x = {a: 1",
            "x = 1 +",
            "echo \"${a",
            "map(f =>",
        ] {
            assert!(parse(source).unwrap_err().is_unfinished_code(), "for {source:?}");
        }
        assert!(!parse("x = )").unwrap_err().is_unfinished_code());
    }

    #[test]
    fn knows_commands_from_expressions_in_a_function() {
        let parameters = [Parameter {
            name: "f".to_string(),
            default: None,
        }];
        for command in [
            "rm $f",
            "wc -l $f",
            "cd ..",
            "convert $f \"a.png\"",
            "ls *.log",
            "./run.sh $f",
            "$f | sort",
        ] {
            assert!(looks_like_command(command, &parameters), "for {command:?}");
        }
        for expression in [
            "f.size",
            "f - 1",
            "total - 1",
            "total * 2",
            "total",
            "g(f)",
            "not a",
            "$(ls).length",
            "total)",
            "a and b",
        ] {
            assert!(!looks_like_command(expression, &parameters), "for {expression:?}");
        }
    }
}
