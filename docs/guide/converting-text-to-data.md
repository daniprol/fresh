---
description: Turn the text output of external tools into tables and lists, and turn values back into text.
---

# Converting text to data

Tools like `curl`, `ps` and `git` print text. A converter turns that text into
[structured data](structured-data.md), so the next commands can work with fields:

```fresh
curl -s https://api.github.com/repos/rust-lang/rust/tags | from json | first 3
```

`from json` reads the response and passes on a list of objects, which fresh prints as a table.

!!! planned "With functions, from phase 2"

    `filter`, `map` and `sort-by` are not available yet. With them, you will be able to ask for
    `... | from json | filter(u => u.active)`.

## Which converter to use

| The text looks like | Use |
| --- | --- |
| JSON, CSV, YAML or TOML | `from json`, `from csv`, `from yaml`, `from toml` |
| One item per line | `from lines` |
| Aligned columns with a header row | `detect columns` |
| Lines that follow a pattern | `parse "{name}: {value}"` |

If the data is in a file with a `.json`, `.csv`, `.yaml` or `.toml` extension, you don't need a converter.
`open` picks the right one for you.

## One item per line: `from lines`

`from lines` gives you a list with one string per line:

```fresh
git branch | from lines | to json
```

You rarely need it. `sort`, `reverse`, `first`, `last` and `parse` already read the output of a program as lines, so
`git branch | sort` works.

## Aligned columns: `detect columns`

Many tools print a table for humans, with a header row and columns lined up with spaces. `ps`, `df` and
`docker ps` all do this. `ps` prints something like:

```text
    PID TTY          TIME CMD
   4021 pts/0    00:00:01 bash
   4388 pts/0    00:00:12 node
```

`detect columns` uses the header row to name the fields, and gives you one object per line:

```fresh
ps | detect columns | last 5
```

Names with a space, such as `CONTAINER ID` in `docker ps`, stay in one piece, and so do cells such as
`2 hours ago`. A cell with nothing in it is `null`.

## Lines with a pattern: `parse`

When lines follow a fixed pattern, describe it with a template. Text in braces is a field name, and
everything else must match as written:

```fresh
git log "--format=%h: %an" | parse "{hash}: {author}"
```

Git prints lines such as `a1b2c3d: Ada Lovelace`. `parse` would turn them into a table like this:

```text
╭─────────┬──────────────╮
│ hash    │ author       │
├─────────┼──────────────┤
│ a1b2c3d │ Ada Lovelace │
│ 9f8e7d6 │ Grace Hopper │
╰─────────┴──────────────╯
```

You don't have to write a regular expression. fresh builds one from the template. Lines that don't match the
template are left out, and there is no way to match a literal `{`.

!!! note "Braces with and without a dollar sign"

    `{hash}` in a template names a field. `${hash}` in a double-quoted string inserts the value of a
    variable. See [Variables and strings](variables-and-strings.md).

## Numbers in text

CSV files, aligned columns and templates don't say which parts are numbers, so fresh looks at each one. `31` and
`-1.5` become numbers, `true` and `false` become booleans, and an empty cell becomes `null`. Anything that would
lose something as a number stays text, such as the zip code `08001` or the phone number `+34600`.

## Back to text: `to`

`to json`, `to csv` and `to yaml` go the other way. Use them to save a result, or to change a file from
one format to another:

```fresh
ls | to csv
open config.toml | to json
```

Sizes are written in bytes and durations in milliseconds, because other programs read numbers more easily than
`1.5kb`.

## What happens between two commands

A pipeline can mix built-in commands and external programs. What travels through each `|`
depends on what is on either side:

| From | To | What is passed |
| --- | --- | --- |
| Built-in | Built-in | The value itself, in memory |
| External | External | Raw bytes, through a normal pipe from the operating system |
| External | Built-in | A stream of bytes, read as text by a converter and as lines by commands like `first` |
| Built-in | External | Text with one item per line, where objects are JSON |

Two things follow from this table.

**External pipelines behave as you expect.** In `cat huge.log | grep ERROR`, the data goes straight from
one program to the other. fresh does not load it into memory, so the size of the log does not matter.

**You can choose the text an external program receives.** Each object arrives as one line of JSON, so
`ls | jq .name` works. When a program needs another format, convert the value yourself before passing it on:

```fresh
ls | to csv | cut -d , -f 1
```

## Next steps

- [Structured data](structured-data.md) explains `filter`, `map` and `sort-by`.
- [Built-in commands](../reference/built-in-commands.md) lists every converter.
