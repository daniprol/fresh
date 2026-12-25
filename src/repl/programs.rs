//! Finds the commands that can run: the built-in ones, and the programs in the
//! folders of the `PATH` variable.
//!
//! Nothing is remembered between calls, so a program works in the prompt as soon
//! as it is installed.

use std::collections::BTreeSet;
use std::env::consts::EXE_SUFFIX; // `.exe` on Windows, and empty elsewhere.
use std::path::{Path, PathBuf};

use crate::builtins;
use crate::expand::split_home_folder;
use crate::shell::Shell;

/// Whether a command with this name, or a program at this path, exists.
pub fn command_exists(name: &str, shell: &Shell) -> bool {
    // A name with a `/` is a path, like `./build.sh`. It isn't searched in `PATH`.
    if name.contains('/') {
        return is_program(&find_path_from_home(name, shell));
    }
    let file_name = format!("{name}{EXE_SUFFIX}");
    builtins::names().any(|builtin| builtin == name)
        || program_folders(shell)
            .iter()
            .any(|folder| is_program(&folder.join(&file_name)))
}

/// The commands whose name starts with `prefix`, sorted and without repetitions.
pub fn commands_starting_with(prefix: &str, shell: &Shell) -> BTreeSet<String> {
    let mut commands = BTreeSet::new();
    for name in builtins::names() {
        if name.starts_with(prefix) {
            commands.insert(name.to_string());
        }
    }
    for folder in program_folders(shell) {
        // `PATH` often lists folders that don't exist.
        let Ok(files) = folder.read_dir() else { continue };
        for file in files.flatten() {
            let file_name = file.file_name();
            let Some(name) = file_name.to_str().and_then(|name| name.strip_suffix(EXE_SUFFIX)) else {
                continue;
            };
            if name.starts_with(prefix) && is_program(&file.path()) {
                commands.insert(name.to_string());
            }
        }
    }
    commands
}

/// Where a path is. It can start with `~`.
pub fn find_path_from_home(path: &str, shell: &Shell) -> PathBuf {
    match split_home_folder(path, &shell.environment) {
        Some((home, after_tilde)) => PathBuf::from(home + after_tilde),
        None => shell.find_path(path),
    }
}

/// Whether this file exists and can be run.
pub fn is_program(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The three "x" permissions: for the owner, the group and everyone else.
        let can_run = metadata.permissions().mode() & 0o111 != 0;
        metadata.is_file() && can_run
    }
    #[cfg(not(unix))]
    {
        metadata.is_file() && path.to_string_lossy().ends_with(EXE_SUFFIX)
    }
}

/// The folders in the `PATH` variable.
fn program_folders(shell: &Shell) -> Vec<PathBuf> {
    match shell.environment.get("PATH") {
        Some(path) => std::env::split_paths(path).collect(),
        None => Vec::new(),
    }
}
