---
status: planned
description: Define functions in fresh with fn, default parameters and return, and write short arrow functions.
---

# Functions

!!! planned "Planned for phase 3"

    This page describes the design. The feature is not available yet. Arrow functions come earlier, in phase 2.

```fresh
fn greet(name, greeting = "Hello") {
    echo "${greeting}, ${name}"
}

greet("Ana")
greet("Ana", "Welcome")
```

`fn` gives a name to a block of code. You list the parameters by name, so there is no `$1` or `$2` to decode.
This would print:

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

## Default parameters

Give a parameter a value with `=`, and the caller can leave it out. Put these parameters last:

```fresh
fn deploy(target, branch = "main") {
    git checkout $branch
    git pull
    npm run deploy $target
}

deploy("staging")
deploy("staging", "new-login")
```

The first call uses the branch `main`.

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

## Arrow functions

An arrow function is a small function without a name: the parameter, `=>`, and one expression. The result of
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

!!! note "Braces mean an object"

    The body is an expression, not a block. In `f => { name: f.name }`, the braces create an object with one
    field. You do not write `return`.

## Which one to use

| | `fn` | Arrow function |
| --- | --- | --- |
| Name | Always has one | Only if you assign it to a variable |
| Body | A block with any number of statements | One expression |
| Result | What you `return` | The value of the expression |
| Default parameters | Yes | No |
| Good for | Steps you run in several places | A short rule for `filter` or `map` |

When a rule gets too long to read in one line, move it to a `fn` and call that from the arrow function:

```fresh
fn is_large_log(file) {
    if file.type != "file" {
        return false
    }
    return file.size > 10mb
}

ls logs | filter(f => is_large_log(f))
```

## Related pages

- [Structured data](structured-data.md), for `filter`, `map` and `ls`
- [Error handling](error-handling.md)
