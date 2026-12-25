---
description: Handle failing commands in fresh with try and catch, read exit codes, and see how this compares with set -e in Bash.
---

# Error handling

```fresh
try {
    git checkout main
    git pull
} catch (err) {
    echo "Failed (code ${err.code}): ${err.stderr}"
    exit 1
}
```

Put the commands that may fail in the `try` block. When one of them fails, fresh skips the rest of the block
and runs the `catch` block. If `git checkout` fails here, `git pull` never runs.

## What counts as a failure

Outside `try`, a failing command stops the script. `try` is how you say what should happen instead.

Every program ends with a number, its exit code. Zero means success. Any other number means that something went
wrong, and the program decides what each number stands for. A non-zero exit code is an error, in every stage
of a pipeline.

The name in parentheses after `catch` holds the details:

| Field | What it contains |
| --- | --- |
| `err.message` | What went wrong, such as `git failed with exit code 1` |
| `err.code` | The exit code |
| `err.stderr` | The error text that the program wrote. For any other error, it is the same as the message |

fresh still shows the errors of a program while it runs. `try` only keeps a copy.

`try` catches every kind of error, not only those of programs: a missing file, a variable that doesn't exist, or a number
divided by zero. The one exception is ++ctrl+c++, which always stops the whole script.

You can choose another name than `err`. If you do not need the details, leave it out:

```fresh
try {
    git fetch
} catch {
    echo "Could not fetch, continuing with the local copy"
}
```

## Continue or stop

After a `catch` block, the script continues with the next statement. That makes it easy to try every item in a
list, even if some fail:

```fresh
for host in ["web-1", "web-2", "web-3"] {
    try {
        ssh $host uptime
    } catch (err) {
        echo "${host} failed with code ${err.code}"
    }
}
```

To stop instead, call `exit`. It takes the exit code that your own script should end with. Pass on the original
code to tell the caller what happened:

```fresh
try {
    npm test
} catch (err) {
    echo "Tests failed"
    exit $err.code
}
```

There is no `finally`. Put cleanup that must happen in both cases after the `catch` block, and do not `exit`
before it.

## Check an exit code yourself

For some commands, a non-zero code is an answer and not a problem. `git diff --quiet` ends with 1 when there
are changes. Capture the command with `$( )` and look at `.code`:

```fresh
result = $(git diff --quiet)

if result.code == 1 {
    echo "You have unstaged changes"
}
```

A command inside `$( )` doesn't stop the script when you keep its result in a variable. The failure isn't lost, though: if
you use the text without having a look at the code, as in `echo $result`, you get the error there.

[Redirections and capture](redirections-and-capture.md) describes the other fields.

## Compared with `set -e`

Many Bash scripts start with `set -e`, which ends the script when a command fails. In fresh that is the
normal behaviour, and `try` lets you react to it:

=== "fresh"

    ```fresh
    try {
        git checkout main
        git pull
    } catch (err) {
        echo "Update failed (code ${err.code})"
        exit 1
    }
    ```

=== "Bash"

    ```bash
    set -e
    trap 'echo "Update failed (code $?)"' ERR

    git checkout main
    git pull
    ```

| | `set -e` | `try` / `catch` |
| --- | --- | --- |
| On failure | The script ends | The `catch` block runs, and you decide |
| Exit code | `$?` in a trap | `err.code` |
| Error text | You have to capture it yourself | `err.stderr` |

`set -e` is short and useful, but it has exceptions that are hard to remember. It ignores a failure in an `if`
condition, on the left of `&&` or `||`, and in a function called from one of those places. In a pipeline it
only looks at the last command, unless you also set `pipefail`. fresh has none of these
exceptions, and `try` shows in the code where failures are handled.

## Related pages

- [Control flow](control-flow.md)
- [Functions](functions.md)
- [Built-in commands](../reference/built-in-commands.md), for `exit`
