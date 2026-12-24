---
description: Every command built into fresh, with its signature, an example and the phase it arrives in.
---

# Built-in commands

These commands are part of fresh itself. Anything else you type runs as an external program.

fresh is built in [four phases](../roadmap.md). The commands that take a function,
`filter`, `map`, `sort-by` and `parallel`, are planned. All the others work today.

| Command | What it does | Phase |
| --- | --- | --- |
| [`cd`](#cd) | Change the current folder | 1, available |
| [`echo`](#echo) | Print text | 1, available |
| [`exit`](#exit) | Leave the shell | 1, available |
| [`sleep`](#sleep) | Wait | 2, available |
| [`ls`](#ls) | List files as a table | 2, available |
| [`open`](#open) | Read a file | 2, available |
| [`filter`](#filter) | Keep matching items | 2, planned |
| [`map`](#map) | Transform each item | 2, planned |
| [`sort`](#sort) | Sort a list | 2, available |
| [`reverse`](#reverse) | Turn a list around | 2, available |
| [`sort-by`](#sort-by) | Sort a table by a field | 2, planned |
| [`first`, `last`](#first-and-last) | Keep the first or last items | 2, available |
| [`parallel`](#parallel) | Run a function on many items at once | 3, planned |
| [`from`](#from) | Turn text into data | 3, available |
| [`to`](#to) | Turn data into text | 3, available |
| [`detect columns`](#detect-columns) | Turn aligned columns into a table | 3, available |
| [`parse`](#parse) | Extract fields from each line | 3, available |

**How to read the signatures.** `[dir]` is optional, `<path>` is required, and `...` means any
number can follow. Commands with parentheses take them directly after the name, without a space: `map(f => f.name)`.
`fn` stands for a function, usually an arrow function such as `f => f.name`.

## Names shared with Unix programs

`echo` is also a program on your system, and so are `ls` and `sort`. The built-in wins, **except when the first
argument is a flag**. `ls src` is the built-in, and `ls -la src` runs the Unix program. In the same way, `sort -n`,
`echo -n hello` and `open -a Safari` (on macOS) run the programs you know.

## Available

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

### sleep

`sleep <duration>` waits for the given [duration](types-and-units.md). A number without a unit is in seconds.

```fresh
sleep 500ms
```

### ls

`ls [path...]` returns a table of files with the fields `name`, `path`, `type` (`"file"`, `"dir"` or
`"broken link"`), `size` and `modified`.

For a single folder, it lists what is inside, without the hidden files. With several paths, each one is a row.

```fresh
ls src
ls *.md
```

### open

`open <path>` reads a file. `.json`, `.csv`, `.yaml`, `.yml` and `.toml` files become structured values. Any other
file becomes a string.

```fresh
open orders.json
```

### sort

`sort` sorts a list, from small to large or from A to Z. `null` goes last. Values of different kinds, such as a
number and a string, can't be sorted together.

```fresh
git branch | sort
```

### reverse

`reverse` turns a list around. After `sort`, that means from large to small.

```fresh
git branch | sort | reverse
```

### first and last

`first [n]` keeps the first `n` items of a list, and `last [n]` keeps the last `n`. Without a number, they keep one.

```fresh
ls | first 10
ls | last 10
```

`first` stops reading as soon as it has enough, so `yes | first 3` ends.

### from

`from <format>` turns text into a value. The formats are `json`, `csv`, `yaml`, `toml` and `lines`.
`from lines` returns a list with one string per line. `from json` also reads text with one JSON value per line, and
returns a list.

```fresh
curl -s https://api.github.com/repos/rust-lang/rust | from json
```

### to

`to <format>` turns a value into text. The formats are `json`, `csv` and `yaml`. Sizes become bytes, and durations
become milliseconds.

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
template must match as written. Lines that don't match are left out.

```fresh
git log "--format=%h: %an" | parse "{hash}: {author}"
```

## Planned

!!! planned "Planned for phases 2 and 3"

    These commands are not available yet.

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

### sort-by

`sort-by(field)` sorts a table by one of its fields.

```fresh
ls | sort-by(size)
```

### parallel

`parallel(fn)` runs a function on every item of a list, several at a time. See
[Background and parallel work](../guide/background-and-parallel.md).

```fresh
ls *.png | parallel(img => $(convert $img.path "${img.name}.webp"))
```

## See also

- [Structured data](../guide/structured-data.md) shows how these commands work together.
- [Converting text to data](../guide/converting-text-to-data.md) helps you choose a converter.
- `spawn` and `with` are part of the language, not commands. See
  [Background and parallel work](../guide/background-and-parallel.md) and
  [Environment variables](../guide/environment-variables.md).
