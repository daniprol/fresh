//! Runs code that uses variables, expressions and functions through the real
//! `fresh` program.
#![cfg(unix)] // The tests use Unix programs like `printf`.

use std::process::Command;

/// Runs code and returns what it printed, normal output and errors together.
fn output_of(code: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_fresh"))
        .args(["-c", code])
        .env_remove("NOT_SET")
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    String::from_utf8(text).unwrap()
}

/// The message of the error, without its place in the code.
fn error_of(code: &str) -> String {
    let output = output_of(code);
    let message = output.splitn(4, ':').nth(3);
    message
        .unwrap_or_else(|| panic!("no error in {output:?}"))
        .trim()
        .to_string()
}

#[test]
fn uses_variables_in_commands() {
    assert_eq!(output_of("x = 5; echo $x"), "5\n");
    // Never split at spaces, and never expanded as a wildcard.
    assert_eq!(
        output_of("name = \"a *  b\"; printf \"[%s]\" $name x$name"),
        "[a *  b][xa *  b]"
    );
    assert_eq!(output_of("user = {names: [\"Ada\"]}; echo $user.names[0]."), "Ada.\n");
    assert_eq!(
        output_of("folder = \"src\"; echo $folder/main.rs ${folder}.txt"),
        "src/main.rs src.txt\n"
    );
    // A list becomes one argument for each item.
    assert_eq!(
        output_of("files = [\"a b\", \"c\"]; printf \"[%s]\" $files"),
        "[a b][c]"
    );
    assert_eq!(output_of("echo '$x' \\$x"), "$x $x\n");
}

#[test]
fn puts_values_inside_text() {
    assert_eq!(output_of("n = 2; echo \"${n} + 1 = ${n + 1}\""), "2 + 1 = 3\n");
    assert_eq!(output_of(r#"echo "${"nested ${1 + 1}"}" "\${x}""#), "nested 2 ${x}\n");
}

#[test]
fn changes_the_inside_of_a_variable() {
    let code = "user = {name: \"Ada\"}; user.tags = [1, 2]; user.tags[-1] = 3; echo \"${user}\"";
    assert_eq!(output_of(code), "{name: \"Ada\", tags: [1, 3]}\n");
    assert!(error_of("user.name = 1").starts_with("there is no variable called `user`"));
}

#[test]
fn reads_and_sets_environment_variables() {
    assert_eq!(
        output_of("env.PORT = 3000; printenv PORT; echo $env.PORT"),
        "3000\n3000\n"
    );
    assert_eq!(output_of("missing = env.NOT_SET == null; echo $missing"), "true\n");
    assert!(error_of("env = 5").starts_with("write `env.NAME"));
    // A program never receives the text "null" by accident.
    assert_eq!(error_of("cat $env.NOT_SET"), "one of the arguments is null, not text");
}

#[test]
fn starts_pipelines_with_values() {
    assert_eq!(output_of("1 + 2 * 3"), "7\n");
    assert_eq!(output_of("[3, 1, 2] | sort"), "1\n2\n3\n");
    assert_eq!(output_of("names = [\"b\", \"a\"]; $names | sort | first(1)"), "a\n");
    assert_eq!(output_of("1..3 | rev"), "1\n2\n3\n");
    assert!(error_of("ls | 5").starts_with("this is a value"));
}

#[test]
fn filters_and_transforms_lists() {
    assert_eq!(
        output_of("1..6 | filter(n => n % 2 == 0) | map(n => n * n)"),
        "4\n16\n36\n"
    );
    assert_eq!(output_of("printf 'one\\ntwo\\n' | map(line => line.length)"), "3\n3\n");
    assert_eq!(output_of("1..100 | parallel(n => n * 2) | last 2"), "198\n200\n");
    assert_eq!(
        error_of("1..3 | filter(n => n)"),
        "filter: the function must give true or false, not a number"
    );
    assert!(error_of("1..3 | map(5)").starts_with("map: expected a function"));
}

#[test]
fn sorts_by_a_field_or_a_function() {
    let users = "users = [{name: \"Bo\", age: 40}, {name: \"Ada\", age: 36}]; ";
    for sort in [
        "sort-by(age)",
        "sort-by age",
        "sort-by(\"age\")",
        "sort-by(user => user.age)",
    ] {
        let code = format!("{users} $users | {sort} | map(user => user.name)");
        assert_eq!(output_of(&code), "Ada\nBo\n", "for {sort}");
    }
    assert!(error_of(&format!("{users} $users | sort-by(size)")).starts_with("there is no field `size`"));
}

#[test]
fn runs_the_phase_2_milestone() {
    let folder = tempfile::TempDir::new().unwrap();
    for (name, size) in [("small.txt", 10), ("huge.txt", 3_000_000), ("large.txt", 2_000_000)] {
        std::fs::write(folder.path().join(name), vec![b'x'; size]).unwrap();
    }
    let folder = folder.path().display();
    let code = format!("ls {folder} | filter(f => f.size > 1mb) | sort-by(size) | map(f => f.stem)");
    assert_eq!(output_of(&code), "large\nhuge\n");
}

#[test]
fn calls_functions() {
    assert_eq!(output_of("double = x => x * 2; double(4)"), "8\n");
    // A function remembers the variables of the function that created it, and
    // sees the global ones as they are now.
    assert_eq!(output_of("adder = n => x => x + n; add = adder(2); add(3)"), "5\n");
    assert_eq!(output_of("n = 1; get = () => n; n = 2; get()"), "2\n");
    // What comes from the pipe is the first argument.
    assert_eq!(output_of("add = (a, b) => a + b; 5 | add(1)"), "6\n");

    assert_eq!(error_of("f = x => x; f()"), "`x => ...` needs 1 argument, but it got 0");
    assert!(error_of("f = x => f(x); f(1)").contains("Does it call itself forever?"));
    assert_eq!(
        error_of("x = 5; x()"),
        "this is a number, not a function, so it can't be called"
    );
}

#[test]
fn points_inside_the_function_that_failed() {
    let code = "1..3 | map(n => n.size)";
    assert_eq!(output_of(code), "-c:1:17: a number has no field `size`\n");
}
