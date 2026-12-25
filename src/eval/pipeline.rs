//! Runs pipelines: `ls -la | grep Cargo`, `ls | filter(f => f.size > 1mb)`.

use std::fs::{File, OpenOptions};
use std::sync::Arc;

use super::{calls, evaluate};
use crate::ast::{Command, Expression, ExpressionKind, Pipeline, Redirection, RedirectionKind, Stage};
use crate::builtins::{self, BuiltinCall};
use crate::error::{ErrorKind, Result, Span, system_reason};
use crate::exec::{self, RunningProgram};
use crate::expand;
use crate::shell::Shell;
use crate::streams::{Capture, Stream};
use crate::table;
use crate::value::{ByteStream, CommandOutput, PipelineData, Value};

/// Runs a pipeline and prints what its last stage gives.
pub fn run_pipeline(pipeline: &Pipeline, shell: &mut Shell) -> Result<()> {
    if !shell.keeps_errors {
        return run_and_print(pipeline, shell);
    }

    // Inside a `try`, the errors are shown as usual, and also kept for `err.stderr`.
    let (errors, capture) = start_capture(Some(shell.errors.clone()), first_span(pipeline))?;
    let output = shell.output.clone();
    let mut result = shell.with_streams(output, errors, |shell| run_and_print(pipeline, shell));
    if let Err(error) = &mut result
        && let ErrorKind::CommandFailed { stderr, .. } = &mut error.kind
        && stderr.is_empty()
    {
        *stderr = capture.finish_soon();
    }
    result
}

fn run_and_print(pipeline: &Pipeline, shell: &mut Shell) -> Result<()> {
    with_redirections(&pipeline.redirections, shell, |input, shell| {
        run_stages(&pipeline.stages, input, shell, |value, span, shell| {
            print_value(&value, span, shell)
        })
    })?;
    Ok(())
}

/// Runs a pipeline and returns what its last stage gives. `None` when that is an
/// external program, which writes its output by itself.
pub fn run_for_value(pipeline: &Pipeline, shell: &mut Shell) -> Result<Option<Value>> {
    let writes_to_file = |redirection: &Redirection| {
        matches!(
            redirection.kind,
            RedirectionKind::Output | RedirectionKind::AppendOutput | RedirectionKind::All
        )
    };
    if pipeline.redirections.iter().any(writes_to_file) {
        run_and_print(pipeline, shell)?;
        return Ok(None);
    }
    with_redirections(&pipeline.redirections, shell, |input, shell| {
        run_stages(&pipeline.stages, input, shell, |value, _, _| Ok(value))
    })
}

/// `$(pipeline)`: what the pipeline gives, instead of printing it.
///
/// A list or a table from a built-in stays as it is. Text comes with details: the
/// exit code and the errors. A command that fails is not an error yet: see
/// [`Value::without_details`].
pub fn capture_output(pipeline: &Pipeline, span: Span, shell: &mut Shell) -> Result<Value> {
    let (output, output_capture) = start_capture(None, span)?;
    let (errors, errors_capture) = start_capture(Some(shell.errors.clone()), span)?;
    let result = shell.with_streams(output, errors, |shell| run_for_value(pipeline, shell));
    shell.check_interrupted().map_err(|kind| kind.at(span))?;

    let printed = output_capture.finish();
    let stderr = errors_capture.finish_soon();
    let (stdout, failure) = match result {
        Ok(None | Some(Value::Null)) => (printed, None),
        Ok(Some(Value::String(text))) => (text, None),
        Ok(Some(value)) => {
            show_printed_text(printed, span, shell)?;
            return Ok(value);
        }
        Err(error) => match error.kind {
            ErrorKind::CommandFailed { name, exit_code, .. } => (printed, Some((name, exit_code))),
            _ => return Err(error),
        },
    };
    Ok(Value::CommandOutput(CommandOutput {
        stdout,
        stderr,
        failure,
    }))
}

/// Runs the command of a function like `file => wc -l $file`. The function gives
/// what the command prints, or `null` if it prints nothing.
pub fn run_function_command(pipeline: &Pipeline, shell: &mut Shell) -> Result<Value> {
    let (output, capture) = start_capture(None, first_span(pipeline))?;
    let errors = shell.errors.clone();
    let value = shell.with_streams(output, errors, |shell| run_for_value(pipeline, shell))?;
    let printed = capture.finish();
    match value {
        Some(value) if value != Value::Null => {
            show_printed_text(printed, first_span(pipeline), shell)?;
            Ok(value)
        }
        _ if printed.is_empty() => Ok(Value::Null),
        _ => Ok(Value::String(printed)),
    }
}

