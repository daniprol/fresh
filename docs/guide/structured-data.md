---
status: planned
description: In fresh, pipelines carry typed values such as tables, sizes and lists instead of plain text.
---

# Structured data

!!! planned "Partly available"

    `ls`, `open`, `sort`, `reverse`, `first` and `last` work today, and so do tables. `filter`, `map`, `sort-by` and
    the form with parentheses, `first(10)`, are planned for phase 2. Until then, write `first 10`.

Say you want the names of all files over 1 MB in the current folder, sorted. In fresh you write:

```fresh
ls | filter(f => f.size > 1mb) | map(f => f.name) | sort
```

You can read it from left to right: list the files, keep the big ones, take their names, sort them.
This page explains what makes that line possible.

## The problem with text

In Bash, every command prints text, and the next command has to work out what that text means:

=== "fresh"

    ```fresh
    ls | filter(f => f.size > 1mb) | map(f => f.name) | sort
    ```

=== "Bash"

    ```bash
    ls -l | awk '$5 > 1048576 { print $9 }' | sort
    ```

The Bash version has three hidden traps:

- You have to know that the size is column 5 and the name is column 9.
- You have to write 1 MB as `1048576`.
- `awk` splits on spaces, so a file called `report 2026.pdf` comes out as `report`.

Experienced Bash users avoid parsing `ls` and reach for `find` instead. That works well, but it means
learning another small language for each question you ask.

The cause is the same every time. `ls` knew the size and the name of each file, then flattened
them into a line of text. The next command has to guess them back.

## Pipelines carry values

Built-in commands in fresh skip the flattening. They pass real values to each other, in memory:

```mermaid
graph LR
  A[ls] -->|table of files| B[filter]
  B -->|smaller table| C[map]
  C -->|list of names| D[sort]
  D -->|sorted list| E[your terminal]
```

A value has a type. A file size is a size, not the characters `2.4M`, so you can compare it with
`1mb` directly. A name is one string, however many spaces it contains.

Text only appears at the very end, when fresh prints the result for you to read.

## `ls` returns a table

Run `ls` and you see a table. In a folder with three files, it prints something like this
(the `path` and `modified` columns are left out here to save space):

```text
╭─────────────────┬──────┬────────╮
│ name            │ type │ size   │
├─────────────────┼──────┼────────┤
│ intro.mp4       │ file │ 48mb   │
│ notes.md        │ file │ 3kb    │
│ report 2026.pdf │ file │ 2mb    │
╰─────────────────┴──────┴────────╯
```

The borders are only decoration. Underneath, a table is a list of objects, one per row, all with
the same fields. If you know JSON, you already know the shape. Each file has these fields:

| Field | What it holds |
| --- | --- |
| `name` | The file name |
| `path` | The path to the file, from the current folder |
| `type` | `"file"`, `"dir"` or `"broken link"` |
| `size` | The size, as a [size value](../reference/types-and-units.md) |
| `modified` | When the file last changed, as text like `2026-12-24 18:30:00` |

## Ask questions with `filter`

`filter` keeps the rows for which your function returns `true`:

```fresh
ls | filter(f => f.size > 1mb)
```

`f => f.size > 1mb` is an arrow function. `f` is one row, and the part after `=>` is the
result. JavaScript uses the same notation. In Python it would be `lambda f: f.size > 1_048_576`.

For the folder above, the result would be a smaller table:

```text
╭─────────────────┬──────┬────────╮
│ name            │ type │ size   │
├─────────────────┼──────┼────────┤
│ intro.mp4       │ file │ 48mb   │
│ report 2026.pdf │ file │ 2mb    │
╰─────────────────┴──────┴────────╯
```

Combine conditions with `and`, `or` and `not`:

```fresh
ls | filter(f => f.type == "file" and f.size < 10kb)
```

## Reshape with `map`

`map` runs your function on every row and collects the results. Return a field to get a plain list:

```fresh
ls | map(f => f.name)
```

Return an object to build a new table with only the columns you want:

```fresh
ls | map(f => { file: f.name, bytes: f.size })
```

## Put things in order

Use `sort` for a list of plain values, and `sort-by` for a table, where you name the field to sort on:

```fresh
ls | map(f => f.name) | sort
ls | sort-by(size)
```

`reverse` turns a list around. `first` and `last` keep part of it:

```fresh
ls | sort-by(name) | first(10)
ls | sort-by(size) | last(3)
```

## Read data files with `open`

`ls` is only one source of structured data. `open` reads a file and, for `.json`, `.csv`, `.yaml` and
`.toml`, turns the content into values. Take this `orders.json`:

```json
[
  { "customer": "Ada", "total": 250 },
  { "customer": "Grace", "total": 80 }
]
```

The commands you used on files work on orders too:

```fresh
open orders.json | filter(o => o.total > 100) | map(o => o.customer)
```

Any other file, such as `notes.txt`, comes back as one string.

## What about `git`, `docker` and `grep`?

External programs still speak text, and fresh runs them like any other shell does. When you want to use
their output as data, a converter turns the text into values first:

```fresh
ps | detect columns | filter(p => p.CMD == "node")
```

[Converting text to data](converting-text-to-data.md) shows how they work.

## Next steps

- [Functions](functions.md) covers arrow functions and named functions.
- [Types and units](../reference/types-and-units.md) lists every kind of value.
- [Built-in commands](../reference/built-in-commands.md) has the full list of commands.
