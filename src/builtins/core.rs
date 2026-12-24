//! The basics: `cd`, `echo` and `exit`.
//!
//! `cd` and `exit` must be built in: a separate program could only change its
//! own folder, or end itself.

use std::path::PathBuf;

use super::{Builtin, BuiltinCall, BuiltinResult};
use crate::error::ErrorKind;
use crate::value::Value;

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "cd",
        run: cd,
        has_unix_twin: false,
    },
    Builtin {
        name: "echo",
        run: echo,
        has_unix_twin: true,
    },
    Builtin {
        name: "exit",
        run: exit,
        has_unix_twin: false,
    },
];

/// `cd [folder]`: goes to a folder. Without one it goes home, and `cd -` goes back.
fn cd(call: BuiltinCall) -> BuiltinResult {
    let arguments = texts(&call.arguments);
    let environment = &mut call.shell.environment;
    let target = match arguments.as_slice() {
        [] => environment
            .home_folder()
            .ok_or_else(|| ErrorKind::Builtin("cd: can't find your home folder".to_string()))?,
        [argument] if argument == "-" => environment
            .get("OLDPWD")
            .map(PathBuf::from)
            .ok_or_else(|| ErrorKind::Builtin("cd: there is no previous folder yet".to_string()))?,
        [folder] => PathBuf::from(folder),
        _ => return Err(ErrorKind::Builtin("cd: expected a single folder".to_string())),
    };

    // `None` if the current folder was deleted. Leaving it must still work.
    let previous = std::env::current_dir().ok();
    std::env::set_current_dir(&target)
        .map_err(|error| ErrorKind::Builtin(format!("cd: {}: {error}", target.display())))?;

    // Other programs expect these two variables to follow the current folder.
    if let Some(previous) = previous {
        environment.set("OLDPWD", previous);
    }
    if let Ok(current) = std::env::current_dir() {
        environment.set("PWD", current);
    }
    Ok(Value::Null)
}

/// `echo [text...]`: gives its arguments back as text, separated by spaces.
fn echo(call: BuiltinCall) -> BuiltinResult {
    Ok(Value::String(texts(&call.arguments).join(" ")))
}

/// `exit [code]`: closes the shell. The code is 0 (success) if left out.
fn exit(call: BuiltinCall) -> BuiltinResult {
    let code = match texts(&call.arguments).as_slice() {
        [] => 0,
        // `u8` holds 0 to 255, the exit codes that exist.
        [code] => code
            .parse::<u8>()
            .map_err(|_| ErrorKind::Builtin(format!("exit: expected a code from 0 to 255, not `{code}`")))?,
        _ => return Err(ErrorKind::Builtin("exit: expected a single code".to_string())),
    };
    std::process::exit(code.into());
}

/// Each argument as text.
fn texts(arguments: &[Value]) -> Vec<String> {
    arguments.iter().map(Value::to_string).collect()
}
