//! Finds the data in text that was written for people: `detect columns` and `parse`.

use indexmap::IndexMap;
use regex::Regex;

use super::formats::value_from_cell;
use super::input::{read_list, read_text};
use super::{Builtin, BuiltinCall, BuiltinResult, texts};
use crate::error::ErrorKind;
use crate::value::Value;

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "detect",
        run: detect,
        has_unix_twin: false,
    },
    Builtin {
        name: "parse",
        run: parse,
        has_unix_twin: false,
    },
];

/// `detect columns`: reads a table made of aligned text, like the output of
/// `ps`, `df` or `docker ps`. The first line has the names of the columns.
fn detect(call: BuiltinCall) -> BuiltinResult {
    if texts(&call.arguments) != ["columns"] {
        let message = "detect: expected `detect columns`, as in `df | detect columns`";
        return Err(ErrorKind::Builtin(message.to_string()));
    }
    let text = read_text("detect columns", call.input)?;
    Ok(Value::List(detect_columns(&text)))
}

/// The name of a column, and where it is in the first line.
struct Column {
    name: String,
    start: usize,
    /// The position after the last character of the name.
    end: usize,
}

fn detect_columns(text: &str) -> Vec<Value> {
    // As lists of characters, because positions in a Rust `String` count bytes.
    let mut lines = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.chars().collect::<Vec<char>>());
    let Some(header) = lines.next() else { return Vec::new() };
    let rows: Vec<Vec<char>> = lines.collect();
    let columns = find_columns(&header, &rows);

    let mut objects = Vec::new();
    for row in &rows {
        let cells = cells_by_position(row, &columns).unwrap_or_else(|| cells_by_word(row, columns.len()));
        let names = columns.iter().map(|column| column.name.clone());
        let values = cells.iter().map(|cell| value_from_cell(cell));
        objects.push(Value::Object(names.zip(values).collect::<IndexMap<_, _>>()));
    }
    objects
}

/// Splits the first line into columns.
///
/// The hard part is a single space between two words. `%CPU %MEM` (from `ps`)
/// are two columns, but `CONTAINER ID` (from `docker`) is one. They are two when
/// some row has something below the second word that starts there.
fn find_columns(header: &[char], rows: &[Vec<char>]) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    let header_words = words(header);

    // Some tables leave out the first name, like `free`. We call that column `name`.
    let first_name_start = header_words.first().map_or(0, |word| word.start);
    let has_text_before = |row: &Vec<char>| words(row).first().is_some_and(|word| word.end < first_name_start);
    if rows.iter().any(has_text_before) {
        columns.push(Column {
            name: "name".to_string(),
            start: 0,
            end: 0,
        });
    }

    for word in header_words {
        if let Some(previous) = columns.last_mut()
            && word.start == previous.end + 1
            && !rows.iter().any(|row| has_own_cell(row, &word))
        {
            previous.name = format!("{} {}", previous.name, word.name);
            previous.end = word.end;
            continue;
        }
        columns.push(word);
    }
    columns
}

/// The words of a line, with their positions.
fn words(line: &[char]) -> Vec<Column> {
    let mut words: Vec<Column> = Vec::new();
    for (position, character) in line.iter().enumerate() {
        if character.is_whitespace() {
            continue;
        }
        match words.last_mut() {
            Some(word) if word.end == position => {
                word.name.push(*character);
                word.end += 1;
            }
            _ => words.push(Column {
                name: character.to_string(),
                start: position,
                end: position + 1,
            }),
        }
    }
    words
}

/// Whether a row has text below a word of the first line, after a space.
fn has_own_cell(row: &[char], word: &Column) -> bool {
    let below_word = row.iter().take(word.end).skip(word.start);
    is_space(row, word.start - 1) && below_word.into_iter().any(|character| !character.is_whitespace())
}

/// Past the end of a line there is only space.
fn is_space(line: &[char], position: usize) -> bool {
    line.get(position).is_none_or(|character| character.is_whitespace())
}

/// Cuts a row in the gaps between the names of the columns:
///
/// ```text
/// CONTAINER ID   CREATED       PORTS
/// 1c2b3a4d5e6f   2 hours ago   80/tcp
///              ^             ^
/// ```
///
/// `None` if there is text all the way across a gap. That happens when a long
/// value pushes the rest of its row to the right.
fn cells_by_position(row: &[char], columns: &[Column]) -> Option<Vec<String>> {
    let mut cells = Vec::new();
    let mut cell_start = 0;
    for (index, column) in columns.iter().enumerate() {
        let cell_end = match columns.get(index + 1) {
            // The last space of the gap, because a cell may be wider than its
            // name and have spaces of its own, like `2 hours ago`.
            Some(next) => (column.end..next.start)
                .rev()
                .find(|position| is_space(row, *position))?,
            None => row.len(),
        };
        let cell: String = row.iter().take(cell_end).skip(cell_start).collect();
        cells.push(cell.trim().to_string());
        cell_start = cell_end;
    }
    Some(cells)
}

/// Gives one word to each column, and the rest of the line to the last one:
/// `root 1 /sbin/init splash` with three columns ends with `/sbin/init splash`.
fn cells_by_word(row: &[char], column_count: usize) -> Vec<String> {
    let line: String = row.iter().collect();
    let mut cells = Vec::new();
    let mut rest = line.trim();
    while cells.len() + 1 < column_count {
        let (word, after_word) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        cells.push(word.to_string());
        rest = after_word.trim_start();
    }
    cells.push(rest.to_string());
    cells
}

