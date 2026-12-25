//! The interactive shell: shows a prompt, reads a line, runs it, and repeats
//! (a "read-eval-print loop").
//!
//! | File             | Job                                              |
//! |------------------|--------------------------------------------------|
//! | `mod.rs`         | the loop                                         |
//! | `prompt.rs`      | the text before the cursor                       |
//! | `line_helper.rs` | answers the line editor's questions while typing |
//! | `highlight.rs`   | which color each piece of the code gets          |
//! | `complete.rs`    | what the Tab key offers: commands and files      |
//! | `names.rs`       | the same for variables and fields                |
//! | `programs.rs`    | the commands that can run                        |
//! | `colors.rs`      | the colors, in the terminal's own codes          |

mod colors;
mod complete;
mod highlight;
mod line_helper;
mod names;
mod programs;
mod prompt;

use rustyline::error::ReadlineError;
use rustyline::history::DefaultHistory;
use rustyline::{CompletionType, Config, Editor};

use self::line_helper::LineHelper;
use crate::error::{Error, ErrorKind, INTERRUPTED_EXIT_CODE};
use crate::shell::Shell;
use crate::{eval, parser, report};

/// The file in the home folder that remembers the lines you typed.
const HISTORY_FILE: &str = ".fresh_history";

/// Runs the interactive shell until `exit` or Ctrl+D. Returns its exit code.
pub fn run(shell: &mut Shell) -> rustyline::Result<i32> {
    // Tab completes as far as it can, and then lists what is possible.
    let config = Config::builder()
        .completion_type(CompletionType::List)
        .completion_show_all_if_ambiguous(true)
        .build();
    let mut editor: Editor<LineHelper, DefaultHistory> = Editor::with_config(config)?;

    let history_path = shell.environment.home_folder().map(|home| home.join(HISTORY_FILE));
    if let Some(path) = &history_path {
        // It fails the first time, when the file doesn't exist yet.
        let _ = editor.load_history(path);
    }

    let mut last_exit_code = 0;
    loop {
        // A new copy each time, because the last line may have changed something.
        editor.set_helper(Some(LineHelper::new(shell.clone())));
        let line = match editor.readline(&prompt::prompt(shell, last_exit_code)) {
            Ok(line) => line,
            // Ctrl+C drops the line and starts a new one.
            Err(ReadlineError::Interrupted) => continue,
            // Ctrl+D closes the shell.
            Err(ReadlineError::Eof) => return Ok(0),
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
        let result = parser::parse(&line).and_then(|program| eval::run_program(&program, shell));
        last_exit_code = match result {
            Ok(()) => 0,
            Err(error) => {
                if let ErrorKind::Exit(exit_code) = error.kind {
                    return Ok(exit_code);
                }
                show_error(&error, &line);
                error.exit_code()
            }
        };
    }
}

fn show_error(error: &Error, line: &str) {
    if error.exit_code() == INTERRUPTED_EXIT_CODE {
        // The terminal shows `^C` where the cursor was. Leave that line behind.
        println!();
    } else {
        report::show_prompt_error(error, line);
    }
}
