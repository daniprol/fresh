//! What the Tab key offers for variables and fields: `$us`, `x = user.na` or
//! `echo $env.HO`.

use rustyline::completion::Pair;

use crate::error::Span;
use crate::eval::fields::field_names;
use crate::lexer::{is_name_start, name_length};
use crate::parser::{self, Highlight};
use crate::shell::Shell;
use crate::value::Value;

/// Completes the variable or the field right before the cursor. Returns where
/// its name starts and what it could be, or `None` if something else is there.
///
/// Only looks at values that exist: nothing runs because of the Tab key. So the
/// `f` in `filter(f => f.si` is unknown, and its fields too.
pub fn complete_name(code: &str, shell: &Shell) -> Option<(usize, Vec<Pair>)> {
    // For `x = user.address.ci`, the path is `user.address.ci`.
    let is_in_path = |character: char| character.is_ascii_alphanumeric() || matches!(character, '_' | '.');
    let path = &code[code.trim_end_matches(is_in_path).len()..];
    if !is_variable(code, code.len() - path.len()) {
        return None;
    }

    let mut parents: Vec<&str> = path.split('.').collect();
    // The part after the last `.` is the name to complete. It may be empty.
    let typed = parents.pop()?;
    let mut candidates = Vec::new();
    for name in names_inside(&parents, shell) {
        // A field like `first name` can only be written as `user["first name"]`.
        let can_be_written = name.starts_with(is_name_start) && name_length(&name) == name.len();
        if name.starts_with(typed) && can_be_written {
            candidates.push(Pair {
                display: name.clone(),
                replacement: name,
            });
        }
    }
    Some((code.len() - typed.len(), candidates))
}

/// Whether the parser reads a variable at this position. In `cat main.rs`,
/// `main` looks like one but is part of the name of a file.
fn is_variable(code: &str, position: usize) -> bool {
    parser::highlight(code)
        .iter()
        .any(|(Span { start, .. }, highlight)| *start == position && *highlight == Highlight::Variable)
}

/// The names that can follow `parents`: every variable if it is empty, and the
/// fields of `user.address` for `["user", "address"]`.
fn names_inside(parents: &[&str], shell: &Shell) -> Vec<String> {
    let names = match parents {
        [] => {
            let mut names = shell.variables.names();
            names.insert("env");
            return names.into_iter().map(str::to_string).collect();
        }
        ["env"] => {
            let names = shell.environment.variables.keys();
            return names.map(|name| name.to_string_lossy().into_owned()).collect();
        }
        [variable, fields @ ..] => find_value(variable, fields, shell).map(field_names),
    };
    names.unwrap_or_default().into_iter().map(str::to_string).collect()
}

/// The value at `variable.field.field`, if it exists.
fn find_value<'shell>(variable: &str, fields: &[&str], shell: &'shell Shell) -> Option<&'shell Value> {
    let mut value = shell.variables.get(variable)?;
    for field in fields {
        let Value::Object(inside) = value else {
            return None;
        };
        value = inside.get(*field)?;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::run_program;

    /// What the last name could become, in a shell with a few variables, or
    /// `None` if the code doesn't end with a variable.
    fn completions(code: &str) -> Option<Vec<String>> {
        let mut shell = Shell::new();
        shell.environment.variables.clear();
        shell.environment.set("HOME", "/home/ada");
        let setup = r#"
            user = { name: "Ada", address: { city: "London", "zip code": 1 } }
            users = [user]
        "#;
        run_program(&parser::parse(setup).unwrap(), &mut shell).unwrap();
        let (_, candidates) = complete_name(code, &shell)?;
        Some(candidates.into_iter().map(|candidate| candidate.replacement).collect())
    }

    /// The same for code that ends with a variable.
    fn names(code: &str) -> Vec<String> {
        completions(code).unwrap_or_else(|| panic!("no variable at the end of {code:?}"))
    }

    #[test]
    fn completes_variables() {
        assert_eq!(names("echo $us"), ["user", "users"]);
        assert_eq!(names("x = 1 + us"), ["user", "users"]);
        assert_eq!(names("echo \"hello ${us"), ["user", "users"]);
        assert_eq!(names("echo $en"), ["env"]);
    }

    #[test]
    fn completes_fields() {
        assert_eq!(names("echo $user."), ["name", "address"]);
        assert_eq!(names("x = user."), ["name", "address"]);
        assert_eq!(names("x = user.na"), ["name"]);
        // `zip code` has a space, so it can't follow a `.`.
        assert_eq!(names("echo \"${user.address."), ["city"]);
        assert_eq!(names("x = users.le"), ["length"]);
        assert_eq!(names("echo $env.HO"), ["HOME"]);
        assert_eq!(names("x = env.HO"), ["HOME"]);
    }

    #[test]
    fn offers_nothing_for_unknown_values() {
        assert!(names("ls | filter(f => f.si").is_empty());
        assert!(names("x = user.missing.na").is_empty());
    }

    #[test]
    fn leaves_other_words_alone() {
        for code in ["", "us", "cat us", "cat user.na", "echo ", "x = 5", "ls # us"] {
            assert_eq!(completions(code), None, "for {code:?}");
        }
    }

    #[test]
    fn replaces_only_the_last_name() {
        let (start, _) = complete_name("x = user.address.ci", &Shell::new()).unwrap();
        assert_eq!(start, "x = user.address.".len());
    }
}
