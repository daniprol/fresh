---
description: Every command built into fresh, with its signature, an example and the phase it arrives in.
---

# Built-in commands

These commands are part of fresh itself. Anything else you type runs as an external program.

fresh is built in [four phases](../roadmap.md). `cd`, `echo` and `exit` work today. The others are planned,
so this page describes their design.

| Command | What it does | Phase |
| --- | --- | --- |
| [`cd`](#cd) | Change the current folder | 1, available |
| [`echo`](#echo) | Print text | 1, available |
| [`exit`](#exit) | Leave the shell | 1, available |
| [`sleep`](#sleep) | Wait | 2, planned |
| [`ls`](#ls) | List files as a table | 2, planned |
| [`open`](#open) | Read a file | 2, planned |
| [`filter`](#filter) | Keep matching items | 2, planned |
| [`map`](#map) | Transform each item | 2, planned |
| [`sort`](#sort) | Sort a list | 2, planned |
| [`sort-by`](#sort-by) | Sort a table by a field | 2, planned |
| [`first`, `last`](#first-and-last) | Keep the first or last items | 2, planned |
| [`parallel`](#parallel) | Run a function on many items at once | 3, planned |
| [`from`](#from) | Turn text into data | 3, planned |
| [`to`](#to) | Turn data into text | 3, planned |
| [`detect columns`](#detect-columns) | Turn aligned columns into a table | 3, planned |
| [`parse`](#parse) | Extract fields from each line | 3, planned |

**How to read the signatures.** `[dir]` is optional, `<path>` is required, and `...` means any
number can follow. Commands with parentheses take them directly after the name, without a space: `first(5)`.
`fn` stands for a function, usually an arrow function such as `f => f.name`.

## Names shared with Unix programs

`echo` is also a program on your system, and so are `ls` and `sort`. The built-in wins, **except when the first
argument is a flag**. `echo hello` is the built-in, and `echo -n hello` runs the Unix program. The built-in
`ls` and `sort` will follow the same rule, so `ls -la | grep Cargo` keeps working.

## Phase 1: available

### cd

`cd [dir]` changes the current folder of the shell. Without a folder it goes to your home folder, and `cd -`
goes back to the previous one.

```fresh
cd projects/fresh
```

### echo

`echo [args...]` prints its arguments, separated by spaces.

```fresh
echo "Files to check:" *.md
```

### exit

`exit [code]` leaves the shell. The code is a number from 0 to 255, and 0 if you leave it out.

```fresh
exit 1
```

## Phase 2: planned

!!! planned "Planned for phase 2"

    These commands are not available yet. Until then, names like `ls`, `sleep` and `sort` run the
    programs installed on your system.

### sleep

`sleep <duration>` waits for the given [duration](types-and-units.md).

```fresh
sleep 500ms
```

### ls

`ls [path]` returns a table of files with the fields `name`, `path`, `type` (`"file"` or `"dir"`), `size`
and `modified`.

```fresh
ls src
```

### open

`open <path>` reads a file. `.json`, `.csv`, `.yaml` and `.toml` files become structured values. Any other
file becomes a string.

```fresh
open orders.json
```

### filter

`filter(fn)` keeps the items for which the function returns `true`.

```fresh
ls | filter(f => f.size > 1mb)
```

### map

`map(fn)` replaces each item with the result of the function.

```fresh
ls | map(f => f.name)
```

### sort

`sort` sorts a list.

```fresh
ls | map(f => f.name) | sort
```

### sort-by

`sort-by(field)` sorts a table by one of its fields.

```fresh
ls | sort-by(size)
```

### first and last

`first(n)` keeps the first `n` items of a list. `last(n)` keeps the last `n`.

```fresh
ls | sort-by(name) | first(10)
ls | sort-by(name) | last(10)
```

## Phase 3: planned

!!! planned "Planned for phase 3"

    These commands are not available yet.

### parallel

`parallel(fn)` runs a function on every item of a list, several at a time. See
[Background and parallel work](../guide/background-and-parallel.md).

```fresh
ls *.png | parallel(img => $(convert $img.path "${img.name}.webp"))
```

### from

`from <format>` turns text into a value. The formats are `json`, `csv`, `yaml`, `toml` and `lines`.
`from lines` returns a list with one string per line.

```fresh
curl https://api.example.com/users | from json
```

### to

`to <format>` turns a value into text. The formats are `json`, `csv` and `yaml`.

```fresh
ls | to csv
```

### detect columns

`detect columns` turns text in aligned columns into a table. The header row gives the field names.

```fresh
ps | detect columns
```

### parse

`parse "<template>"` extracts named fields from each line. `{name}` marks a field, and the rest of the
template must match as written.

```fresh
git log "--format=%h: %an" | parse "{hash}: {author}"
```

## See also

- [Structured data](../guide/structured-data.md) shows how these commands work together.
- [Converting text to data](../guide/converting-text-to-data.md) helps you choose a converter.
- `spawn` and `with` are part of the language, not commands. See
  [Background and parallel work](../guide/background-and-parallel.md) and
  [Environment variables](../guide/environment-variables.md).
