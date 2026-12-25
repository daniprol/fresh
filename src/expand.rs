//! Turns the words of a command into the arguments it receives.
//!
//! `$name` becomes its value, always as one argument, even if it contains spaces.
//! `~` becomes the home folder, and a word with wildcards becomes the matching
//! files: `*.log`, `file?.txt`, `[a-c].md` or `src/**/*.rs`. Only unquoted text
//! is expanded, so `"*.log"` stays as it is.

use std::path::Path;

use glob::{MatchOptions, Pattern};

use crate::ast::{Word, WordPart};
use crate::env::Environment;
use crate::error::{ErrorKind, Result, ResultWithoutPlace};
use crate::eval::evaluate;
use crate::shell::Shell;
use crate::value::Value;

/// How wildcards match: like in other shells, `*` skips hidden files and stays in its folder.
const MATCH_OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: true,
};

/// The arguments a word stands for: usually one, or one per file it matches.
///
/// A word that matches no file is passed on as typed, because `?` and `[` also
/// appear in text that isn't about files, like `http://localhost/?page=1`.
pub fn expand_word(word: &Word, shell: &mut Shell) -> Result<Vec<Value>> {
    // A variable alone keeps its type: `first $count` receives a number.
    if let [WordPart::Expression(expression)] = word.parts.as_slice() {
        let value = evaluate(expression, shell)?;
        return Ok(vec![file_path(&value).map_or(value, Value::String)]);
    }

    // The word is built twice: as plain text, and as a pattern where the
    // wildcards that came from quotes are escaped.
    let mut text = String::new();
    let mut pattern = String::new();
    let mut has_wildcards = false;

    for (index, part) in word.parts.iter().enumerate() {
        match part {
            WordPart::Quoted(quoted) => {
                text.push_str(quoted);
                pattern.push_str(&Pattern::escape(quoted));
            }
            WordPart::Expression(expression) => {
                let value = text_in_command(&evaluate(expression, shell)?);
                text.push_str(&value);
                pattern.push_str(&Pattern::escape(&value));
            }
            WordPart::Bare(bare) => {
                let mut bare = bare.as_str();
                if index == 0
                    && let Some((home, after_tilde)) = split_home_folder(bare, &shell.environment)
                {
                    text.push_str(&home);
                    pattern.push_str(&Pattern::escape(&home));
                    bare = after_tilde;
                }
                text.push_str(bare);
                pattern.push_str(bare);
                has_wildcards |= bare.contains(['*', '?', '[']);
            }
        }
    }

    if has_wildcards {
        let files = matching_files(&pattern, &shell.current_folder);
        if !files.is_empty() {
            return Ok(files.into_iter().map(Value::String).collect());
        }
    }
    Ok(vec![Value::String(text)])
}

/// A value as part of a command, or inside `"${...}"`. A file from `ls` becomes
/// its path, so `rm $file` and `"${file}.bak"` work.
pub fn text_in_command(value: &Value) -> String {
    file_path(value).unwrap_or_else(|| value.to_string())
}

/// The path of a file from `ls`, which is an object with a field `path`.
fn file_path(value: &Value) -> Option<String> {
    match value {
        Value::Object(fields) => match fields.get("path") {
            Some(Value::String(path)) => Some(path.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The arguments for an external program, which only understands text. A list
/// becomes one argument per item: `git add $files`.
pub fn to_program_arguments(values: &[Value]) -> ResultWithoutPlace<Vec<String>> {
    let mut arguments = Vec::new();
    for value in values {
        match value {
            Value::List(items) => arguments.extend(to_program_arguments(items)?),
            // Passing the text "null" would be a bad surprise: `rm $file`.
            Value::Null => {
                return Err(ErrorKind::Message("one of the arguments is null, not text".to_string()));
            }
            other => arguments.push(text_in_command(other)),
        }
    }
    Ok(arguments)
}

/// For `~` or `~/some/path`, the home folder and the text after the `~`.
pub fn split_home_folder<'text>(bare: &'text str, environment: &Environment) -> Option<(String, &'text str)> {
    let after_tilde = bare.strip_prefix('~')?;
    if !after_tilde.is_empty() && !after_tilde.starts_with('/') {
        return None;
    }
    let home = environment.home_folder()?;
    Some((home.to_string_lossy().into_owned(), after_tilde))
}

/// The files that match, sorted by name. Empty if the pattern isn't valid.
fn matching_files(pattern: &str, current_folder: &Path) -> Vec<String> {
    let full_pattern = if Path::new(pattern).is_absolute() {
        pattern.to_string()
    } else {
        format!("{}/{pattern}", Pattern::escape(&current_folder.to_string_lossy()))
    };
    let Ok(paths) = glob::glob_with(&full_pattern, MATCH_OPTIONS) else {
        return Vec::new();
    };
    // A leading `./` gets lost below, but it matters: `./build*.sh` runs a script
    // of this folder, while `build.sh` is searched in `PATH`.
    let prefix = if pattern.starts_with("./") { "./" } else { "" };

    let mut files = Vec::new();
    // `flatten` skips the folders we aren't allowed to read.
    for path in paths.flatten() {
        // The files are written like the pattern: from the current folder, if it was.
        let path = if Path::new(pattern).is_absolute() {
            &path
        } else {
            path.strip_prefix(current_folder).unwrap_or(&path)
        };
        files.push(format!("{prefix}{}", path.display()));
    }
    files
}