/// Runs the stages at the same time, each feeding the next one. If the last one
/// gives a value, `use_value` receives it before the programs have ended: in
/// `tail -f log | first 3`, `tail` only ends after `first` has what it wants.
fn run_stages<Used>(
    stages: &[Stage],
    input: Option<PipelineData>,
    shell: &mut Shell,
    use_value: impl FnOnce(Value, Span, &mut Shell) -> Result<Used>,
) -> Result<Option<Used>> {
    let mut running = Vec::new();
    let result = match start_stages(stages, input, &mut running, shell) {
        Ok(Some((value, span))) => use_value(value, span, shell).map(Some),
        Ok(None) => Ok(None),
        Err(error) => Err(error),
    };
    match result {
        Ok(used) => {
            exec::wait_for_all(running, shell)?;
            Ok(used)
        }
        Err(error) => {
            exec::stop_all(running, shell);
            Err(error)
        }
    }
}

/// Starts each stage, adding the external programs to `running`. Returns the value
/// of the last stage and its place, or `None` if it is a program.
fn start_stages(
    stages: &[Stage],
    input: Option<PipelineData>,
    running: &mut Vec<RunningProgram>,
    shell: &mut Shell,
) -> Result<Option<(Value, Span)>> {
    // What the previous stage gives to the next one.
    let mut data = input;

    for (index, stage) in stages.iter().enumerate() {
        shell.check_interrupted().map_err(|kind| kind.at(stage_span(stage)))?;
        let is_last = index == stages.len() - 1;
        // `take` moves the data out and leaves `None` in its place.
        let input = data.take();
        let started = if is_last {
            start_stage(stage, input, false, shell)?
        } else {
            start_middle_stage(stage, input, shell)?
        };
        match started {
            Started::Finished(value) if is_last => return Ok(Some((value, stage_span(stage)))),
            Started::Finished(value) => data = Some(PipelineData::Value(value)),
            Started::Running(mut program) => {
                data = program.take_output();
                running.push(program);
            }
        }
    }
    Ok(None)
}

/// A stage that was started.
enum Started {
    /// A built-in or a function, which has already done its work.
    Finished(Value),
    /// An external program.
    Running(RunningProgram),
}

/// Starts a stage that feeds another one.
///
/// A function can print, and it can return a value. In `report() | grep error`,
/// the next stage receives the value or, without one, what the function printed.
fn start_middle_stage(stage: &Stage, input: Option<PipelineData>, shell: &mut Shell) -> Result<Started> {
    if !calls::is_user_function(stage, shell) {
        return start_stage(stage, input, true, shell);
    }
    let (output, capture) = start_capture(None, stage_span(stage))?;
    let errors = shell.errors.clone();
    let started = shell.with_streams(output, errors, |shell| start_stage(stage, input, true, shell));
    let printed = capture.finish();
    match started? {
        Started::Finished(Value::Null) => Ok(Started::Finished(Value::String(printed))),
        started => {
            show_printed_text(printed, stage_span(stage), shell)?;
            Ok(started)
        }
    }
}

fn start_stage(
    stage: &Stage,
    input: Option<PipelineData>,
    feeds_next_stage: bool,
    shell: &mut Shell,
) -> Result<Started> {
    match stage {
        Stage::Expression(expression) => evaluate_stage(expression, input, shell).map(Started::Finished),
        Stage::Command(command) => run_command(command, input, feeds_next_stage, shell),
    }
}

/// A stage like `filter(f => f.size > 1mb)`, which reads `input`, or a value to
/// start with, like `$files`.
fn evaluate_stage(expression: &Expression, input: Option<PipelineData>, shell: &mut Shell) -> Result<Value> {
    if input.is_none() {
        return evaluate(expression, shell);
    }
    if let ExpressionKind::Call { function, arguments } = &expression.kind {
        let value = calls::evaluate_call(function, arguments, input, expression.span, shell)?;
        return value.without_details().map_err(|kind| kind.at(expression.span));
    }
    let message = "this is a value, so it can't read what comes from `|`. Put it first".to_string();
    Err(ErrorKind::Message(message).at(expression.span))
}

