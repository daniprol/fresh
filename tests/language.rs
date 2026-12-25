//! Runs code that uses the language, from variables to background work, through
//! the real `fresh` program.
#![cfg(unix)] // The tests use Unix programs like `printf` and `sh`.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// Runs `fresh -c code` in a folder.
fn run_in(folder: &Path, code: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fresh"))
        .args(["-c", code])
        .current_dir(folder)
        .env_remove("NOT_SET")
        .output()
        .unwrap()
}

/// Runs code and returns what it printed, normal output and errors together.
fn output_in(folder: &Path, code: &str) -> String {
    let output = run_in(folder, code);
    String::from_utf8([output.stdout, output.stderr].concat()).unwrap()
}

/// The same, in an empty folder.
fn output_of(code: &str) -> String {
    output_in(TempDir::new().unwrap().path(), code)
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

// --- Variables and expressions ---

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
    let folder = TempDir::new().unwrap();
    for (name, size) in [("small.txt", 10), ("huge.txt", 3_000_000), ("large.txt", 2_000_000)] {
        fs::write(folder.path().join(name), vec![b'x'; size]).unwrap();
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

// --- Control flow ---

#[test]
fn chooses_with_if() {
    let code = |size: &str| {
        format!(
            "size = {size}; if size > 1mb {{ echo big }} else if size > 1kb {{ echo medium }} else {{ echo small }}"
        )
    };
    assert_eq!(output_of(&code("5mb")), "big\n");
    assert_eq!(output_of(&code("5kb")), "medium\n");
    assert_eq!(output_of(&code("5b")), "small\n");
    assert!(output_of("if 5 { ls }").contains("expected true or false, not a number"));
}

#[test]
fn accepts_else_on_a_new_line() {
    assert_eq!(output_of("if false {\n    echo a\n}\nelse {\n    echo b\n}\n"), "b\n");
}

#[test]
fn repeats_with_for() {
    assert_eq!(output_of("for i in 1..3 { echo $i }"), "1\n2\n3\n");
    assert_eq!(
        output_of("for name in [\"a b\", \"c\"] { printf '[%s]' $name }"),
        "[a b][c]"
    );
    // Each line of a command's output is an item.
    assert_eq!(
        output_of("for line in $(printf 'a b\\nc') { printf '[%s]' $line }"),
        "[a b][c]"
    );
    // A block has no variables of its own, so a loop can add things up.
    assert_eq!(
        output_of("total = 0; for i in 1..4 { total = total + i }; echo $total"),
        "10\n"
    );
    // The first failure ends the loop.
    assert_eq!(
        output_of("for i in 1..3 { echo $i; false }"),
        "1\n-c:1:26: false failed with exit code 1\n"
    );
}

#[test]
fn matches_values() {
    let code = |extension: &str| {
        format!(
            "match \"{extension}\" {{
                \"jpg\" | \"png\" => echo Image,
                \"mp4\" => {{ echo Video; echo Long }}
                other => echo \"What is ${{other}}?\",
            }}"
        )
    };
    assert_eq!(output_of(&code("png")), "Image\n");
    assert_eq!(output_of(&code("mp4")), "Video\nLong\n");
    assert_eq!(output_of(&code("txt")), "What is txt?\n");
    // Without a matching arm, nothing happens.
    assert_eq!(output_of("match 3 { 1 => echo one }; echo end"), "end\n");
    assert!(output_of("match 3 { x => echo any, 3 => echo three }").contains("this can never run"));
}

// --- Functions ---

#[test]
fn calls_functions_with_fn() {
    let greet = "fn greet(name, greeting = \"Hello\") { echo \"${greeting}, ${name}\" }; ";
    assert_eq!(output_of(&format!("{greet} greet(\"Ada\")")), "Hello, Ada\n");
    assert_eq!(output_of(&format!("{greet} greet(\"Ada\", \"Hi\")")), "Hi, Ada\n");
    // A function also works like a command.
    assert_eq!(output_of(&format!("{greet} greet Ada")), "Hello, Ada\n");
    assert!(output_of(&format!("{greet} greet()")).contains("needs 1 to 2 arguments, but it got 0"));
}

#[test]
fn returns_values() {
    assert_eq!(
        output_of("fn area(width, height) { return width * height }; total = area(3, 4) + area(2, 5); echo $total"),
        "22\n"
    );
    // `return` also leaves the loops and blocks that it is inside of.
    let find = "fn find(limit) { for i in 1..10 { if i * i > limit { return i } } }; ";
    assert_eq!(output_of(&format!("{find} find(20)")), "5\n");
    assert_eq!(
        output_of(&format!("{find} result = find(1000); echo ${{result == null}}")),
        "true\n"
    );
    assert_eq!(
        output_of("fn factorial(n) { if n < 2 { return 1 }; return n * factorial(n - 1) }; factorial(10)"),
        "3628800\n"
    );
    assert!(output_of("return 5").contains("`return` only works inside a function"));
}

