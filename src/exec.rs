//! Runs external programs: starting them, connecting their pipes, waiting for
//! them, and surviving Ctrl+C.

use std::io::{ErrorKind as IoErrorKind, Write};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ast::Command;
use crate::error::{ErrorKind, Result, Span, system_reason};
use crate::shell::Shell;
use crate::value::{ByteStream, PipelineData};

/// Unix reports a program killed by a signal as 128 plus the signal's number.
const SIGNAL_EXIT_CODE: i32 = 128;
/// SIGPIPE: the program was writing to a pipe that nobody reads any more.
const CLOSED_PIPE_EXIT_CODE: i32 = SIGNAL_EXIT_CODE + 13;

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

/// Starts a program without waiting for it to finish.
///
/// `input` is what the previous stage gives it, or `None` for the first stage,
/// which reads from the terminal. With `feeds_next_stage`, the output goes into a
/// pipe, and otherwise where the shell says. `command` is its place in the code, for errors.
pub fn start_program(
    name: &str,
    arguments: &[String],
    input: Option<PipelineData>,
    feeds_next_stage: bool,
    shell: &Shell,
    command: &Command,
) -> Result<RunningProgram> {
    let mut process = std::process::Command::new(name);
    process.args(arguments).current_dir(&shell.current_folder);
    process.env_clear().envs(&shell.environment.variables);
    let cannot_run = |error: std::io::Error| start_error(name, &error, shell).at(command.name.span);
    let output = if feeds_next_stage {
        Stdio::piped()
    } else {
        shell.output.to_stdio().map_err(cannot_run)?
    };
    process.stdout(output);
    process.stderr(shell.errors.to_stdio().map_err(cannot_run)?);
    if shell.task.is_some() {
        detach_from_terminal(&mut process);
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

    let mut process = process.spawn().map_err(cannot_run)?;
    if let Some(task) = &shell.task {
        task.add_program(process.id());
    }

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

/// Lets a background program run without the terminal: it can't read what the user
/// types, and Ctrl+C is not for it.
fn detach_from_terminal(process: &mut std::process::Command) {
    process.stdin(Stdio::null());
    // The terminal sends Ctrl+C to one group of programs, the one in front. In its
    // own group, a program can also be ended together with the ones it starts.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(process, 0);
}

/// Explains why a program could not be started.
fn start_error(name: &str, error: &std::io::Error, shell: &Shell) -> ErrorKind {
    let reason = if !shell.current_folder.is_dir() {
        "the current folder doesn't exist any more".to_string()
    } else if error.kind() == IoErrorKind::NotFound {
        return ErrorKind::CommandNotFound(name.to_string());
    } else if shell.find_path(name).is_dir() {
        "it is a folder (use `cd` to go there)".to_string()
    } else {
        system_reason(error)
    };
    ErrorKind::CannotRun {
        name: name.to_string(),
        reason,
    }
}

impl RunningProgram {
    /// The running output, if it feeds the next stage.
    pub fn take_output(&mut self) -> Option<PipelineData> {
        let output = self.process.stdout.take()?;
        Some(PipelineData::ByteStream(ByteStream::Program(output)))
    }
}

/// Waits for all the programs of a pipeline. It fails if any of them failed.
///
/// When several failed, the error is about the last one.
pub fn wait_for_all(programs: Vec<RunningProgram>, shell: &Shell) -> Result<()> {
    let mut result = Ok(());
    let ran_programs = !programs.is_empty();
    for mut program in programs {
        let status = program.process.wait().map_err(|error| {
            let reason = error.to_string();
            let name = program.name.clone();
            ErrorKind::CannotRun { name, reason }.at(program.span)
        })?;
        if let Some(task) = &shell.task {
            task.remove_program(program.process.id());
        }
        let exit_code = exit_code(status);

        // In `yes | head -1`, `head` stops reading and that ends `yes`. This is
        // how pipes are meant to work, not a failure.
        let was_cut_short = program.feeds_next_stage && exit_code == CLOSED_PIPE_EXIT_CODE;

        if exit_code != 0 && !was_cut_short {
            let name = program.name;
            let stderr = String::new();
            let kind = ErrorKind::CommandFailed {
                name,
                exit_code,
                stderr,
            };
            result = Err(kind.at(program.span));
        }
    }
    // Some programs use Ctrl+C for themselves, like the prompt of Python. If all of
    // them ended well, it wasn't meant for us.
    if ran_programs && result.is_ok() && shell.task.is_none() {
        forget_interruption();
    }
    result
}

/// Ends the programs of a pipeline that can't be completed.
pub fn stop_all(programs: Vec<RunningProgram>, shell: &Shell) {
    for mut program in programs {
        // Both can only fail when the program has already ended.
        let _ = program.process.kill();
        let _ = program.process.wait();
        if let Some(task) = &shell.task {
            task.remove_program(program.process.id());
        }
    }
}

/// Asks a background program, and the ones it started, to end.
pub fn ask_to_end(program: u32) {
    #[cfg(unix)]
    send_signal(program, nix::sys::signal::Signal::SIGTERM);
    #[cfg(windows)]
    force_to_end(program);
}

/// Ends a background program, and the ones it started, without asking.
pub fn force_to_end(program: u32) {
    #[cfg(unix)]
    send_signal(program, nix::sys::signal::Signal::SIGKILL);
    // `/T` includes the programs it started. It fails if they have already ended.
    #[cfg(windows)]
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/T", "/PID", &program.to_string()])
        .output();
}

/// Sends a signal to the group of a background program: see [`detach_from_terminal`].
#[cfg(unix)]
fn send_signal(program: u32, signal: nix::sys::signal::Signal) {
    let group = nix::unistd::Pid::from_raw(program as i32);
    // It fails if the programs have already ended, which is what we want.
    let _ = nix::sys::signal::killpg(group, signal);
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