/// `parse <template>`: takes the named parts out of each line. With
/// `parse "{user}:{uid}"`, the line `root:0` gives `{user: "root", uid: 0}`.
///
/// Lines that don't look like the template are left out.
fn parse(call: BuiltinCall) -> BuiltinResult {
    let arguments = texts(&call.arguments);
    let [template] = arguments.as_slice() else {
        let message = "parse: expected a template, like `parse \"{user}:{uid}\"`";
        return Err(ErrorKind::Builtin(message.to_string()));
    };
    let (pattern, names) = compile_template(template).map_err(ErrorKind::Builtin)?;

    let mut rows = Vec::new();
    for line in read_list("parse", call.input)? {
        if let Some(parts) = pattern.captures(&line.to_string()) {
            // Part 0 is the whole line, so the fields start at 1.
            let values = parts
                .iter()
                .skip(1)
                .flatten()
                .map(|part| value_from_cell(part.as_str().trim()));
            rows.push(Value::Object(names.iter().cloned().zip(values).collect()));
        }
    }
    Ok(Value::List(rows))
}

/// Turns `{user}:{uid}` into the regular expression `^(.*?):(.*?)$` and the names of its groups.
fn compile_template(template: &str) -> Result<(Regex, Vec<String>), String> {
    let mut pattern = "^".to_string();
    let mut names: Vec<String> = Vec::new();
    let mut rest = template;

    while let Some((literal, after_brace)) = rest.split_once('{') {
        let (name, after_field) = after_brace
            .split_once('}')
            .ok_or(format!("parse: a `{{` is missing its `}}` in `{template}`"))?;
        if name.is_empty() || names.iter().any(|other| other == name) {
            return Err(format!("parse: each field needs its own name in `{template}`"));
        }
        pattern.push_str(&regex::escape(literal));
        // As little text as possible, so that `{key}={value}` splits at the first `=`.
        pattern.push_str("(.*?)");
        names.push(name.to_string());
        rest = after_field;
    }
    if names.is_empty() {
        return Err(format!("parse: `{template}` has no fields, like `{{name}}`"));
    }
    pattern.push_str(&regex::escape(rest));
    pattern.push('$');

    let pattern = Regex::new(&pattern).map_err(|error| format!("parse: {error}"))?;
    Ok((pattern, names))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The detected objects, one per line.
    fn detected(text: &str) -> String {
        detect_columns(text).iter().map(|row| format!("{row}\n")).collect()
    }

    #[test]
    fn detects_names_and_cells_with_spaces() {
        let docker = "\
CONTAINER ID   IMAGE     CREATED        PORTS     NAMES
1c2b3a4d5e6f   nginx     2 hours ago    80/tcp    web
6f5e4d3c2b1a   my/tool   3 days ago               worker one
";
        let expected = r#"{CONTAINER ID: "1c2b3a4d5e6f", IMAGE: "nginx", CREATED: "2 hours ago", PORTS: "80/tcp", NAMES: "web"}
{CONTAINER ID: "6f5e4d3c2b1a", IMAGE: "my/tool", CREATED: "3 days ago", PORTS: null, NAMES: "worker one"}
"#;
        assert_eq!(detected(docker), expected);
    }

    #[test]
    fn detects_numbers_aligned_to_the_right() {
        let df = "\
Filesystem     1K-blocks    Used Available Use% Mounted on
/dev/vda1       10218772 9876543    342229  97% /
tmpfs                 64       0        64   0% /dev
";
        let expected = r#"{Filesystem: "/dev/vda1", 1K-blocks: 10218772, Used: 9876543, Available: 342229, Use%: "97%", Mounted on: "/"}
{Filesystem: "tmpfs", 1K-blocks: 64, Used: 0, Available: 64, Use%: "0%", Mounted on: "/dev"}
"#;
        assert_eq!(detected(df), expected);
    }

    #[test]
    fn detects_rows_pushed_to_the_right_by_a_long_value() {
        let ps = "\
USER         PID %CPU %MEM    VSZ   RSS TTY      COMMAND
root           1  0.0  0.1  22000 13000 ?        /sbin/init splash
ana         4321 12.5  8.0 1164835428 902112 pts/0 chrome --type=gpu
";
        let expected = r#"{USER: "root", PID: 1, %CPU: 0.0, %MEM: 0.1, VSZ: 22000, RSS: 13000, TTY: "?", COMMAND: "/sbin/init splash"}
{USER: "ana", PID: 4321, %CPU: 12.5, %MEM: 8.0, VSZ: 1164835428, RSS: 902112, TTY: "pts/0", COMMAND: "chrome --type=gpu"}
"#;
        // `0` and `0.0` are written the same.
        let expected = expected.replace("0.0", "0").replace("8.0", "8");
        assert_eq!(detected(ps), expected);
    }

    #[test]
    fn names_a_first_column_without_a_name() {
        let free = "        total   used\nMem:    16384   2048\nSwap:       0      0\n";
        let expected = "{name: \"Mem:\", total: 16384, used: 2048}\n{name: \"Swap:\", total: 0, used: 0}\n";
        assert_eq!(detected(free), expected);
    }

    #[test]
    fn detects_nothing_without_rows() {
        assert_eq!(detected(""), "");
        assert_eq!(detected("NAME   AGE\n"), "");
    }

    #[test]
    fn a_template_finds_the_fields() {
        let (pattern, names) = compile_template("[{level}] {key}={value}").unwrap();
        assert_eq!(names, ["level", "key", "value"]);
        let parts = pattern.captures("[info] path=/a=b").unwrap();
        assert_eq!((&parts[1], &parts[2], &parts[3]), ("info", "path", "/a=b"));
        assert!(!pattern.is_match("something else"));
    }

    #[test]
    fn refuses_wrong_templates() {
        for template in ["no fields", "{open", "{}", "{same}:{same}"] {
            assert!(compile_template(template).is_err(), "for {template:?}");
        }
    }
}
