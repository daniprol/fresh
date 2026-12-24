//! Runs pipelines: `ls -la | grep Cargo`, `ls | filter(f => f.size > 1mb)`.

use std::io::Write;

use super::{calls, evaluate};
use crate::ast::{Command, Expression, ExpressionKind, Pipeline, Stage};
use crate::builtins::{self, BuiltinCall};
use crate::error::{ErrorKind, Result, Span};
use crate::exec::{self, Output, RunningProgram};
use crate::expand;
use crate::shell::Shell;
use crate::value::{PipelineData, Value};

/// Runs the stages of a pipeline at the same time, each feeding the next one,
/// and prints what the last one gives.
pub fn run_pipeline(pipeline: &Pipeline, shell: &mut Shell) -> Result<()> {
    let mut running = Vec::new();
    match start_stages(&pipeline.stages, &mut running, shell) {
        Ok(()) => exec::wait_for_all(running),
        Err(error) => {
            exec::stop_all(running);
            Err(error)
        }
    }
}

/// Starts each stage, adding the external programs to `running`.
fn start_stages(stages: &[Stage], running: &mut Vec<RunningProgram>, shell: &mut Shell) -> Result<()> {
    // What the previous stage gives to the next one.
    let mut data: Option<PipelineData> = None;

    for (index, stage) in stages.iter().enumerate() {
        let is_last = index == stages.len() - 1;
        // `take` moves the data out and leaves `None` in its place.
        let input = data.take();
        let (value, span) = match stage {
            Stage::Expression(expression) => (evaluate_stage(expression, input, shell)?, expression.span),
            Stage::Command(command) => {
                let output = if is_last { Output::Terminal } else { Output::NextStage };
                match run_command(command, input, output, shell)? {
                    Started::Finished(value) => (value, command.span),
                    Started::Running(mut program) => {
                        data = program.take_output();
                        running.push(program);
                        continue;
                    }
                }
            }
        };

        if is_last {
            print_value(&value, span)?;
        } else {
            data = Some(PipelineData::Value(value));
        }
    }
    Ok(())
}

/// Prints the result of a pipeline.
fn print_value(value: &Value, span: Span) -> Result<()> {
    // Not `print!`, which would crash the shell if the output is closed.
    write!(std::io::stdout(), "{}", value.to_lines())
        .map_err(|error| ErrorKind::Value(format!("can't print the result: {error}")).at(span))
}

/// A stage like `filter(f => f.size > 1mb)`, which reads `input`, or a value to
/// start with, like `$files`.
fn evaluate_stage(expression: &Expression, input: Option<PipelineData>, shell: &mut Shell) -> Result<Value> {
    if let ExpressionKind::Call { function, arguments } = &expression.kind {
        return calls::evaluate_call(function, arguments, input, expression.span, shell);
    }
    if input.is_some() {
        let message = "this is a value, so it can't read what comes from `|`. Put it first".to_string();
        return Err(ErrorKind::Value(message).at(expression.span));
    }
    evaluate(expression, shell)
}

/// A command that was started.
enum Started {
    /// A built-in, which has already done its work.
    Finished(Value),
    /// An external program.
    Running(RunningProgram),
}

fn run_command(
    command: &Command,
    input: Option<PipelineData>,
    output: Output,
    shell: &mut Shell,
) -> Result<Started> {
    // A single word can stand for several arguments, like `*.log`.
    let mut words = expand::expand_word(&command.name, shell)?;
    if words.is_empty() {
        let message = "there is no command to run: the list is empty".to_string();
        return Err(ErrorKind::Value(message).at(command.name.span));
    }
    for argument in &command.arguments {
        words.extend(expand::expand_word(argument, shell)?);
    }
    let name = expand::text_in_command(&words.remove(0));

    if let Some(builtin) = builtins::find(&name, &words) {
        let arguments = words;
        let call = BuiltinCall { arguments, input, shell };
        let value = (builtin.run)(call).map_err(|kind| kind.at(command.span))?;
        return Ok(Started::Finished(value));
    }

    let arguments = expand::to_program_arguments(&words).map_err(|kind| kind.at(command.span))?;
    let program = exec::start_program(&name, &arguments, input, output, &shell.environment, command)?;
    Ok(Started::Running(program))
}