#[test]
fn keeps_the_variables_of_a_function_inside() {
    assert_eq!(
        output_of("x = 1; fn change() { x = 2; echo $x }; change(); echo $x"),
        "2\n1\n"
    );
}

#[test]
fn connects_functions_with_pipes() {
    // Without a `return`, the next command receives what the function prints.
    assert_eq!(
        output_of("fn report() { echo one; echo two }; report() | rev"),
        "eno\nowt\n"
    );
    assert_eq!(
        output_of("fn numbers() { return [3, 1, 2] }; numbers() | sort | first 2"),
        "1\n2\n"
    );
    assert_eq!(
        output_of("fn double(n) { return n * 2 }; 1..3 | map(double)"),
        "2\n4\n6\n"
    );
}

#[test]
fn runs_commands_in_arrow_functions() {
    let folder = TempDir::new().unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(folder.path().join(name), "text\n").unwrap();
    }
    output_in(
        folder.path(),
        "ls *.txt | parallel(file => cp $file \"${file.stem}.bak\")",
    );
    assert_eq!(fs::read_to_string(folder.path().join("b.bak")).unwrap(), "text\n");

    // A block works too, and a command gives what it prints.
    assert_eq!(
        output_of("1..3 | map(n => { if n == 2 { return \"two\" }; return n })"),
        "1\ntwo\n3\n"
    );
    assert_eq!(
        output_of("[\"ab\", \"cd\"] | map(text => echo $text | rev) | last"),
        "dc\n"
    );
}

// --- Errors ---

#[test]
fn catches_errors() {
    let code = "try { sh -c 'echo no space >&2; exit 3'; echo never } catch (err) { echo ${err.code} ${err.stderr} }";
    let output = run_in(TempDir::new().unwrap().path(), code);
    assert_eq!(output.stdout, b"3 no space\n");
    // The error is still shown when it happens.
    assert_eq!(output.stderr, b"no space\n");
    assert_eq!(output.status.code(), Some(0));

    assert_eq!(
        output_of("try { gti } catch (err) { echo $err.message }"),
        "command not found: gti\n"
    );
    assert_eq!(
        output_of("try { x = 1 / 0 } catch { echo caught }; echo after"),
        "caught\nafter\n"
    );
    assert_eq!(output_of("fn f() { try { return 1 } catch { } }; f()"), "1\n");
    // `exit` is not an error.
    let output = run_in(TempDir::new().unwrap().path(), "try { exit 3 } catch { echo caught }");
    assert_eq!((output.stdout.as_slice(), output.status.code()), (&b""[..], Some(3)));
}