/// Runs `name argument argument`: a function of the user, a built-in or a program.
fn run_command(
    command: &Command,
    input: Option<PipelineData>,
    feeds_next_stage: bool,
    shell: &mut Shell,
) -> Result<Started> {
    // A single word can stand for several arguments, like `*.log`.
    let mut words = expand::expand_word(&command.name, shell)?;
    if words.is_empty() {
        let message = "there is no command to run: the list is empty".to_string();
        return Err(ErrorKind::Message(message).at(command.name.span));
    }
    for argument in &command.arguments {
        words.extend(expand::expand_word(argument, shell)?);
    }
    let name = expand::text_in_command(&words.remove(0));

    if let Some(Value::Function(function)) = shell.variables.get(&name) {
        let function = function.clone();
        let value = calls::call_with_input(&function, input, words, shell).map_err(|kind| kind.at(command.span))?;
        return Ok(Started::Finished(value));
    }
    if let Some(builtin) = builtins::find(&name, &words) {
        let call = BuiltinCall {
            arguments: words,
            input,
            shell,
        };
        let value = (builtin.run)(call).map_err(|kind| kind.at(command.span))?;
        return Ok(Started::Finished(value));
    }

    let arguments = expand::to_program_arguments(&words).map_err(|kind| kind.at(command.span))?;
    match exec::start_program(&name, &arguments, input, feeds_next_stage, shell, command) {
        Ok(program) => Ok(Started::Running(program)),
        // Someone who types `x` to see a variable gets a better answer.
        Err(error)
            if error.kind == ErrorKind::CommandNotFound(name.clone()) && shell.variables.get(&name).is_some() =>
        {
            Err(ErrorKind::VariableAsCommand(name).at(error.span))
        }
        Err(error) => Err(error),
    }
}

// --- Redirections ---

/// Opens the files of the redirections and runs `run` with them. It receives what
/// `< file` reads.
fn with_redirections<Content>(
    redirections: &[Redirection],
    shell: &mut Shell,
    run: impl FnOnce(Option<PipelineData>, &mut Shell) -> Result<Content>,
) -> Result<Content> {
    let mut input = None;
    let mut output = shell.output.clone();
    let mut errors = shell.errors.clone();
    for Redirection { kind, file } in redirections {
        let path = match expand::expand_word(file, shell)?.as_slice() {
            [path] => expand::text_in_command(path),
            _ => return Err(ErrorKind::Message("expected a single file".to_string()).at(file.span)),
        };
        let real_path = shell.find_path(&path);
        let opened = match kind {
            RedirectionKind::Input => File::open(real_path),
            RedirectionKind::AppendOutput => OpenOptions::new().append(true).create(true).open(real_path),
            RedirectionKind::Output | RedirectionKind::Errors | RedirectionKind::All => File::create(real_path),
        };
        let opened =
            opened.map_err(|error| ErrorKind::Message(format!("{path}: {}", system_reason(&error))).at(file.span))?;
        if let RedirectionKind::Input = kind {
            input = Some(PipelineData::ByteStream(ByteStream::File(opened)));
            continue;
        }
        let stream = Stream::File(Arc::new(opened));
        match kind {
            RedirectionKind::Errors => errors = stream,
            RedirectionKind::All => {
                output = stream.clone();
                errors = stream;
            }
            _ => output = stream,
        }
    }
    shell.with_streams(output, errors, |shell| run(input, shell))
}

fn start_capture(also_to: Option<Stream>, span: Span) -> Result<(Stream, Capture)> {
    Capture::start(also_to).map_err(|error| ErrorKind::Message(format!("can't collect the output: {error}")).at(span))
}

/// A function can print and also return a value. The value is the result, so the
/// text that we collected meanwhile goes where it would have gone.
fn show_printed_text(printed: String, span: Span, shell: &Shell) -> Result<()> {
    if printed.is_empty() {
        return Ok(());
    }
    print_value(&Value::String(printed), span, shell)
}

/// Prints the result of a pipeline.
fn print_value(value: &Value, span: Span, shell: &Shell) -> Result<()> {
    let printed = match (value, &shell.output) {
        // `spawn { ... }` alone has nothing to show.
        (Value::Process(_), _) => Ok(()),
        (value, Stream::Output) => table::print(value),
        (value, stream) => stream.write(table::render(value, false).as_bytes()),
    };
    printed.map_err(|error| ErrorKind::Message(format!("can't print the result: {}", system_reason(&error))).at(span))
}

fn stage_span(stage: &Stage) -> Span {
    match stage {
        Stage::Command(command) => command.span,
        Stage::Expression(expression) => expression.span,
    }
}

fn first_span(pipeline: &Pipeline) -> Span {
    stage_span(&pipeline.stages[0])
}
