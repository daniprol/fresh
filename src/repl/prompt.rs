//! The text before the cursor, like `~/code/fresh ❯ `.

use super::colors::{CYAN, GREEN, RED, paint};
use crate::shell::Shell;

/// The prompt: the current folder and an arrow, which is red after a failure.
///
/// Returns it twice, without and with colors: the editor needs the plain one to
/// know how wide the prompt is.
pub fn prompt(shell: &Shell, last_exit_code: i32) -> (String, String) {
    let folder = short_folder(shell);
    let arrow_color = if last_exit_code == 0 { GREEN } else { RED };
    let plain = format!("{folder} ❯ ");
    let colored = format!("{} {} ", paint(&folder, CYAN), paint("❯", arrow_color));
    (plain, colored)
}

/// The current folder, with the home folder shortened to `~`.
fn short_folder(shell: &Shell) -> String {
    let folder = &shell.current_folder;
    if !folder.is_dir() {
        return "(deleted folder)".to_string();
    }
    if let Some(home) = shell.environment.home_folder()
        && let Ok(inside_home) = folder.strip_prefix(&home)
    {
        if inside_home.as_os_str().is_empty() {
            return "~".to_string();
        }
        return format!("~/{}", inside_home.display());
    }
    folder.display().to_string()
}
