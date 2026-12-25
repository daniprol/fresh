//! Parses statements: `x = 5`, `if`, `for`, `match`, `fn`, `try`...

use std::sync::Arc;

use super::{Highlight, Parser, RESERVED_WORDS, ends_statement, unexpected};
use crate::ast::{AssignmentTarget, Block, FunctionBody, FunctionDefinition, MatchArm, Pattern, Statement, Step};
use crate::error::{ErrorKind, Result, Span};
use crate::lexer::{TokenKind, name_length};

/// How other languages start a statement, and what to write instead.
const FOREIGN_KEYWORDS: &[(&str, &str)] = &[
    ("while", "`for item in list { ... }` is the only loop"),
    ("let", "write `name = value`"),
    ("export", "write `env.NAME = \"value\"`"),
    ("function", "write `fn name() { ... }`"),
];

impl Parser<'_> {
    /// The statements up to the end of the code, or up to the `}` of a block.
    pub(super) fn parse_statements(&mut self) -> Result<Block> {
        let mut statements = Vec::new();
        loop {
            let token = self.peek_command_token()?;
            match token.kind {
                TokenKind::EndOfCode => return Ok(statements),
                TokenKind::Symbol("}") if self.inside_block => return Ok(statements),
                TokenKind::Newline | TokenKind::Symbol(";") => {
                    self.lexer.next_command_token()?;
                }
                _ => {
                    statements.push(self.parse_statement()?);
                    self.expect_end_of_statement()?;
                }
            }
        }
    }

    fn expect_end_of_statement(&mut self) -> Result<()> {
        let token = self.peek_command_token()?;
        if ends_statement(&token) {
            Ok(())
        } else {
            Err(unexpected(&token, "the end of the statement"))
        }
    }

    /// `{ statements }`
    pub(super) fn parse_block(&mut self) -> Result<Block> {
        self.skip_newlines()?;
        self.expect("{")?;
        let was_inside_block = std::mem::replace(&mut self.inside_block, true);
        let statements = self.reading_commands(Parser::parse_statements);
        self.inside_block = was_inside_block;
        let statements = statements?;
        self.expect("}")?;
        Ok(statements)
    }

    fn parse_statement(&mut self) -> Result<Statement> {
        let code = self.lexer.upcoming_code()?;
        match keyword(code) {
            "if" => self.parse_if(),
            "for" => self.parse_for(),
            "match" => self.parse_match(),
            "fn" => self.parse_function_declaration(),
            "return" => self.parse_return(),
            "try" => self.parse_try(),
            "with" => self.parse_with(),
            _ => {
                if let Some(assignment) = self.parse_assignment()? {
                    return Ok(assignment);
                }
                self.reject_foreign_keyword()?;
                Ok(Statement::Pipeline(self.parse_pipeline()?))
            }
        }
    }

    /// Explains the keywords that people bring from other languages. They aren't
    /// reserved: `function = f => f.name` is a fine variable.
    fn reject_foreign_keyword(&mut self) -> Result<()> {
        let word = keyword(self.lexer.upcoming_code()?);
        let start = self.lexer.position();
        for (syntax, advice) in FOREIGN_KEYWORDS {
            if word == *syntax {
                let end = start + word.len();
                return Err(ErrorKind::LeftOut { syntax, advice }.at(Span { start, end }));
            }
        }
        Ok(())
    }

    /// Moves past a word of the language that must come next, like the `in` of a `for`.
    fn expect_keyword(&mut self, keyword: &str) -> Result<Span> {
        let token = self.next_token()?;
        if token.kind != TokenKind::Name(keyword.to_string()) {
            return Err(unexpected(&token, &format!("`{keyword}`")));
        }
        self.add_highlight(token.span, Highlight::Keyword);
        Ok(token.span)
    }

    /// Moves past `keyword` if it comes next, maybe on a later line, as in:
    ///
    /// ```text
    /// }
    /// else {
    /// ```
    fn accept_keyword_after_block(&mut self, keyword: &str) -> Result<bool> {
        let start = self.lexer.position();
        // What follows the block can be any command, which might not be a valid expression.
        let is_next = self.skip_newlines().is_ok()
            && self
                .peek_token()
                .is_ok_and(|token| token.kind == TokenKind::Name(keyword.to_string()));
        if is_next {
            self.expect_keyword(keyword)?;
        } else {
            self.lexer.go_back_to(start);
        }
        Ok(is_next)
    }

    /// `if condition { ... } else if condition { ... } else { ... }`
    fn parse_if(&mut self) -> Result<Statement> {
        self.expect_keyword("if")?;
        let condition = self.parse_expression()?;
        // `if grep -q error log.txt { ... }` is how bash checks a command.
        let next = self.peek_token()?;
        if matches!(
            next.kind,
            TokenKind::Name(_) | TokenKind::Number(_) | TokenKind::Quoted(_) | TokenKind::Symbol("\"" | "/" | ".")
        ) {
            return Err(ErrorKind::CommandAsCondition.at(next.span));
        }
        let then = self.parse_block()?;
        let mut otherwise = Vec::new();
        if self.accept_keyword_after_block("else")? {
            if keyword(self.lexer.upcoming_code()?) == "if" {
                otherwise.push(self.parse_if()?);
            } else {
                otherwise = self.parse_block()?;
            }
        }
        Ok(Statement::If {
            condition,
            then,
            otherwise,
        })
    }

    /// `for variable in items { ... }`
    fn parse_for(&mut self) -> Result<Statement> {
        self.expect_keyword("for")?;
        let variable = self.parse_new_name("a variable")?;
        self.expect_keyword("in")?;
        let items = self.parse_expression()?;
        let body = self.parse_block()?;
        Ok(Statement::For { variable, items, body })
    }

    /// `match value { pattern => statement, ... }`
    fn parse_match(&mut self) -> Result<Statement> {
        self.expect_keyword("match")?;
        let value = self.parse_expression()?;
        self.expect("{")?;

        let mut arms: Vec<MatchArm> = Vec::new();
        loop {
            self.skip_newlines()?;
            if self.accept("}")? {
                return Ok(Statement::Match { value, arms });
            }
            let next = self.peek_token()?;
            if next.kind == TokenKind::EndOfCode {
                return Err(unexpected(&next, "`}`"));
            }
            // Usually a text without quotes, which would silently match everything.
            if let Some(name) = arms.last().and_then(pattern_for_anything) {
                return Err(ErrorKind::UnreachableArm(name).at(next.span));
            }
            arms.push(self.parse_match_arm()?);
        }
    }

    /// `"jpg" | "png" => echo "Image",`
    fn parse_match_arm(&mut self) -> Result<MatchArm> {
        let mut patterns = vec![self.parse_pattern()?];
        while self.accept("|")? {
            self.skip_newlines()?;
            patterns.push(self.parse_pattern()?);
        }
        self.expect("=>")?;
        self.skip_newlines()?;

        let body = if self.peek_token().is_ok_and(|token| token.is("{")) {
            self.parse_block()?
        } else {
            let statement = self.reading_commands(|parser| {
                parser.lexer.comma_ends_command = true;
                let statement = parser.parse_statement()?;
                parser.expect_end_of_statement()?;
                Ok(statement)
            });
            vec![statement?]
        };
        self.accept(",")?;
        Ok(MatchArm { patterns, body })
    }

    /// `"jpg"`, `_`, or a name that keeps the value
    fn parse_pattern(&mut self) -> Result<Pattern> {
        let token = self.peek_token()?;
        match token.kind {
            TokenKind::Name(name) if name == "_" => {
                self.next_token()?;
                self.add_highlight(token.span, Highlight::Keyword);
                Ok(Pattern::Anything)
            }
            TokenKind::Name(name) if !RESERVED_WORDS.contains(&name.as_str()) => {
                self.next_token()?;
                self.add_highlight(token.span, Highlight::Variable);
                Ok(Pattern::Name(name))
            }
            _ => Ok(Pattern::Value(self.parse_unary()?)),
        }
    }

    /// `fn name(parameters) { ... }`
    fn parse_function_declaration(&mut self) -> Result<Statement> {
        self.expect_keyword("fn")?;
        let name = self.parse_new_name("the name of the function")?;
        let parameters = self.parse_parameter_list()?;
        let body = self.parse_function_block()?;
        let definition = FunctionDefinition {
            name: Some(name.clone()),
            parameters,
            body: FunctionBody::Block(body),
            source: self.source.clone(),
        };
        let definition = Arc::new(definition);
        Ok(Statement::Function { name, definition })
    }

    /// A block where `return` is allowed.
    pub(super) fn parse_function_block(&mut self) -> Result<Block> {
        let was_inside_function = std::mem::replace(&mut self.inside_function, true);
        let body = self.parse_block();
        self.inside_function = was_inside_function;
        body
    }

    /// `return value`, or `return` alone
    fn parse_return(&mut self) -> Result<Statement> {
        let span = self.expect_keyword("return")?;
        if !self.inside_function {
            return Err(ErrorKind::ReturnOutsideFunction.at(span));
        }
        if ends_statement(&self.peek_token()?) {
            return Ok(Statement::Return(None));
        }
        Ok(Statement::Return(Some(self.parse_expression()?)))
    }

    /// `try { ... } catch (err) { ... }`
    fn parse_try(&mut self) -> Result<Statement> {
        self.expect_keyword("try")?;
        let body = self.parse_block()?;
        if !self.accept_keyword_after_block("catch")? {
            return Err(unexpected(&self.peek_command_token()?, "`catch`"));
        }
        let mut error_name = None;
        if self.accept("(")? {
            error_name = Some(self.parse_new_name("a variable for the error")?);
            self.expect(")")?;
        }
        let handler = self.parse_block()?;
        Ok(Statement::Try {
            body,
            error_name,
            handler,
        })
    }

    /// `with { NAME: value } { ... }`
    fn parse_with(&mut self) -> Result<Statement> {
        self.expect_keyword("with")?;
        let start = self.peek_token()?.span.start;
        let variables = self.parse_items("{", "}", Parser::parse_object_entry)?;
        let end = self.lexer.position();
        let body = self.parse_block()?;
        Ok(Statement::With {
            variables,
            body,
            span: Span { start, end },
        })
    }

    /// `x = 5`, or `None` when the code is something else.
    ///
    /// `x = 5` and the command `x 5` start in the same way. So this reads the
    /// left side first, and goes back to the start if no `=` follows it.
    fn parse_assignment(&mut self) -> Result<Option<Statement>> {
        let start = self.lexer.position();
        let highlight_count = self.highlights.len();

        let target = self.parse_assignment_target();
        let is_assignment = target.is_ok() && self.peek_token().is_ok_and(|token| token.is("="));
        if !is_assignment {
            self.lexer.go_back_to(start);
            self.highlights.truncate(highlight_count);
            return Ok(None);
        }

        let target = target?;
        if RESERVED_WORDS.contains(&target.variable.as_str()) && target.variable != "env" {
            return Err(ErrorKind::ReservedWord(target.variable).at(target.span));
        }
        self.expect("=")?;
        self.skip_newlines()?;
        let value = self.parse_expression()?;

        // `x = git status` is a common slip, and so is bash's `DEBUG=1 npm start`.
        let next = self.peek_token()?;
        if !ends_statement(&next) {
            return Err(ErrorKind::CommandAfterEquals.at(next.span));
        }
        Ok(Some(Statement::Assignment { target, value }))
    }

    /// `users[0].name`
    fn parse_assignment_target(&mut self) -> Result<AssignmentTarget> {
        let (variable, mut span) = self.expect_name("a variable")?;
        self.add_highlight(span, Highlight::Variable);
        let mut steps = Vec::new();
        loop {
            if self.accept(".")? {
                let (name, name_span) = self.expect_name("the name of a field")?;
                self.add_highlight(name_span, Highlight::Field);
                steps.push(Step::Field(name));
            } else if self.next_is_attached("[") {
                steps.push(Step::Index(self.parse_index()?));
            } else {
                break;
            }
            span.end = self.lexer.position();
        }
        Ok(AssignmentTarget { variable, steps, span })
    }

    /// A name that the code gives to something new. `what` says what it names.
    pub(super) fn parse_new_name(&mut self, what: &str) -> Result<String> {
        let (name, span) = self.expect_name(what)?;
        if RESERVED_WORDS.contains(&name.as_str()) {
            return Err(ErrorKind::ReservedWord(name).at(span));
        }
        self.add_highlight(span, Highlight::Variable);
        Ok(name)
    }
}

/// The first word of the code if it could be a keyword. `for.sh` and `if=a` are
/// not: a keyword is followed by a space, a bracket or the end of the statement.
fn keyword(code: &str) -> &str {
    let (word, after) = code.split_at(name_length(code));
    let is_whole_word = after.is_empty()
        || after.starts_with(|character: char| character.is_whitespace() || "({;}".contains(character));
    if is_whole_word { word } else { "" }
}

/// If the arm fits any value, the pattern that does.
fn pattern_for_anything(arm: &MatchArm) -> Option<String> {
    arm.patterns.iter().find_map(|pattern| match pattern {
        Pattern::Name(name) => Some(name.clone()),
        Pattern::Anything => Some("_".to_string()),
        Pattern::Value(_) => None,
    })
}
