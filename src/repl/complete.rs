//! What the Tab key offers: commands at the start of a command, and files after it.

use rustyline::completion::Pair;

use super::programs::{commands_starting_with, expand_home, is_program};
use crate::env::Environment;
use crate::error::ErrorKind;
use crate::lexer::{Lexer, SPECIAL_CHARACTERS, Token};

/// The word right before the cursor, which may be empty or unfinished.
#[derive(Debug, PartialEq)]
struct WordBeforeCursor {
    /// Where it starts in the code.
    start: usize,
    /// What it means, without quotes and escapes.
    text: String,
    /// The quote it is inside of, as in `cat "my fi`.
    open_quote: Option<char>,
    /// The command it is an argument of, or `None` if it is itself the name of a command.
    command: Option<String>,
}

/// Which files to offer.
#[derive(Clone, Copy, PartialEq)]
enum FileFilter {
    All,
    Folders,
    /// Programs, and the folders that may contain them.
    Programs,
}

/// Everything the word before the cursor could become.
///
/// `code` is the text up to the cursor. Returns where the word starts, and what
/// to replace it with. A `Pair` is the text to show in the list and the text to write.
pub fn complete(code: &str, environment: &Environment) -> (usize, Vec<Pair>) {
    let Some(word) = word_before_cursor(code) else {
        return (code.len(), Vec::new());
    };
    let candidates = match word.command.as_deref() {
        // Every command there is would be too much to list.
        None if word.text.is_empty() => Vec::new(),
        None if !word.text.contains('/') => complete_command(&word, environment),
        None => complete_file(&word, FileFilter::Programs, environment),
        Some("cd") => complete_file(&word, FileFilter::Folders, environment),
        Some(_) => complete_file(&word, FileFilter::All, environment),
    };
    (word.start, candidates)
}

/// Finds the word to complete, or `None` in a comment or in code with an error.
fn word_before_cursor(code: &str) -> Option<WordBeforeCursor> {
    // Close an open quote, so the lexer can read the word inside it.
    let mut finished_code = code.to_string();
    let open_quote = open_quote(code);
    finished_code.extend(open_quote);

    let mut lexer = Lexer::new(&finished_code);
    let mut command = None;
    loop {
        let previous_end = lexer.position();
        let start = finished_code.len() - lexer.upcoming_code().ok()?.len();
        match lexer.next_command_token().ok()? {
            Token::Word(word) => {
                let text = word.text();
                if lexer.position() == finished_code.len() {
                    // In `--name="my fi` the quote doesn't surround the whole word.
                    let open_quote = open_quote.filter(|&quote| code[start..].starts_with(quote));
                    return Some(WordBeforeCursor {
                        start,
                        text,
                        open_quote,
                        command,
                    });
                }
                // Only the first word of a command is its name.
                command.get_or_insert(text);
            }
            Token::Pipe(_) | Token::Semicolon | Token::Newline => command = None,
            Token::EndOfCode => {
                let is_comment = !code[previous_end..].trim().is_empty();
                // After a space, a new word starts at the cursor.
                return (!is_comment).then(|| WordBeforeCursor {
                    start,
                    text: String::new(),
                    open_quote: None,
                    command,
                });
            }
        }
    }
}

/// The quote that is still open at the end of the code.
fn open_quote(code: &str) -> Option<char> {
    let mut lexer = Lexer::new(code);
    loop {
        match lexer.next_command_token() {
            Ok(Token::EndOfCode) => return None,
            Ok(_) => {}
            Err(error) => {
                return match error.kind {
                    ErrorKind::UnclosedQuote(quote) => Some(quote),
                    _ => None,
                };
            }
        }
    }
}

fn complete_command(word: &WordBeforeCursor, environment: &Environment) -> Vec<Pair> {
    let mut candidates = Vec::new();
    for name in commands_starting_with(&word.text, environment) {
        candidates.push(Pair {
            replacement: written_as_word(&name, true, word.open_quote),
            display: name,
        });
    }
    candidates
}

/// The files in the folder of the word that start with its last part: for
/// `src/ma`, the files in `src` that start with `ma`.
fn complete_file(word: &WordBeforeCursor, filter: FileFilter, environment: &Environment) -> Vec<Pair> {
    let name_start = word.text.rfind('/').map_or(0, |slash| slash + 1);
    let (typed_folder, name_prefix) = word.text.split_at(name_start);
    let folder = match typed_folder {
        "" => ".".into(),
        // Quotes keep `~` as plain text.
        _ if word.open_quote.is_some() => typed_folder.into(),
        _ => expand_home(typed_folder, environment),
    };
    let Ok(files) = folder.read_dir() else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    for file in files.flatten() {
        let file_name = file.file_name();
        // Names that aren't valid text, or that have a line break, can't be typed.
        let Some(name) = file_name.to_str().filter(|name| !name.contains(char::is_control)) else {
            continue;
        };
        let is_hidden = name.starts_with('.') && !name_prefix.starts_with('.');
        // `path().is_dir()` also follows links to folders.
        let is_folder = file.path().is_dir();
        let is_wanted = match filter {
            FileFilter::All => true,
            FileFilter::Folders => is_folder,
            FileFilter::Programs => is_folder || is_program(&file.path()),
        };
        if !name.starts_with(name_prefix) || is_hidden || !is_wanted {
            continue;
        }

        let slash = if is_folder { "/" } else { "" };
        let path = format!("{typed_folder}{name}{slash}");
        candidates.push(Pair {
            display: format!("{name}{slash}"),
            // After a folder, the word goes on with what is inside.
            replacement: written_as_word(&path, !is_folder, word.open_quote),
        });
    }
    candidates.sort_by(|a, b| a.display.cmp(&b.display));
    candidates
}