#[test]
fn an_error_inside_catch_is_not_caught() {
    let output = run_in(
        TempDir::new().unwrap().path(),
        "try { false } catch (err) { exit $err.code }; echo never",
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
}

#[test]
fn explains_names_that_are_not_commands() {
    assert!(output_of("x = 5; x").contains("`x` is a variable, not a command. To see it, write `$x`"));
    assert!(output_of("files = ls").contains("a command needs `$(ls)`"));
}

// --- Environment ---

#[test]
fn sets_variables_for_one_block() {
    assert_eq!(
        output_of(
            "env.MODE = \"dev\"; with { MODE: \"test\", PORT: 3000 } { printenv MODE; printenv PORT }; echo $env.MODE ${env.PORT == null}"
        ),
        "test\n3000\ndev true\n"
    );
    // The old values come back after a failure too.
    assert_eq!(
        output_of("env.MODE = \"dev\"; try { with { MODE: \"test\" } { false } } catch { }; echo $env.MODE"),
        "dev\n"
    );
}

// --- Captured output ---

#[test]
fn captures_output() {
    assert_eq!(output_of("name = $(echo Ada); echo \"Hi ${name}!\""), "Hi Ada!\n");
    assert_eq!(output_of("echo $(printf 'a b') x$(echo y)"), "a b xy\n");
    assert_eq!(
        output_of("numbers = [2, 1]; smallest = $($numbers | sort | first); echo $smallest[0]"),
        "1\n"
    );
    // Data from a built-in command stays data.
    assert_eq!(output_of("numbers = $([3, 1, 2] | sort); echo $numbers[0]"), "1\n");
}

#[test]
fn keeps_the_details_of_captured_commands() {
    let code = "result = $(sh -c 'echo out; echo bad >&2; exit 3'); echo $result.code $result.stdout $result.stderr";
    let output = run_in(TempDir::new().unwrap().path(), code);
    assert_eq!(output.stdout, b"3 out bad\n");

    // Whoever uses the output without looking at the code gets the error.
    assert_eq!(
        output_of("x = $(false); echo $x"),
        "-c:1:21: false failed with exit code 1\n"
    );
    assert_eq!(output_of("echo $(false)"), "-c:1:6: false failed with exit code 1\n");
}

#[test]
fn shows_what_a_captured_function_prints() {
    // The value is the result, so the text is shown as usual.
    let report = "fn report() { echo working; return [5] }; ";
    assert_eq!(
        output_of(&format!("{report} x = $(report()); echo ${{x[0]}}")),
        "working\n5\n"
    );
    assert_eq!(
        output_of(&format!("{report} report() | map(n => n + 1)")),
        "working\n6\n"
    );
    // The same for a command inside an arrow function.
    assert_eq!(
        output_of("fn show(n) { echo working; return n }; 1..2 | map(n => show $n)"),
        "working\nworking\n1\n2\n"
    );
}

// --- Redirections ---

#[test]
fn writes_and_reads_files() {
    let folder = TempDir::new().unwrap();
    let output = |code: &str| output_in(folder.path(), code);
    assert_eq!(
        output("echo one > out.txt; echo two >> out.txt; cat out.txt"),
        "one\ntwo\n"
    );
    assert_eq!(output("echo new > out.txt; cat < out.txt"), "new\n");
    assert_eq!(output("rev < out.txt > reversed.txt; cat reversed.txt"), "wen\n");
    assert_eq!(
        output("name = \"my file\"; echo hi > \"${name}.txt\"; cat 'my file.txt'"),
        "hi\n"
    );
    assert_eq!(
        output("ls out.txt | map(file => file.name) > names.txt; cat names.txt"),
        "out.txt\n"
    );
}

#[test]
fn separates_output_and_errors() {
    let folder = TempDir::new().unwrap();
    let output = |code: &str| output_in(folder.path(), code);
    let both = "sh -c 'echo good; echo bad >&2'";
    assert_eq!(output(&format!("{both} err> errors.txt")), "good\n");
    assert_eq!(output("cat errors.txt"), "bad\n");
    assert_eq!(
        output(&format!("{both} > out.txt err> /dev/null; cat out.txt")),
        "good\n"
    );
    assert_eq!(output(&format!("{both} all> all.txt; cat all.txt")), "good\nbad\n");
    // They cover every program of the pipeline.
    assert_eq!(
        output(&format!("{both} | cat err> errors.txt; cat errors.txt")),
        "good\nbad\n"
    );
}

#[test]
fn explains_the_redirections_of_bash() {
    assert!(output_of("cat x 2> errors.txt").contains("write errors to a file with `err> file`"));
    assert!(output_of("ls > a.txt | cat").contains("redirections go at the end of the pipeline"));
}

// --- Background work ---

#[test]
fn runs_code_in_the_background() {
    assert_eq!(
        output_of("task = spawn { sleep 200ms; echo second }; echo first; task.wait(); echo third"),
        "first\nsecond\nthird\n"
    );
    let output = output_of("task = spawn { false }; task.wait(); echo never");
    assert!(output.ends_with("false failed with exit code 1\n") && !output.contains("never"));
}

#[test]
fn background_code_does_not_disturb_the_shell() {
    let folder = TempDir::new().unwrap();
    fs::create_dir(folder.path().join("api")).unwrap();
    fs::write(folder.path().join("api/a.txt"), "").unwrap();
    let output = |code: &str| output_in(folder.path(), code);
    let list = "echo *; ls | map(f => f.path); sh -c 'ls' > names; open names";
    assert_eq!(
        output(&format!("task = spawn {{ cd api; {list} }}; task.wait(); echo *")),
        "a.txt\na.txt\na.txt\nnames\napi\n"
    );
    assert_eq!(
        output("1..3 | parallel(n => { cd api; return $(ls a.txt | map(f => f.name)) }) | map(names => names[0])"),
        "a.txt\na.txt\na.txt\n"
    );
    // `exit` only ends the block.
    assert_eq!(
        output("task = spawn { exit; echo never }; task.wait(); echo after"),
        "after\n"
    );
    assert!(output("task = spawn { exit 3 }; task.wait()").ends_with("`exit` failed with exit code 3\n"));
}

#[test]
fn ends_background_programs() {
    // `cat` holds the output open: `output_of` would wait if anything were left running.
    let start = Instant::now();
    assert_eq!(
        output_of("task = spawn { sh -c 'sleep 30; echo never' }; sleep 100ms; task.kill(); echo killed"),
        "killed\n"
    );
    // Without `kill()`, they end with the shell.
    assert_eq!(output_of("spawn { sh -c 'sleep 30; echo never' }; echo done"), "done\n");
    assert!(start.elapsed() < Duration::from_secs(10));
}
