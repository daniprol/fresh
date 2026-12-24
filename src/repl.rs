//! The interactive shell: shows a prompt, reads a line, runs it, and repeats
//! (a "read-eval-print loop").

use rustyline::error::ReadlineError;
use rustyline::history::DefaultHistory;
use rustyline::validate::{ValidationContext, ValidationResult, Validator};
use rustyline::{Completer, Editor, Helper, Highlighter, Hinter};

use crate::env::Environment;
use crate::shell::Shell;
use crate::{eval, parser};

/// The file in the home folder that remembers the lines you typed.
const HISTORY_FILE: &str = ".fresh_history";

/// The exit code of a program that was ended with Ctrl+C.
const CTRL_C_EXIT_CODE: i32 = 130;

/// Runs the interactive shell until `exit` or Ctrl+D.
pub fn run(shell: &mut Shell) -> rustyline::Result<()> {
    let mut editor: Editor<LineHelper, DefaultHistory> = Editor::new()?;
    editor.set_helper(Some(LineHelper));

    let history_path = shell.environment.home_folder().map(|home| home.join(HISTORY_FILE));
    if let Some(path) = &history_path {
        // It fails the first time, when the file doesn't exist yet.
        let _ = editor.load_history(path);
    }

    let mut last_exit_code = 0;
    loop {
        let line = match editor.readline(&prompt(&shell.environment, last_exit_code)) {
            Ok(line) => line,
            // Ctrl+C drops the line and starts a new one.
            Err(ReadlineError::Interrupted) => continue,
            // Ctrl+D closes the shell.
            Err(ReadlineError::Eof) => return Ok(()),
            Err(error) => return Err(error),
        };
        if line.trim().is_empty() {
            continue;
        }

        editor.add_history_entry(&line)?;
        if let Some(path) = &history_path {
            // Saved before running, so the line isn't lost if it closes the
            // shell. Not being able to save it is no reason to stop working.
            let _ = editor.append_history(path);
        }
        last_exit_code = run_line(&line, shell);
    }
}

/// Runs one line and returns its exit code.
fn run_line(line: &str, shell: &mut Shell) -> i32 {
    let result = parser::parse(line).and_then(|program| eval::run_program(&program, shell));
    let Err(error) = result else {
        return 0;
    };
    let exit_code = error.exit_code();
    if exit_code == CTRL_C_EXIT_CODE {
        // The terminal shows `^C` where the cursor was. Leave that line behind.
        println!();
    } else {
        eprintln!("fresh: {}", error.kind);
    }
    exit_code
}

/// The prompt, like `~/code/fresh ❯ `. The arrow is red after a failure.
///
/// Returns it twice, without and with colors: the editor needs the plain one to
/// know how wide the prompt is.
fn prompt(environment: &Environment, last_exit_code: i32) -> (String, String) {
    let folder = current_folder(environment);
    let arrow_color = if last_exit_code == 0 { "32" } else { "31" }; // green or red
    let plain = format!("{folder} ❯ ");
    // `\x1b[36m` tells the terminal to write in cyan, and `\x1b[0m` to stop.
    let colored = format!("\x1b[36m{folder}\x1b[0m \x1b[{arrow_color}m❯\x1b[0m ");
    (plain, colored)
}

/// The current folder, with the home folder shortened to `~`.
fn current_folder(environment: &Environment) -> String {
    let Ok(folder) = std::env::current_dir() else {
        return "(deleted folder)".to_string();
    };
    if let Some(home) = environment.home_folder()
        && let Ok(inside_home) = folder.strip_prefix(&home)
    {
        if inside_home.as_os_str().is_empty() {
            return "~".to_string();
        }
        return format!("~/{}", inside_home.display());
    }
    folder.display().to_string()
}

/// What the line editor asks us while someone types.
///
/// Each `derive` adds a feature that does nothing yet: completion, hints and
/// colors. To build one, remove its `derive` and write an `impl` like the one below.
#[derive(Completer, Helper, Highlighter, Hinter)]
struct LineHelper;

/// Decides what Enter does. Unfinished code, like an open quote, continues on a
/// new line. Anything else runs.
impl Validator for LineHelper {
    fn validate(&self, context: &mut ValidationContext) -> rustyline::Result<ValidationResult> {
        match parser::parse(context.input()) {
            Err(error) if error.is_unfinished_code() => Ok(ValidationResult::Incomplete),
            _ => Ok(ValidationResult::Valid(None)),
        }
    }
}
