//! Runs code through the real `fresh` program and checks its output and exit code.
#![cfg(unix)] // The tests use Unix programs like `cat` and `grep`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

/// The built program. Cargo sets this variable for the tests.
const FRESH: &str = env!("CARGO_BIN_EXE_fresh");

/// Runs `fresh -c code` in a folder.
fn run_in(folder: &Path, code: &str) -> Output {
    Command::new(FRESH)
        .args(["-c", code])
        .current_dir(folder)
        .env("HOME", folder)
        .output()
        .unwrap()
}

/// Runs `fresh -c code` in an empty folder.
fn run(code: &str) -> Output {
    run_in(TempDir::new().unwrap().path(), code)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// Runs code that must succeed without writing any error, and returns what it printed.
fn output_of(code: &str) -> String {
    let output = run(code);
    assert_eq!(stderr(&output), "", "for {code:?}");
    assert_eq!(output.status.code(), Some(0), "for {code:?}");
    stdout(&output)
}

/// A folder with some files and a subfolder.
fn example_folder() -> TempDir {
    let folder = TempDir::new().unwrap();
    for file in [
        "Cargo.toml",
        "a.log",
        "b.log",
        "with space.log",
        ".hidden.log",
        "src/main.rs",
    ] {
        let path = folder.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    folder
}

#[test]
fn runs_the_phase_1_milestone() {
    let folder = example_folder();
    let output = run_in(folder.path(), "ls -la | grep Cargo");
    assert!(stdout(&output).trim_end().ends_with("Cargo.toml"));
    assert_eq!(stdout(&output).lines().count(), 1);

    let output = run_in(folder.path(), "git init -q; git status --short");
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("?? Cargo.toml"));
}

#[test]
fn passes_arguments_exactly() {
    assert_eq!(
        output_of(r#"printf "[%s]" a "b c" '$d' "" e\ f"#),
        "[a][b c][$d][][e f]"
    );
    assert_eq!(output_of("echo hello   world"), "hello world\n");
    assert_eq!(output_of("echo -n hello"), "hello");
}

#[test]
fn connects_commands_with_pipes() {
    // From a built-in to programs, and between programs.
    assert_eq!(output_of("echo hello | tr a-z A-Z | rev"), "OLLEH\n");
    // From a program to a built-in, which ignores it.
    assert_eq!(output_of("ls | echo done"), "done\n");
    // `cd` gives nothing, so `cat` gets an empty input instead of waiting for the terminal.
    assert_eq!(output_of("cd / | cat"), "");
    // Far more than a pipe holds at once.
    assert_eq!(output_of("head -c 20000000 /dev/zero | cat | wc -c").trim(), "20000000");
}

#[test]
fn a_program_may_stop_reading_early() {
    assert_eq!(output_of("yes | head -n 1"), "y\n");
}

#[test]
fn expands_wildcards_and_the_home_folder() {
    let folder = example_folder();
    let print = |code: &str| stdout(&run_in(folder.path(), code));
    assert_eq!(print(r#"printf "%s," *.log"#), "a.log,b.log,with space.log,");
    assert_eq!(print(r#"printf "%s," ./[ab].log"#), "./a.log,./b.log,");
    assert_eq!(print(r#"printf "%s," **/*.rs"#), "src/main.rs,");
    assert_eq!(print(r#"echo "*.log" \*.log *.txt"#), "*.log *.log *.txt\n");

    let home = folder.path().display();
    assert_eq!(print("echo ~ ~/src a~b '~'"), format!("{home} {home}/src a~b ~\n"));
}

#[test]
fn changes_the_folder() {
    let folder = example_folder();
    // macOS reaches its temporary folder through a link, and `pwd` shows the real path.
    let home = folder.path().canonicalize().unwrap();
    let output = run_in(
        &home,
        "cd src; pwd; cd -; pwd; cd /; cd; pwd; printenv PWD; printenv OLDPWD",
    );
    let home = home.display();
    assert_eq!(stdout(&output), format!("{home}/src\n{home}\n{home}\n{home}\n/\n"));

    let output = run("cd missing");
    assert!(stderr(&output).starts_with("-c:1:1: cd: missing: No such file"));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_failure_stops_the_script() {
    let output = run("echo before; false; echo after");
    assert_eq!(stdout(&output), "before\n");
    assert_eq!(stderr(&output), "-c:1:14: false failed with exit code 1\n");
    assert_eq!(output.status.code(), Some(1));

    // A failure anywhere in the pipeline counts.
    assert_eq!(run("false | cat").status.code(), Some(1));
    assert_eq!(run("sh -c 'exit 3' | cat; echo after").status.code(), Some(3));
}

#[test]
fn reports_commands_that_cannot_run() {
    let output = run("echo ok\nls | no-such-command");
    assert_eq!(stderr(&output), "-c:2:6: command not found: no-such-command\n");
    assert_eq!(output.status.code(), Some(127));

    let output = run("/tmp");
    assert!(stderr(&output).contains("it is a folder"));
    assert_eq!(output.status.code(), Some(126));
}

#[test]
fn bad_syntax_runs_nothing() {
    let output = run("echo hello\necho \"open");
    assert_eq!(stdout(&output), "");
    assert_eq!(stderr(&output), "-c:2:6: this text is missing its closing \"\n");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn exits_with_a_code() {
    let output = run("exit 7; echo after");
    assert_eq!((stdout(&output).as_str(), output.status.code()), ("", Some(7)));
    assert_eq!(run("exit").status.code(), Some(0));
    assert_eq!(run("exit 256").status.code(), Some(1));
}

#[test]
fn runs_a_script_file() {
    let folder = TempDir::new().unwrap();
    let script = folder.path().join("hello.fresh");
    fs::write(
        &script,
        "#!/usr/bin/env fresh\n// Says hello.\necho hello\ngti status\n",
    )
    .unwrap();
    let output = Command::new(FRESH).arg(&script).output().unwrap();
    assert_eq!(stdout(&output), "hello\n");
    let expected = format!("{}:4:1: command not found: gti\n", script.display());
    assert_eq!(stderr(&output), expected);
}

#[test]
fn runs_code_from_a_pipe() {
    let mut fresh = Command::new(FRESH)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Taking `stdin` out closes it at the end of the line, so fresh sees the end of the code.
    fresh.stdin.take().unwrap().write_all(b"echo one\necho two\n").unwrap();
    assert_eq!(stdout(&fresh.wait_with_output().unwrap()), "one\ntwo\n");
}
