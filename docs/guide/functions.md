---
description: Define functions in fresh with fn, default parameters and return, and write short arrow functions.
---

# Functions

```fresh
fn greet(name, greeting = "Hello") {
    echo "${greeting}, ${name}"
}

greet("Ana")
greet("Ana", "Welcome")
```

`fn` gives a name to a block of code. You list the parameters by name, so there is no `$1` or `$2` to decode.
This prints:

```text
Hello, Ana
Welcome, Ana
```

## Call a function

Write the parentheses directly after the name, without a space. The arguments are expressions, so text needs
quotes and variables do not need a `$`:

```fresh
user = "Ana"
greet(user)
```

This is the same rule as on the right of an `=`. See
[command mode and expression mode](variables-and-strings.md#command-mode-and-expression-mode).

Arguments are matched by position. There are no named arguments.

You can also call a function like any other command. Then the arguments are read as in a command, so text needs no quotes
and variables do:

```fresh
greet Ana
greet $user "Good morning"
```

## Default parameters

Give a parameter a value with `=`, and the caller can leave it out. These parameters go last:

```fresh
fn deploy(target, branch = "main") {
    git checkout $branch
    git pull
    npm run deploy $target
}

deploy("staging")
deploy("staging", "new-login")
```

The first call uses the branch `main`. A default can also use the parameters before it, as in
`fn backup(file, copy = "${file}.bak")`.

## Return a value

`return` ends the function and hands a value back:

```fresh
fn area(width, height) {
    return width * height
}

total = area(3, 4) + area(2, 5)
```

`total` is now 22. In Bash, `return` only sets an exit code from 0 to 255. To give back anything else, a Bash
function has to print it. In fresh, a function can return any value, such as a list or an object.

`return` without a value leaves the function early:

```fresh
fn publish(branch) {
    if branch != "main" {
        echo "Not on main, nothing to publish"
        return
    }
    git push origin $branch
}
```

## Variables inside a function

The rules are the ones of Python. A function can read the variables outside of it. What it assigns stays inside:

```fresh
count = 1

fn change() {
    count = 2
}

change()
echo $count   # still 1
```

To give something back, use `return`.

## Functions in a pipeline

What comes from a `|` is the first argument. What `return` gives goes to the next command:

```fresh
fn largest(files, count = 3) {
    return $($files | sort-by(size) | last $count)
}

ls | largest(5) | map(f => f.name)
```

If the function returns nothing, the next command reads what it printed. So `report() | grep error` works as well. If it does
both, the next command gets the value, and the printed text appears on the screen.

## Arrow functions

An arrow function is a small function without a name: the parameter, `=>`, and what to do with it. The result of
the expression is the return value.

```fresh
ls | filter(f => f.size > 1mb) | map(f => f.name)
```

Read `f => f.size > 1mb` as "take `f`, answer whether its size is above 1 MB". The syntax is the same as in
JavaScript, and it does the job of `lambda` in Python.

Use parentheses for any other number of parameters:

```fresh
add = (a, b) => a + b
sum = add(2, 3)
```

As the example shows, you can store an arrow function in a variable and call it by that name.

After the `=>` there can also be a command. Its output is the result:

```fresh
ls *.png | map(f => convert $f "${f.stem}.webp")
```

Or a block with several statements, which needs `return` to give a value:

```fresh
ls | map(f => {
    kind = $(file --brief $f)
    return { name: f.name, kind: kind }
})
```

!!! note "Braces can also mean an object"

    `f => { name: f.name }` gives an object with one field, because the braces start with a name and a `:`.

## Which one to use

| | `fn` | Arrow function |
| --- | --- | --- |
| Name | Always has one | Only if you assign it to a variable |
| Body | A block | An expression, a command or a block |
| Result | What you `return` | The value, or the output of the command |
| Good for | Steps you run in several places | A short rule for `filter` or `map` |

When a rule gets too long to read in one line, move it to a `fn` and pass its name:

```fresh
fn is_large_log(file) {
    if file.type != "file" {
        return false
    }
    return file.size > 10mb
}

ls logs | filter(is_large_log)
```

## Related pages

- [Structured data](structured-data.md), for `filter`, `map` and `ls`
- [Error handling](error-handling.md)
