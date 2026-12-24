//! Shows a value to people: tables for structured data, plain text for the rest.
//!
//! In a terminal, a table has borders, colors and the width of the window. When
//! the output goes to a file, it is only text in columns.

use std::io::{IsTerminal, Write};

use comfy_table::presets::NOTHING;
use comfy_table::{
    Attribute, Cell, CellAlignment, Color, ContentArrangement, ContentLineStyle, LineStyle, Table, TableStyle,
};
use indexmap::{IndexMap, IndexSet};

use crate::value::Value;

/// The lines around and inside a table in the terminal.
const BORDERS: TableStyle = TableStyle::new()
    .top_border(LineStyle::new('╭', '─', '┬', '╮'))
    .header_lines(ContentLineStyle::new('│', '│', '│'))
    .header_separator(LineStyle::new('├', '─', '┼', '┤'))
    .content_lines(ContentLineStyle::new('│', '│', '│'))
    .bottom_border(LineStyle::new('╰', '─', '┴', '╯'));

/// A list or an object inside a cell is shown in full up to this many
/// characters, and as `[12 items]` or `{5 fields}` when it is longer.
const LONGEST_NESTED_VALUE: usize = 40;

/// Prints the result of a pipeline.
pub fn print(value: &Value) -> std::io::Result<()> {
    let mut output = std::io::stdout();
    let for_terminal = output.is_terminal();
    // Not `print!`, which would crash the shell if the output is closed.
    output.write_all(render(value, for_terminal).as_bytes())?;
    output.flush()
}

/// The names of all the columns of a table, in the order they first appear.
/// `None` if the list isn't a table, which is a list with only objects in it.
pub fn column_names(rows: &[Value]) -> Option<Vec<String>> {
    // An `IndexSet` ignores repeated names and keeps the order.
    let mut names = IndexSet::new();
    for row in rows {
        let Value::Object(fields) = row else { return None };
        names.extend(fields.keys().cloned());
    }
    Some(names.into_iter().collect())
}

/// The text to print, or to write to a file (then `for_terminal` is `false`).
/// It ends with a newline unless it is empty.
pub fn render(value: &Value, for_terminal: bool) -> String {
    match value {
        // Commands like `cd` give null, so running one for each file has nothing to show.
        Value::List(items) if items.iter().all(|item| *item == Value::Null) => String::new(),
        Value::List(rows) => match column_names(rows) {
            Some(names) if !names.is_empty() => table_of_rows(rows, &names, for_terminal),
            _ => value.to_lines(),
        },
        Value::Object(fields) if !fields.is_empty() => table_of_fields(fields, for_terminal),
        _ => value.to_lines(),
    }
}

/// One row per object, with the names of the fields at the top.
fn table_of_rows(rows: &[Value], names: &[String], for_terminal: bool) -> String {
    let mut table = new_table(for_terminal);
    table.set_header(names.iter().map(|name| name_cell(name)));
    for row in rows {
        if let Value::Object(fields) = row {
            // An object without one of the fields leaves that cell empty.
            table.add_row(names.iter().map(|name| value_cell(fields.get(name))));
        }
    }
    finish(&table)
}

/// A single object: one row per field, with its name on the left.
fn table_of_fields(fields: &IndexMap<String, Value>, for_terminal: bool) -> String {
    let mut table = new_table(for_terminal);
    for (name, value) in fields {
        let value = value_cell(Some(value)).set_alignment(CellAlignment::Left);
        table.add_row([name_cell(name), value]);
    }
    finish(&table)
}

fn new_table(for_terminal: bool) -> Table {
    let mut table = Table::new();
    if for_terminal {
        table.load_style(BORDERS);
        // Long text continues on the next line of its cell, to fit in the window.
        // Some terminals say that they are 0 wide, which means "unknown".
        if table.width() != Some(0) {
            table.set_content_arrangement(ContentArrangement::Dynamic);
        }
    } else {
        table.load_style(NOTHING);
        table.force_no_tty();
    }
    table
}

/// Without borders, `comfy-table` still leaves a space around each line.
fn finish(table: &Table) -> String {
    table
        .lines()
        .map(|line| {
            let line = line.strip_prefix(' ').unwrap_or(&line);
            format!("{}\n", line.trim_end())
        })
        .collect()
}

fn name_cell(name: &str) -> Cell {
    Cell::new(name).fg(Color::Cyan).add_attribute(Attribute::Bold)
}

/// Numbers go to the right, so that their digits line up.
fn value_cell(value: Option<&Value>) -> Cell {
    let Some(value) = value else { return Cell::new("") };
    let text = value.to_string();
    let is_long = text.chars().count() > LONGEST_NESTED_VALUE;
    match value {
        Value::Null => Cell::new(""),
        Value::Int(_) | Value::Float(_) | Value::Size(_) | Value::Duration(_) => {
            Cell::new(text).set_alignment(CellAlignment::Right)
        }
        Value::List(items) if is_long => Cell::new(format!("[{}]", count(items.len(), "item"))),
        Value::Object(fields) if is_long => Cell::new(format!("{{{}}}", count(fields.len(), "field"))),
        _ => Cell::new(text),
    }
}

/// `1 item` or `3 items`.
fn count(amount: usize, noun: &str) -> String {
    let plural = if amount == 1 { "" } else { "s" };
    format!("{amount} {noun}{plural}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Value {
        Value::String(text.to_string())
    }

    fn object(fields: &[(&str, Value)]) -> Value {
        let fields = fields.iter().map(|(name, value)| (name.to_string(), value.clone()));
        Value::Object(fields.collect())
    }

    #[test]
    fn shows_a_list_of_objects_as_a_table() {
        let files = Value::List(vec![
            object(&[("name", string("a.log")), ("size", Value::Size(1536))]),
            object(&[("name", string("long name.log")), ("lines", Value::Int(7))]),
        ]);
        let expected = "\
name           size   lines
a.log          1.5kb
long name.log             7
";
        assert_eq!(render(&files, false), expected);
        assert!(render(&files, true).starts_with('╭'));
    }

    #[test]
    fn shows_an_object_with_one_field_per_line() {
        let long_list = Value::List(vec![string("a text with some length"); 3]);
        let package = object(&[
            ("name", string("fresh")),
            ("edition", Value::Int(2024)),
            ("tags", Value::List(vec![string("cli")])),
            ("authors", long_list),
        ]);
        let expected = "\
name     fresh
edition  2024
tags     [\"cli\"]
authors  [3 items]
";
        assert_eq!(render(&package, false), expected);
    }

    #[test]
    fn shows_other_values_as_text() {
        assert_eq!(render(&string("hello"), true), "hello\n");
        assert_eq!(render(&Value::List(vec![Value::Int(1), Value::Int(2)]), true), "1\n2\n");
        assert_eq!(render(&Value::List(vec![]), true), "");
        assert_eq!(render(&Value::List(vec![Value::Null, Value::Null]), true), "");
        assert_eq!(render(&object(&[]), true), "{}\n");
    }
}
