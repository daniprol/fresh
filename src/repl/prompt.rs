//! The text before the cursor, like `~/code/fresh ❯ `.

use super::colors::{CYAN, GREEN, RED, paint};
use crate::env::Environment;

/// The prompt: the current folder and an arrow, which is red after a failure.
///
/// Returns it twice, without and with colors: the editor needs the plain one to
/// know how wide the prompt is.
pub fn prompt(environment: &Environment, last_exit_code: i32) -> (String, String) {
    let folder = current_folder(environment);
    let arrow_color = if last_exit_code == 0 { GREEN } else { RED };
    let plain = format!("{folder} ❯ ");
    let colored = format!("{} {} ", paint(&folder, CYAN), paint("❯", arrow_color));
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
