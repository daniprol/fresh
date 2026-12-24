---
status: planned
description: Turn the text output of external tools into tables and lists, and turn values back into text.
---

# Converting text to data

!!! planned "Planned for phase 3"

    This page describes the design. The feature is not available yet.

Tools like `curl`, `ps` and `git` print text. A converter turns that text into
[structured data](structured-data.md), so you can filter and sort it by field:

```fresh
curl https://api.example.com/users | from json | filter(u => u.active) | map(u => u.name)
```

`from json` reads the response and passes on a list of users. From there on, you work with
values.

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

`from lines` gives you a list with one string per line. This shows the last 20 lines of a log that
are not empty:

```fresh
cat app.log | from lines | filter(line => line != "") | last(20)
```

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
ps | detect columns | filter(p => p.CMD == "node") | map(p => p.PID)
```

In Bash you would count columns instead of naming them:

```bash
ps | awk '$4 == "node" { print $1 }'
```

## Lines with a pattern: `parse`

When lines follow a fixed pattern, describe it with a template. Text in braces is a field name, and
everything else must match as written:

```fresh
git log "--format=%h: %an" | parse "{hash}: {author}"
```

Git prints lines such as `a1b2c3d: Ada Lovelace`. `parse` would turn them into a table like this:

```text
┌─────────┬──────────────┐
│ hash    │ author       │
├─────────┼──────────────┤
│ a1b2c3d │ Ada Lovelace │
│ 9f8e7d6 │ Grace Hopper │
└─────────┴──────────────┘
```

You don't have to write a regular expression. fresh builds one from the template.

!!! note "Braces with and without a dollar sign"

    `{hash}` in a template names a field. `${hash}` in a double-quoted string inserts the value of a
    variable. See [Variables and strings](variables-and-strings.md).

## Back to text: `to`

`to json`, `to csv` and `to yaml` go the other way. Use them to save a result, or to change a file from
one format to another:

```fresh
ls | filter(f => f.size > 1mb) | to csv > big-files.csv
open config.toml | to json > config.json
```

`>` writes the result to a file. See [Redirections and capture](redirections-and-capture.md).

## What happens between two commands

A pipeline can mix built-in commands and external programs. What travels through each `|`
depends on what is on either side:

| From | To | What is passed |
| --- | --- | --- |
| Built-in | Built-in | The value itself, in memory |
| External | External | Raw bytes, through a normal pipe from the operating system |
| External | Built-in | A stream of bytes, which a converter turns into a value |
| Built-in | External | The value written out as text |

Two things follow from this table.

**External pipelines behave as you expect.** In `cat huge.log | grep ERROR`, the data goes straight from
one program to the other. fresh does not load it into memory, so the size of the log does not matter.

**You can choose the text an external program receives.** When its format matters, convert the value
yourself before passing it on:

```fresh
ls | to json | jq ".[0].name"
```

## Next steps

- [Structured data](structured-data.md) explains `filter`, `map` and `sort-by`.
- [Built-in commands](../reference/built-in-commands.md) lists every converter.
