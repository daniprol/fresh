//! Uses the prompt like a person would, through a simulated terminal.
#![cfg(unix)]

use std::process::Command;

use rexpect::session::{PtySession, spawn_command};
use tempfile::TempDir;

/// How long to wait for some text to appear before the test fails.
const TIMEOUT_MILLISECONDS: u64 = 10_000;

/// What the terminal sends when the right arrow key is pressed.
const RIGHT_ARROW: &str = "\x1b[C";

/// Starts the interactive shell in `home`, which is also its home folder.
fn start_shell(home: &TempDir) -> PtySession {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fresh"));
    command
        .current_dir(home)
        .env("HOME", home.path().canonicalize().unwrap());
    // In a terminal without Unicode, errors are drawn with plain characters,
    // the only ones that these simulated terminals can read back.
    command.env("TERM", "xterm").env("LC_ALL", "C");
    let mut shell = spawn_command(command, Some(TIMEOUT_MILLISECONDS)).unwrap();
    wait_for_prompt(&mut shell);
    shell
}

/// Waits until the shell is ready for a new line.
fn wait_for_prompt(shell: &mut PtySession) {
    // The line editor sends this code each time it starts reading. It turns on
    // "bracketed paste", so the terminal marks text that is pasted, not typed.
    shell.exp_string("\x1b[?2004h").unwrap();
}

/// Types a line and waits for the text it should print.
///
/// The prompt also shows what is typed, so `expected` must not be part of `line`.
fn type_and_expect(shell: &mut PtySession, line: &str, expected: &str) {
    shell.send_line(line).unwrap();
    shell.exp_string(expected).unwrap();
}

#[test]
fn navigates_and_runs_commands() {
    let home = TempDir::new().unwrap();
    std::fs::create_dir(home.path().join("projects")).unwrap();
    let mut shell = start_shell(&home);
    type_and_expect(&mut shell, "cd projects", "~/projects");
    type_and_expect(&mut shell, "echo hello | rev", "olleh");
    type_and_expect(&mut shell, "gti", "command not found: gti");
    type_and_expect(&mut shell, "false; echo hello | rev", "false failed with exit code 1");
    shell.send_line("exit").unwrap();
    shell.exp_eof().unwrap();

    let history = std::fs::read_to_string(home.path().join(".fresh_history")).unwrap();
    assert!(history.contains("echo hello | rev"));
}

#[test]
fn ctrl_c_ends_the_program_but_not_the_shell() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    // `cat` repeats each line we type, forever. We type once `ydaer` shows that
    // the line editor has given the terminal back. (Here the terminal itself
    // doesn't show what is typed into a program, so `typed` comes from `cat`.)
    type_and_expect(&mut shell, "echo ready | rev; cat", "ydaer");
    type_and_expect(&mut shell, "typed", "typed");
    shell.send_control('c').unwrap();
    wait_for_prompt(&mut shell);
    type_and_expect(&mut shell, "echo alive | rev", "evila");

    // At the prompt, Ctrl+C drops the line.
    wait_for_prompt(&mut shell);
    shell.send("echo dropped").unwrap();
    shell.send_control('c').unwrap();
    wait_for_prompt(&mut shell);
    type_and_expect(&mut shell, "echo again | rev", "niaga");
}

#[test]
fn ctrl_c_ends_a_built_in_command() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    type_and_expect(&mut shell, "echo ready | rev; sleep 1h", "ydaer");
    shell.send_control('c').unwrap();
    wait_for_prompt(&mut shell);
    // The next command starts afresh.
    type_and_expect(&mut shell, "sleep 1ms; echo alive | rev", "evila");
}

#[test]
fn unfinished_code_continues_on_the_next_line() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    shell.send_line("echo hello |").unwrap();
    type_and_expect(&mut shell, "rev", "olleh");
}

#[test]
fn ctrl_d_closes_the_shell() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    shell.send_control('d').unwrap();
    shell.exp_eof().unwrap();
}

#[test]
fn the_right_arrow_accepts_a_suggestion_from_the_history() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    type_and_expect(&mut shell, "echo hello | rev", "olleh");
    wait_for_prompt(&mut shell);
    shell.send("ec").unwrap();
    type_and_expect(&mut shell, RIGHT_ARROW, "olleh");
}

#[test]
fn tab_completes_commands_and_files() {
    let home = TempDir::new().unwrap();
    std::fs::write(home.path().join("my notes.txt"), "hello").unwrap();
    let mut shell = start_shell(&home);
    type_and_expect(&mut shell, "rev my\t", "olleh");
    wait_for_prompt(&mut shell);
    // Tab also adds the space after `echo`.
    type_and_expect(&mut shell, "ech\tone | rev", "eno");
}

#[test]
fn tab_completes_variables_and_fields() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    shell.send_line("user = { name: \"olleh\" }").unwrap();
    wait_for_prompt(&mut shell);
    type_and_expect(&mut shell, "echo $us\t.na\t | rev", "hello");
}

#[test]
fn errors_point_at_the_mistake() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    type_and_expect(&mut shell, "echo hi | gti", "command not found: gti");
    shell.exp_string("^^^").unwrap();
}

#[test]
fn ctrl_c_ends_a_loop() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    // Nothing here is a program that Ctrl+C could end, and `try` doesn't catch it.
    type_and_expect(
        &mut shell,
        "echo ready | rev; for i in 1..1000000000 { try { x = i } catch { } }",
        "ydaer",
    );
    shell.send_control('c').unwrap();
    wait_for_prompt(&mut shell);
    type_and_expect(&mut shell, "echo alive | rev", "evila");
}

#[test]
fn blocks_continue_until_they_are_closed() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    shell.send_line("fn greet(name) {").unwrap();
    shell.send_line("echo $name | rev").unwrap();
    shell.send_line("}").unwrap();
    wait_for_prompt(&mut shell);
    type_and_expect(&mut shell, "greet olleh", "hello");
}

#[test]
fn errors_show_the_code_of_a_function_from_an_earlier_line() {
    let home = TempDir::new().unwrap();
    let mut shell = start_shell(&home);
    shell.send_line("fn broken() { x = 1 / 0 }").unwrap();
    wait_for_prompt(&mut shell);
    type_and_expect(&mut shell, "broken()", "x = 1 / 0");
}
