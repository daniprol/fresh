//! The basics: `cd`, `echo`, `exit` and `sleep`.
//!
//! `cd` and `exit` must be built in: a separate program could only change its
//! own folder, or end itself.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Builtin, BuiltinCall, BuiltinResult, texts};
use crate::error::ErrorKind;
use crate::exec;
use crate::value::{Value, parse_number};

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
    Builtin {
        name: "sleep",
        run: sleep,
        has_unix_twin: true,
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

/// `sleep <duration>`: waits, for example `sleep 500ms`. Without a unit, the number is in seconds.
fn sleep(call: BuiltinCall) -> BuiltinResult {
    let duration = match call.arguments.as_slice() {
        [argument] => sleep_duration(argument),
        _ => None,
    };
    let duration =
        duration.ok_or_else(|| ErrorKind::Builtin("sleep: expected how long to wait, like `sleep 2s`".to_string()))?;

    // Waits in short steps, to notice Ctrl+C in between.
    let start = Instant::now();
    while let Some(remaining) = duration.checked_sub(start.elapsed()) {
        if exec::was_interrupted() {
            return Err(ErrorKind::CommandFailed {
                name: "sleep".to_string(),
                exit_code: exec::INTERRUPTED_EXIT_CODE,
            });
        }
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    }
    Ok(Value::Null)
}

/// `None` if the argument is not a length of time.
fn sleep_duration(argument: &Value) -> Option<Duration> {
    let amount = match argument {
        // `sleep 2s` gives a text, and `sleep(2s)` a duration.
        Value::String(text) => parse_number(text)?,
        other => other.clone(),
    };
    match amount {
        Value::Duration(milliseconds) => Some(Duration::from_millis(milliseconds)),
        Value::Int(seconds) => u64::try_from(seconds).ok().map(Duration::from_secs),
        Value::Float(seconds) => Duration::try_from_secs_f64(seconds).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_how_long_to_sleep() {
        let milliseconds = |argument| sleep_duration(&argument).map(|duration| duration.as_millis());
        assert_eq!(milliseconds(Value::String("1.5s".to_string())), Some(1500));
        assert_eq!(milliseconds(Value::String("2".to_string())), Some(2000));
        assert_eq!(milliseconds(Value::Duration(250)), Some(250));
        assert_eq!(milliseconds(Value::Int(-1)), None);
        assert_eq!(milliseconds(Value::Size(1)), None);
    }
}