/// Writes text as code: inside the quote that was opened, or else with a `\`
/// before each special character, as in `My\ Documents`. A complete word also
/// gets its closing quote and a space, ready for the next one.
fn written_as_word(text: &str, is_complete: bool, open_quote: Option<char>) -> String {
    let mut code = String::new();
    code.extend(open_quote);
    for (index, character) in text.char_indices() {
        let needs_backslash = match open_quote {
            Some('"') => matches!(character, '"' | '\\' | '$'),
            Some(_) => false,
            // The `~` of `~/file` has to keep its meaning.
            None if index == 0 && text.starts_with("~/") => false,
            None => character == ' ' || SPECIAL_CHARACTERS.contains(character),
        };
        if needs_backslash {
            code.push('\\');
        }
        code.push(character);
    }
    if is_complete {
        code.extend(open_quote);
        code.push(' ');
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// A home folder with some files, and an environment where `~` leads to it.
    fn example_home() -> (TempDir, Environment) {
        let home = TempDir::new().unwrap();
        for folder in ["My Files", "music"] {
            std::fs::create_dir(home.path().join(folder)).unwrap();
        }
        for file in ["main.rs", "map$.txt", ".hidden", "My Files/a b.txt"] {
            std::fs::write(home.path().join(file), "").unwrap();
        }
        let mut environment = Environment {
            variables: Default::default(),
        };
        environment.set("HOME", home.path());
        (home, environment)
    }

    /// What the last word could become.
    fn completions(code: &str, environment: &Environment) -> Vec<String> {
        let (_, candidates) = complete(code, environment);
        candidates.into_iter().map(|candidate| candidate.replacement).collect()
    }

    #[test]
    fn finds_the_word_before_the_cursor() {
        let word = |start, text: &str, open_quote, command: Option<&str>| {
            Some(WordBeforeCursor {
                start,
                text: text.to_string(),
                open_quote,
                command: command.map(str::to_string),
            })
        };
        assert_eq!(word_before_cursor("gi"), word(0, "gi", None, None));
        assert_eq!(word_before_cursor("ls | gr"), word(5, "gr", None, None));
        assert_eq!(word_before_cursor("cd a; ls"), word(6, "ls", None, None));
        assert_eq!(word_before_cursor("cat a "), word(6, "", None, Some("cat")));
        assert_eq!(word_before_cursor(r"cat My\ F"), word(4, "My F", None, Some("cat")));
        assert_eq!(
            word_before_cursor("cat \"My F"),
            word(4, "My F", Some('"'), Some("cat"))
        );
        assert_eq!(
            word_before_cursor("cat --a='b c"),
            word(4, "--a=b c", None, Some("cat"))
        );
        assert_eq!(word_before_cursor("ls # it's a"), None);
        assert_eq!(word_before_cursor("ls && c"), None);
    }

    #[test]
    fn completes_commands() {
        // Without `PATH`, only the built-in commands exist.
        let (_home, environment) = example_home();
        assert_eq!(completions("ech", &environment), ["echo "]);
        assert_eq!(completions("echo a | ech", &environment), ["echo "]);
        assert!(completions("", &environment).is_empty());
    }

    #[test]
    fn completes_files() {
        let (_home, environment) = example_home();
        assert_eq!(completions("cat ~/ma", &environment), ["~/main.rs ", r"~/map\$.txt "]);
        assert_eq!(completions("cat ~/.h", &environment), ["~/.hidden "]);
        assert_eq!(completions("cat ~/My", &environment), [r"~/My\ Files/"]);
        assert_eq!(
            completions(r"cat ~/My\ Files/", &environment),
            [r"~/My\ Files/a\ b.txt "]
        );
        assert!(completions("cat ~/missing/", &environment).is_empty());
        // `cd` only goes to folders.
        assert_eq!(completions("cd ~/m", &environment), ["~/music/"]);
    }

    #[test]
    fn completes_inside_quotes() {
        let (home, environment) = example_home();
        // Windows writes paths with `\`, which would start an escape inside quotes.
        let home = home.path().display().to_string().replace('\\', "/");
        assert_eq!(
            completions(&format!("cat \"{home}/My Files/"), &environment),
            [format!("\"{home}/My Files/a b.txt\" ")]
        );
        assert_eq!(
            completions(&format!("cat '{home}/map"), &environment),
            [format!("'{home}/map$.txt' ")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_path_as_a_command_must_be_a_program() {
        use std::os::unix::fs::PermissionsExt;
        let (home, environment) = example_home();
        let program = home.path().join("make.sh");
        std::fs::write(&program, "").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(completions("~/m", &environment), ["~/make.sh ", "~/music/"]);
    }
}
