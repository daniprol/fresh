//! Runs external programs: starting them, connecting their pipes, waiting for
//! them, and surviving Ctrl+C.

use std::io::{ErrorKind as IoErrorKind, Write};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ast::Command;
use crate::env::Environment;
use crate::error::{ErrorKind, Result, Span};
use crate::value::PipelineData;

/// Unix reports a program killed by a signal as 128 plus the signal's number.
const SIGNAL_EXIT_CODE: i32 = 128;
/// SIGPIPE: the program was writing to a pipe that nobody reads any more.
const CLOSED_PIPE_EXIT_CODE: i32 = SIGNAL_EXIT_CODE + 13;

/// Ended by SIGINT, the signal of Ctrl+C.
pub const INTERRUPTED_EXIT_CODE: i32 = SIGNAL_EXIT_CODE + 2;

/// Whether Ctrl+C was pressed. It is a global variable because the handler runs
/// in another thread, and an "atomic" is one that threads can share safely.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// An external program that was started and may still be running.
pub struct RunningProgram {
    name: String,
    /// Where its command is in the source code, for error messages.
    span: Span,
    process: Child,
    /// Whether a later stage reads its output.
    feeds_next_stage: bool,
}

/// Where the output of a program goes.
pub enum Output {
    /// Straight to the terminal (or wherever the shell's own output goes).
    Terminal,
    /// Into a pipe, for the next stage.
    NextStage,
}

/// Starts a program without waiting for it to finish.
///
/// `input` is what the previous stage gives it, or `None` for the first stage,
/// which reads from the terminal. `command` is its place in the code, for errors.
pub fn start_program(
    name: &str,
    arguments: &[String],
    input: Option<PipelineData>,
    output: Output,
    environment: &Environment,
    command: &Command,
) -> Result<RunningProgram> {
    let mut process = std::process::Command::new(name);
    process.args(arguments);
    process.env_clear().envs(&environment.variables);
    let feeds_next_stage = matches!(output, Output::NextStage);
    if feeds_next_stage {
        process.stdout(Stdio::piped());
    }

    let mut text_input = None;
    match input {
        None => {}
        // The operating system connects both programs directly: the data never
        // passes through the shell.
        Some(PipelineData::ByteStream(stream)) => {
            process.stdin(stream);
        }
        Some(PipelineData::Value(value)) => {
            process.stdin(Stdio::piped());
            text_input = Some(value.to_lines());
        }
    }

    let mut process = process
        .spawn()
        .map_err(|error| start_error(name, &error).at(command.name.span))?;

    if let (Some(text), Some(mut stdin)) = (text_input, process.stdin.take()) {
        // A pipe holds little data, so writing blocks until the program reads.
        // Doing it in another thread lets the next stages start meanwhile.
        std::thread::spawn(move || {
            // An error means the program stopped reading early, like `head`. That's fine.
            let _ = stdin.write_all(text.as_bytes());
        });
    }

    Ok(RunningProgram {
        name: name.to_string(),
        span: command.span,
        process,
        feeds_next_stage,
    })
}

/// Explains why a program could not be started.
fn start_error(name: &str, error: &std::io::Error) -> ErrorKind {
    if error.kind() == IoErrorKind::NotFound {
        return ErrorKind::CommandNotFound(name.to_string());
    }
    let reason = if std::path::Path::new(name).is_dir() {
        "it is a folder (use `cd` to go there)".to_string()
    } else {
        error.to_string()
    };
    ErrorKind::CannotRun {
        name: name.to_string(),
        reason,
    }
}

impl RunningProgram {
    /// The running output of a program started with [`Output::NextStage`].
    pub fn take_output(&mut self) -> Option<PipelineData> {
        self.process.stdout.take().map(PipelineData::ByteStream)
    }
}

/// Waits for all the programs of a pipeline. It fails if any of them failed.
///
/// When several failed, the error is about the last one.
pub fn wait_for_all(programs: Vec<RunningProgram>) -> Result<()> {
    let mut result = Ok(());
    for mut program in programs {
        let status = program.process.wait().map_err(|error| {
            let reason = error.to_string();
            let name = program.name.clone();
            ErrorKind::CannotRun { name, reason }.at(program.span)
        })?;
        let exit_code = exit_code(status);

        // In `yes | head -1`, `head` stops reading and that ends `yes`. This is
        // how pipes are meant to work, not a failure.
        let was_cut_short = program.feeds_next_stage && exit_code == CLOSED_PIPE_EXIT_CODE;

        if exit_code != 0 && !was_cut_short {
            let name = program.name;
            result = Err(ErrorKind::CommandFailed { name, exit_code }.at(program.span));
        }
    }
    result
}

/// Ends the programs of a pipeline that can't be completed.
pub fn stop_all(programs: Vec<RunningProgram>) {
    for mut program in programs {
        // Both can only fail when the program has already ended.
        let _ = program.process.kill();
        let _ = program.process.wait();
    }
}

fn exit_code(status: ExitStatus) -> i32 {
    // `#[cfg(unix)]` compiles the next block only on Linux and macOS: Windows has no signals.
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return SIGNAL_EXIT_CODE + signal;
        }
    }
    status.code().unwrap_or(1)
}

/// Makes Ctrl+C end the running program but not the shell.
///
/// The terminal sends Ctrl+C (the SIGINT signal) to the shell and to the program
/// it is running. Having a handler, whatever it does, keeps the shell alive.
/// Programs don't inherit handlers, so Ctrl+C still ends them. A script then
/// stops too, because the program it was running failed.
///
/// Work inside the shell itself has to look at [`was_interrupted`].
pub fn survive_ctrl_c() {
    if let Err(error) = ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::Relaxed)) {
        eprintln!("fresh: Ctrl+C will also close the shell: {error}");
    }
}

/// Whether Ctrl+C was pressed since the last [`forget_interruption`].
pub fn was_interrupted() -> bool {
    INTERRUPTED.load(Ordering::Relaxed)
}

/// Starts afresh, so that an old Ctrl+C doesn't stop new work.
pub fn forget_interruption() {
    INTERRUPTED.store(false, Ordering::Relaxed);
}
