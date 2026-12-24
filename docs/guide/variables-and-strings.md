---
description: Variables, string interpolation and raw strings in fresh, and the difference between command mode and expression mode.
---

# Variables and strings

```fresh
branch = "main"
git checkout $branch
echo "Now on ${branch}"
```

Write a name, `=` and a value. There is no `let`, `const` or `export`. The same form changes a variable
that already exists:

```fresh
count = 5
count = count + 1
```

Names use letters, digits and underscores, and cannot start with a digit. You can also assign to a field of
an object:

```fresh
server = { host: "localhost", port: 3000 }
server.port = 8080
```

Inside a function, assigning to a name creates a variable that ends with the function, as in Python. The blocks of
`if` and `for` have no variables of their own.

## Command mode and expression mode

Why is it `$branch` in one place and `branch` in another? Because a shell has two jobs. It runs commands,
where most words are plain text, and it computes values, where most words are names. fresh has a mode for each:

- In **command mode**, words are text. A `$` marks the ones that are variables.
- In **expression mode**, words are variables. Quotes mark the ones that are text.

```fresh
// Expression mode, after the "=". The quotes make this text.
branch = "main"

// Command mode. The "$" makes this a variable.
git checkout $branch

// Command mode again. This looks for a branch that is called "branch".
git checkout branch
```

You never switch modes by hand. The position in the code decides:

| Position | Mode |
| --- | --- |
| Start of a statement, and after each `|` in a pipeline | Command |
| Inside `$( )`, which captures a command's output | Command |
| Right of `=` | Expression |
| After `if`, `for ... in`, `match`, `return` and `with` | Expression |
| Inside the `( )` of a call, such as `filter(...)` | Expression |
| Inside `${ }` | Expression |

Inside the `{ }` block of an `if`, a loop or a function, each line is a new statement, so you are back in
command mode.

`if`, loops, functions and `$( )` arrive in phase 3.

The mode also decides what a symbol means:

| You write | In command mode | In expression mode |
| --- | --- | --- |
| `main` | The text `main` | The variable `main` |
| `-` | Part of a word, as in `ls -la` | Minus |
| `/` | Part of a path, as in `src/main.rs` | Divide |
| `*` | A file pattern, as in `*.log` | Multiply |
| `>` | Send output to a file | Greater than |

One line can use both modes. Here `ls` is a command, and the code between the parentheses is an expression:

```fresh
limit = 1mb
ls | filter(f => f.size > limit)
```

!!! tip "Two mistakes to look for"

    `branch = main` copies a variable called `main`. For text, write `branch = "main"`.

    `echo count` prints the word `count`. For the value, write `echo $count`.

## Variables stay in one piece

fresh never splits a variable on spaces, so a file name with a space stays one argument:

=== "fresh"

    ```fresh
    report = "report 2026.pdf"
    cp $report backups/
    ```

=== "Bash"

    ```bash
    report="report 2026.pdf"
    cp "$report" backups/
    ```

In Bash, `cp $report backups/` without the quotes would look for two files, `report` and `2026.pdf`.

A list becomes one argument for each of its items, and a file from `ls` becomes its path:

```fresh
changed = ["README.md", "src/main.rs"]
git add $changed
```

## Put values inside strings

Inside double quotes, `${ }` holds any expression:

```fresh
price = 20
echo "Total: ${price * 3}"
```

This would print `Total: 60`. The braces are required: in fresh, `"$price"` is only text.

Use a string when you attach more text to a variable:

```fresh
name = "photo"
cp "${name}.png" "backups/${name}.png"
```

Without the string, `$name.png` means the field `png` of `name`. In a command, braces are enough: `cp ${name}.png backups/`.
Any other text can follow a variable directly, as in `$folder/src`.

`${ }` also works as an argument on its own, as in `echo ${price * 3}`.

## Raw strings

Put `r` before the opening quote to turn off escapes and interpolation. What you type is what you get, which
suits regular expressions and Windows paths. In a command, single quotes do the same, as in Bash:

```fresh
pattern = r"\d+\.\d+"
folder = r"C:\Users\ana"
grep 'costs $5' notes.txt
```

A raw string ends at the next `"`, so it cannot contain one.

## Related pages

- [Environment variables](environment-variables.md), which programs you start can read
- [Redirections and capture](redirections-and-capture.md), to store a command's output in a variable
- [Types and units](../reference/types-and-units.md), for the other kinds of values
