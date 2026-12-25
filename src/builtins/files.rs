//! Files and folders as data: `ls` and `open`.

use std::io::ErrorKind as IoErrorKind;
use std::path::Path;

use chrono::{DateTime, Local};
use indexmap::IndexMap;

use super::{Builtin, BuiltinCall, BuiltinResult, formats, texts};
use crate::error::{ErrorKind, ResultWithoutPlace, system_reason};
use crate::shell::Shell;
use crate::value::Value;

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "ls",
        run: ls,
        has_unix_twin: true,
    },
    // The twin is the `open` of macOS: `open -a Safari`.
    Builtin {
        name: "open",
        run: open,
        has_unix_twin: true,
    },
];

/// `ls [path...]`: a table of files, one row each.
///
/// A single folder shows what is inside it, without the hidden files. With
/// several paths, as in `ls *`, each path is a row.
fn ls(call: BuiltinCall) -> BuiltinResult {
    let paths = texts(&call.arguments);
    let shell = call.shell;
    match paths.as_slice() {
        [] => list_folder(".", shell),
        [path] if shell.find_path(path).is_dir() => list_folder(path, shell),
        _ => {
            let mut rows = Vec::new();
            for path in &paths {
                rows.push(describe_file(Path::new(path), shell)?);
            }
            Ok(Value::List(rows))
        }
    }
}

/// A row for each file in a folder, sorted by name.
fn list_folder(folder: &str, shell: &Shell) -> BuiltinResult {
    let cannot_read = |error| file_error("ls", folder, &error);

    let mut names = Vec::new();
    for entry in shell.find_path(folder).read_dir().map_err(cannot_read)? {
        let name = entry.map_err(cannot_read)?.file_name();
        if !name.to_string_lossy().starts_with('.') {
            names.push(name);
        }
    }
    names.sort();

    let mut rows = Vec::new();
    for name in names {
        // For the current folder, `main.rs` is nicer than `./main.rs`.
        let path = if folder == "." {
            name.into()
        } else {
            Path::new(folder).join(name)
        };
        rows.push(describe_file(&path, shell)?);
    }
    Ok(Value::List(rows))
}

/// The row of one file: `{name, path, type, size, modified}`.
fn describe_file(path: &Path, shell: &Shell) -> ResultWithoutPlace<Value> {
    let real_path = shell.find_path(path);
    // `metadata` follows links, so a link to a folder counts as a folder. It
    // fails when the target is missing, and then we describe the link itself.
    let metadata = real_path
        .metadata()
        .or_else(|_| real_path.symlink_metadata())
        .map_err(|error| file_error("ls", &path.to_string_lossy(), &error))?;

    let file_type = if metadata.is_dir() {
        "dir"
    } else if metadata.is_symlink() {
        "broken link"
    } else {
        "file"
    };
    // Paths like `..` have no name of their own.
    let name = path.file_name().unwrap_or(path.as_os_str());
    // Written from the year to the second, so that sorting the text sorts by time.
    let modified = match metadata.modified() {
        Ok(time) => Value::String(DateTime::<Local>::from(time).format("%Y-%m-%d %H:%M:%S").to_string()),
        Err(_) => Value::Null,
    };

    Ok(Value::Object(IndexMap::from([
        ("name".to_string(), Value::String(name.to_string_lossy().into_owned())),
        ("path".to_string(), Value::String(path.display().to_string())),
        ("type".to_string(), Value::String(file_type.to_string())),
        ("size".to_string(), Value::Size(metadata.len())),
        ("modified".to_string(), modified),
    ])))
}

/// `open <path>`: reads a file. JSON, CSV, YAML and TOML become data, and
/// anything else is text.
fn open(call: BuiltinCall) -> BuiltinResult {
    let paths = texts(&call.arguments);
    let [path] = paths.as_slice() else {
        return Err(ErrorKind::Message(
            "open: expected a single file, like `open data.json`".to_string(),
        ));
    };
    let real_path = call.shell.find_path(path);
    if real_path.is_dir() {
        let message = format!("open: {path} is a folder (use `ls` to see its files)");
        return Err(ErrorKind::Message(message));
    }

    let text = std::fs::read_to_string(&real_path).map_err(|error| file_error("open", path, &error))?;
    // Excel starts its files with an invisible mark that is not part of the text.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let extension = real_path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    match extension.as_str() {
        "json" | "csv" | "yaml" | "yml" | "toml" => {
            formats::parse(&extension, text).map_err(|reason| ErrorKind::Message(format!("open: {path}: {reason}")))
        }
        // The last newline ends the last line. Printing adds it again.
        _ => Ok(Value::String(text.strip_suffix('\n').unwrap_or(text).to_string())),
    }
}

fn file_error(command: &str, path: &str, error: &std::io::Error) -> ErrorKind {
    let reason = if error.kind() == IoErrorKind::InvalidData {
        "it is not a text file".to_string()
    } else {
        system_reason(error)
    };
    ErrorKind::Message(format!("{command}: {path}: {reason}"))
}
