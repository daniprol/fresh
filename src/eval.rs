//! Runs the syntax tree.
//!
//! A failing command is an error, like an exception: it stops the script (or the
//! rest of the line, at the prompt). So `cd build; rm -r *` never deletes the
//! wrong files because the `cd` failed.

use std::io::Write;

use crate::ast::{Command, Pipeline, Program, Statement};
use crate::builtins::{self, BuiltinCall};
use crate::env::Environment;
use crate::error::{ErrorKind, Result};
use crate::exec::{self, Output, RunningProgram};
use crate::expand::expand_word;
use crate::value::{PipelineData, Value};

/// Runs every statement in order, up to the first one that fails.
pub fn run_program(program: &Program, environment: &mut Environment) -> Result<()> {
    exec::forget_interruption();
    for statement in &program.statements {
        match statement {
            Statement::Pipeline(pipeline) => run_pipeline(pipeline, environment)?,
        }
    }
    Ok(())
}

/// Runs the stages of a pipeline at the same time, each feeding the next one.
fn run_pipeline(pipeline: &Pipeline, environment: &mut Environment) -> Result<()> {
    let mut running = Vec::new();
    match start_stages(&pipeline.stages, &mut running, environment) {
        Ok(()) => exec::wait_for_all(running),
        Err(error) => {
            exec::stop_all(running);
            Err(error)
        }
    }
}

/// Starts each stage, adding the external programs to `running`.
fn start_stages(stages: &[Command], running: &mut Vec<RunningProgram>, environment: &mut Environment) -> Result<()> {
    // What the previous stage gives to the next one.
    let mut data: Option<PipelineData> = None;

    for (index, command) in stages.iter().enumerate() {
        let is_last = index == stages.len() - 1;
        let mut arguments = expand_word(&command.name, environment);
        for word in &command.arguments {
            arguments.extend(expand_word(word, environment));
        }
        let name = arguments.remove(0);

        // `take` moves the data out and leaves `None` in its place.
        let input = data.take();
        if let Some(builtin) = builtins::find(&name, &arguments) {
            let call = BuiltinCall {
                arguments: arguments.into_iter().map(Value::String).collect(),
                input,
                environment,
            };
            let value = (builtin.run)(call).map_err(|kind| kind.at(command.span))?;
            if is_last {
                // Not `print!`, which would crash the shell if the output is closed.
                write!(std::io::stdout(), "{}", value.to_lines())
                    .map_err(|error| ErrorKind::Builtin(format!("{name}: {error}")).at(command.span))?;
            } else {
                data = Some(PipelineData::Value(value));
            }
        } else {
            let output = if is_last { Output::Terminal } else { Output::NextStage };
            let mut program = exec::start_program(&name, &arguments, input, output, environment, command.span)?;
            data = program.take_output();
            running.push(program);
        }
    }
    Ok(())
}
