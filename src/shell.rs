//! What the shell remembers between statements: the current folder, environment
//! variables and ordinary variables.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::background::BackgroundTask;
use crate::env::Environment;
use crate::error::{ErrorKind, Result, ResultWithoutPlace};
use crate::exec;
use crate::streams::Stream;
use crate::value::Value;

/// How much memory function calls inside each other can use. A thread only takes
/// what it needs of it. The usual 1 to 8 MB would be too little for the depth
/// that `DEEPEST_CALL` in `src/eval/calls.rs` allows.
pub const STACK_SIZE: usize = 256 * 1024 * 1024;

/// The state of a running shell. Every part of the evaluator works on it.
///
/// A clone is an independent copy: `spawn` and `parallel` give one to the code
/// they run, so it can't disturb the rest.
#[derive(Clone)]
pub struct Shell {
    /// Where `cd` went. The process also has a current folder, but only one for all
    /// its threads: a `cd` inside `spawn { ... }` would move the whole shell.
    pub current_folder: PathBuf,
    /// `env.HOME`, `env.PATH`... Every program we start receives these.
    pub environment: Environment,
    /// `x = 5`
    pub variables: Variables,
    /// How many function calls we are inside of.
    pub call_depth: usize,
    /// Where commands write, unless they say something else with `> file`.
    pub output: Stream,
    pub errors: Stream,
    /// Whether we are inside a `try`, which needs a copy of what programs write as errors.
    pub keeps_errors: bool,
    /// The `spawn` that this shell belongs to, or `None` for the main shell.
    pub task: Option<Arc<BackgroundTask>>,
}

impl Shell {
    pub fn new() -> Shell {
        Shell {
            // It fails if the folder was deleted. `.` then gives an error when it is used.
            current_folder: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            environment: Environment::from_current_process(),
            variables: Variables::default(),
            call_depth: 0,
            output: Stream::Output,
            errors: Stream::Errors,
            keeps_errors: false,
            task: None,
        }
    }

    /// Where a path written in the code is, starting from the current folder.
    ///
    /// `impl AsRef<Path>` accepts anything that can be a path, like a `String`.
    pub fn find_path(&self, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        if path.as_os_str().is_empty() {
            // It stays empty, which is an error for whoever uses it. Otherwise an
            // empty variable would mean the current folder: `cd $target; rm -r *`.
            return PathBuf::new();
        }
        self.current_folder.join(path)
    }

    /// Runs `run` with other streams, and puts the current ones back.
    pub fn with_streams<Content>(
        &mut self,
        output: Stream,
        errors: Stream,
        run: impl FnOnce(&mut Shell) -> Result<Content>,
    ) -> Result<Content> {
        let old_output = std::mem::replace(&mut self.output, output);
        let old_errors = std::mem::replace(&mut self.errors, errors);
        let content = run(self);
        self.output = old_output;
        self.errors = old_errors;
        content
    }

    /// Fails if the code has to stop now: after Ctrl+C or, in the background,
    /// after `kill()`. Anything that can take long calls it from time to time.
    pub fn check_interrupted(&self) -> ResultWithoutPlace<()> {
        let has_to_stop = match &self.task {
            Some(task) => task.is_killed(),
            None => exec::was_interrupted(),
        };
        if has_to_stop {
            Err(ErrorKind::Interrupted)
        } else {
            Ok(())
        }
    }
}

/// Variables by name.
///
/// `Arc` shares one map between several owners, so copying it costs nothing
/// however much data it holds. The map is only copied for real when someone
/// changes it while it is shared (`Arc::make_mut`).
pub type SharedVariables = Arc<HashMap<String, Value>>;

/// The variables that code can see right now.
///
/// The rules are the ones of Python. A function has its own variables, which end
/// with the call. It can read the global ones, but assigning to a name inside it
/// creates a variable of its own. `if`, `for` and other blocks don't have their own.
#[derive(Clone, Default)]
pub struct Variables {
    globals: SharedVariables,
    /// The variables of the running function, or `None` outside of functions.
    locals: Option<SharedVariables>,
}

impl Variables {
    pub fn get(&self, name: &str) -> Option<&Value> {
        let local = self.locals.as_ref().and_then(|locals| locals.get(name));
        local.or_else(|| self.globals.get(name))
    }

    /// The name of every variable, sorted.
    pub fn names(&self) -> BTreeSet<&str> {
        let mut names = BTreeSet::new();
        for scope in [Some(&self.globals), self.locals.as_ref()].into_iter().flatten() {
            names.extend(scope.keys().map(String::as_str));
        }
        names
    }

    /// The variable, to change a part of it in place, as in `user.name = "Ada"`.
    ///
    /// Inside a function, a global variable is copied into the function first.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        let value = self.get(name)?;
        if let Some(locals) = &self.locals
            && !locals.contains_key(name)
        {
            self.set(name, value.clone());
        }
        self.current_scope().get_mut(name)
    }

    /// Creates or replaces a variable.
    pub fn set(&mut self, name: &str, value: Value) {
        self.current_scope().insert(name.to_string(), value);
    }

    /// Where new variables go: the running function, or else the global variables.
    fn current_scope(&mut self) -> &mut HashMap<String, Value> {
        let scope = self.locals.as_mut().unwrap_or(&mut self.globals);
        Arc::make_mut(scope)
    }

    /// The variables a new function must remember: those of the function that
    /// creates it. Global ones are not included, because they are always visible.
    pub fn to_capture(&self) -> SharedVariables {
        self.locals.clone().unwrap_or_default()
    }

    /// Starts a function call with these variables. Returns those of the caller,
    /// which [`Variables::leave_function`] needs to go back.
    pub fn enter_function(&mut self, locals: SharedVariables) -> Option<SharedVariables> {
        self.locals.replace(locals)
    }

    pub fn leave_function(&mut self, caller_locals: Option<SharedVariables>) {
        self.locals = caller_locals;
    }
}
