//! Runs code in the background: `server = spawn { npm run dev }`.
//!
//! The block runs in a thread, on a copy of the shell. Its programs are kept in a
//! list, so that `server.kill()` can end them.

use std::fmt;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::error::{ErrorKind, Result, ResultWithoutPlace};
use crate::exec;
use crate::shell::Shell;
use crate::streams::Stream;

/// How long a program has to end by itself after being asked to.
const TIME_TO_END: Duration = Duration::from_secs(2);

/// Every task that was started and may still be running.
static TASKS: Mutex<Vec<Arc<BackgroundTask>>> = Mutex::new(Vec::new());

/// The code of one `spawn`.
pub struct BackgroundTask {
    state: Mutex<State>,
    /// Wakes up the threads that wait for the task to end.
    ended: Condvar,
}

#[derive(Default)]
struct State {
    has_ended: bool,
    /// Whether `kill()` was called.
    is_killed: bool,
    /// The process ids of its running programs.
    programs: Vec<u32>,
    /// What made it fail, if it did.
    failure: Option<ErrorKind>,
}

/// Starts `run` in the background, on a copy of the shell.
pub fn start(shell: &Shell, run: impl FnOnce(&mut Shell) -> Result<()> + Send + 'static) -> Arc<BackgroundTask> {
    let task = Arc::new(BackgroundTask {
        state: Mutex::default(),
        ended: Condvar::new(),
    });
    let mut shell = shell.clone();
    shell.task = Some(task.clone());
    // Inside `$(...)`, the output is collected until everything has ended, but
    // this may never end.
    if let Stream::Pipe(_) = shell.output {
        shell.output = Stream::Output;
    }
    if let Stream::Pipe(_) = shell.errors {
        shell.errors = Stream::Errors;
    }
    shell.keeps_errors = false;

    let mut tasks = lock(&TASKS);
    tasks.retain(|task| !task.has_ended());
    tasks.push(task.clone());

    let thread_task = task.clone();
    let thread = std::thread::Builder::new().stack_size(crate::shell::STACK_SIZE);
    let started = thread.spawn(move || {
        let failure = match run(&mut shell).map_err(|error| error.kind) {
            // `exit` only ends this block, not the whole shell.
            Ok(()) | Err(ErrorKind::Exit(0)) => None,
            Err(ErrorKind::Exit(exit_code)) => Some(ErrorKind::CommandFailed {
                name: "`exit`".to_string(),
                exit_code,
                stderr: String::new(),
            }),
            Err(failure) => Some(failure),
        };
        thread_task.end(failure);
    });
    if let Err(error) = started {
        task.end(Some(ErrorKind::Message(format!("can't start a thread: {error}"))));
    }
    task
}

/// Ends all the tasks. The shell calls it before it closes, so that a script
/// never leaves a server running.
pub fn kill_all() {
    // Taken out of the list first, so that it isn't locked while we wait.
    let tasks = std::mem::take(&mut *lock(&TASKS));
    for task in tasks {
        task.kill();
    }
}

impl BackgroundTask {
    /// Ends the programs of the task. It asks them first, and forces the ones that
    /// are still there after a while.
    pub fn kill(&self) {
        let mut state = lock(&self.state);
        state.is_killed = true;
        for program in &state.programs {
            exec::ask_to_end(*program);
        }
        let start = Instant::now();
        while !state.has_ended && start.elapsed() < TIME_TO_END {
            state = self.wait_a_moment(state);
        }
        for program in &state.programs {
            exec::force_to_end(*program);
        }
    }

    /// Waits until the task has ended. Fails if the task failed, or if `shell` is
    /// interrupted.
    pub fn wait(&self, shell: &Shell) -> ResultWithoutPlace<()> {
        let mut state = lock(&self.state);
        while !state.has_ended {
            shell.check_interrupted()?;
            state = self.wait_a_moment(state);
        }
        match state.failure.take() {
            Some(failure) => Err(failure),
            None => Ok(()),
        }
    }

    pub fn is_killed(&self) -> bool {
        lock(&self.state).is_killed
    }

    fn has_ended(&self) -> bool {
        lock(&self.state).has_ended
    }

    /// Keeps a program of the task, to be able to end it.
    pub fn add_program(&self, id: u32) {
        let mut state = lock(&self.state);
        state.programs.push(id);
        // `kill()` may have been called while the program was starting.
        if state.is_killed {
            exec::force_to_end(id);
        }
    }

    /// Forgets a program that has ended. Its id could soon belong to another one.
    pub fn remove_program(&self, id: u32) {
        lock(&self.state).programs.retain(|program| *program != id);
    }

    fn end(&self, failure: Option<ErrorKind>) {
        let mut state = lock(&self.state);
        state.has_ended = true;
        if !state.is_killed {
            // Nobody may be waiting for the task, so the error is always shown.
            if let Some(failure) = &failure {
                eprintln!("fresh: in the background: {failure}");
            }
            state.failure = failure;
        }
        self.ended.notify_all();
    }

    /// Unlocks the state until the task ends, or for a short time.
    fn wait_a_moment<'task>(&self, state: MutexGuard<'task, State>) -> MutexGuard<'task, State> {
        let moment = Duration::from_millis(50);
        match self.ended.wait_timeout(state, moment) {
            Ok((state, _)) => state,
            Err(poisoned) => poisoned.into_inner().0,
        }
    }
}

/// Locks a value that several threads use. If another thread crashed while it had
/// the lock, the value is still good enough for us.
fn lock<Content>(mutex: &Mutex<Content>) -> MutexGuard<'_, Content> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Two values are the same task only if they come from the same `spawn`.
impl PartialEq for BackgroundTask {
    fn eq(&self, other: &BackgroundTask) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Debug for BackgroundTask {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "BackgroundTask")
    }
}
