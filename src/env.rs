//! The environment variables of the shell, like `PATH` and `HOME`.
//!
//! The shell keeps its own copy instead of changing the ones of its process:
//! changing those is unsafe while other threads run. Every command we start
//! receives this copy.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// The names and values. An `OsString` is text from the operating system,
/// which (unlike a normal `String`) may not be valid UTF-8.
#[derive(Clone)]
pub struct Environment {
    pub variables: BTreeMap<OsString, OsString>,
}

impl Environment {
    /// Copies the variables the shell was started with.
    pub fn from_current_process() -> Environment {
        Environment {
            variables: std::env::vars_os().collect(),
        }
    }

    /// The value of a variable, or `None` when it isn't set.
    pub fn get(&self, name: &str) -> Option<&OsString> {
        self.variables.get(OsStr::new(name))
    }

    /// Creates or replaces a variable.
    pub fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.variables.insert(name.into(), value.into());
    }

    pub fn remove(&mut self, name: &str) {
        self.variables.remove(OsStr::new(name));
    }

    /// The user's home folder: `HOME` on Linux and macOS, `USERPROFILE` on Windows.
    pub fn home_folder(&self) -> Option<PathBuf> {
        self.get("HOME").or_else(|| self.get("USERPROFILE")).map(PathBuf::from)
    }
}
