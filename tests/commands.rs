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
    assert_eq!(output_of("yes | first 2"), "y\ny\n");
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
fn ls_gives_a_table() {
    let folder = example_folder();
    fs::write(folder.path().join("a.log"), "x".repeat(1536)).unwrap();
    std::os::unix::fs::symlink("missing", folder.path().join("link")).unwrap();
    let print = |code: &str| stdout(&run_in(folder.path(), code));

    let table = print("ls");
    assert!(table.starts_with("name            path            type         size   modified\n"));
    assert!(!table.contains(".hidden.log"));
    // Leaves out `modified`, which is different each time.
    let rows = |code: &str| print(&format!("{code} | to csv | cut -d , -f 1-4 | tail -n +2"));
    assert_eq!(rows("ls src"), "main.rs,src/main.rs,file,0\n");
    assert_eq!(rows("ls [ab].log"), "a.log,a.log,file,1536\nb.log,b.log,file,0\n");
    assert_eq!(rows("ls link"), "link,link,broken link,7\n");
    // A folder is a row of its own when there are several paths.
    assert!(rows("ls src a.log").starts_with("src,src,dir,"));

    // With a flag, it is the Unix program.
    assert_eq!(print("ls -a src"), ".\n..\nmain.rs\n");
    assert_eq!(
        stderr(&run("ls missing")),
        "-c:1:1: ls: missing: No such file or directory\n"
    );
}

#[test]
fn opens_files_as_data() {
    let folder = TempDir::new().unwrap();
    let write = |name: &str, content: &[u8]| fs::write(folder.path().join(name), content).unwrap();
    write("notes.txt", b"one\ntwo\n");
    write("people.csv", b"\xef\xbb\xbfname,age\nAna,31\nBo,7\n");
    write("broken.json", b"{\"a\": 1");
    write("photo.png", b"\x89PNG\xff");

    let print = |code: &str| stdout(&run_in(folder.path(), code));
    assert_eq!(print("open notes.txt"), "one\ntwo\n");
    assert_eq!(print("open people.csv"), "name  age\nAna    31\nBo      7\n");
    assert_eq!(
        print("open people.csv | to yaml"),
        "- name: Ana\n  age: 31\n- name: Bo\n  age: 7\n"
    );

    let fail = |code: &str| stderr(&run_in(folder.path(), code));
    assert!(fail("open broken.json").starts_with("-c:1:1: open: broken.json: EOF while parsing"));
    assert_eq!(
        fail("open photo.png"),
        "-c:1:1: open: photo.png: it is not a text file\n"
    );
    assert!(fail("open .").contains("is a folder"));
}

#[test]
fn turns_text_into_data_and_back() {
    assert_eq!(
        output_of(r#"echo '{"b": 1, "a": [true]}' | from json"#),
        "b  1\na  [true]\n"
    );
    assert_eq!(
        output_of(r#"printf 'id,name\n1,Ana\n' | from csv | to json"#),
        "[\n  {\n    \"id\": 1,\n    \"name\": \"Ana\"\n  }\n]\n"
    );
    assert_eq!(
        output_of(r#"printf 'root:0\n# comment\nana:1000\n' | parse "{user}:{uid}""#),
        "user  uid\nroot     0\nana   1000\n"
    );
    assert_eq!(
        output_of(r#"printf 'NAME   AGE\nweb    2 days\n' | detect columns"#),
        "NAME  AGE\nweb   2 days\n"
    );
    // A program reads each object as a line of JSON.
    assert_eq!(
        output_of(r#"printf 'a\n1\n2\n' | from csv | cat"#),
        "{\"a\":1}\n{\"a\":2}\n"
    );
    assert!(stderr(&run("echo hi | from xml")).contains("unknown format `xml`"));
    assert!(stderr(&run("from json")).contains("there is nothing to read"));
}

#[test]
fn works_on_lists() {
    let letters = "printf 'b\\nc\\na\\n'";
    assert_eq!(output_of(&format!("{letters} | sort")), "a\nb\nc\n");
    assert_eq!(output_of(&format!("{letters} | sort | reverse | first 2")), "c\nb\n");
    assert_eq!(output_of(&format!("{letters} | last")), "a\n");
    assert_eq!(output_of(&format!("{letters} | last 10")), "b\nc\na\n");
    assert_eq!(output_of(&format!("{letters} | sort -r")), "c\nb\na\n");
    assert!(stderr(&run("ls / | sort")).contains("Choose a field"));
    assert!(stderr(&run("ls / | first many")).contains("not `many`"));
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

    // Everything starts from the new folder: files, wildcards, redirections and programs.
    let print = |code: &str| stdout(&run_in(folder.path(), code));
    assert_eq!(print("cd src; echo *.rs ./*.rs ../a.*"), "main.rs ./main.rs ../a.log\n");
    assert_eq!(print("cd src; ls | map(f => f.path)"), "main.rs\n");
    assert_eq!(print("cd src; echo hi > new.txt; cd ..; open src/new.txt"), "hi\n");
}

#[test]
fn stays_in_the_folder_when_cd_fails() {
    let folder = example_folder();
    for (code, reason) in [
        ("cd missing", "missing: No such file or directory"),
        ("cd a.log", "a.log: Not a directory"),
        // An empty variable must not mean the current folder.
        ("target = \"\"; cd $target; rm a.log", ": No such file or directory"),
    ] {
        let output = run_in(folder.path(), code);
        assert!(stderr(&output).ends_with(&format!("cd: {reason}\n")), "for {code:?}");
        assert_eq!(output.status.code(), Some(1));
    }
    assert!(folder.path().join("a.log").exists());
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

/// Runs one of the scripts in `examples/` in a folder.
fn run_example(name: &str, folder: &Path) -> Output {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join(name);
    Command::new(FRESH).arg(script).current_dir(folder).output().unwrap()
}

#[test]
fn runs_the_example_that_cleans_logs() {
    let folder = TempDir::new().unwrap();
    let output = run_example("clean-logs.fresh", folder.path());
    assert_eq!(stdout(&output), "There is no folder called logs here\n");
    assert_eq!(output.status.code(), Some(1));

    let logs = folder.path().join("logs");
    fs::create_dir(&logs).unwrap();
    for (name, size) in [("web.log", 3 << 20), ("old api.log", 2 << 20), ("small.log", 5)] {
        fs::write(logs.join(name), vec![b'x'; size]).unwrap();
    }
    let output = run_example("clean-logs.fresh", folder.path());
    assert_eq!(stderr(&output), "");
    assert_eq!(
        stdout(&output),
        "Compressing 2 files:\n- old api.log (2mb)\n- web.log (3mb)\nDone with 5mb of logs\n"
    );
    assert!(logs.join("old api.log.gz").exists() && logs.join("small.log").exists());
    assert!(!logs.join("web.log").exists());

    let output = run_example("clean-logs.fresh", folder.path());
    assert_eq!(stdout(&output), "No log is larger than 1mb\n");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn runs_the_example_that_deploys() {
    let folder = TempDir::new().unwrap();
    fs::create_dir(folder.path().join("one")).unwrap();
    fs::write(
        folder.path().join("servers.json"),
        r#"[{"name": "web-1", "folder": "one"}, {"name": "web-2", "folder": "missing"}]"#,
    )
    .unwrap();
    let output = run_example("deploy.fresh", folder.path());
    assert_eq!(stderr(&output), "");
    assert_eq!(
        stdout(&output),
        "server  result\nweb-1   ok\nweb-2   failed with code 1\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let copied = fs::read_to_string(folder.path().join("one/app-1.0.txt")).unwrap();
    assert_eq!(copied, "built for production\n");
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
