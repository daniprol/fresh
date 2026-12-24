---
description: Read, set and scope environment variables in fresh with the env namespace and with blocks.
---

# Environment variables

```fresh
env.NODE_ENV = "production"
npm run build
```

Environment variables are settings that a program receives when it starts. In fresh they all live under one
name, `env`. Set a field of `env`, and the programs you start afterwards can read it.

## Read a variable

`env` follows the same rules as any other variable. Use a `$` in a command, `${ }` in a string, and the bare
name in an expression:

```fresh
ls $env.HOME
echo "Your home folder is ${env.HOME}"
is_production = env.NODE_ENV == "production"
```

A variable that isn't set is `null`, so you can check it with `env.EDITOR == null`.

If you are not sure which form to use, see
[command mode and expression mode](variables-and-strings.md#command-mode-and-expression-mode).

## Set a variable

Assign to it. There is no `export`:

=== "fresh"

    ```fresh
    env.EDITOR = "vim"
    ```

=== "Bash"

    ```bash
    export EDITOR="vim"
    ```

In Bash, `EDITOR="vim"` and `export EDITOR="vim"` look almost the same, but only the second is sure to reach
the programs you start. In fresh, the name shows the difference:

| You write | Who can read it |
| --- | --- |
| `port = "3000"` | Your fresh code |
| `env.PORT = "3000"` | Your fresh code and the programs you start |

The value can be any expression. Environment variables are always text, so `env.PORT = 3000` stores `"3000"`. You
can build on the current value. On Linux and macOS, this adds a folder to the front of `PATH`:

```fresh
env.PATH = "${env.HOME}/bin:${env.PATH}"
```

## Set variables for one block

!!! planned "Planned for phase 3"

    `with` is not available yet. The rest of this page works today.

Use `with` when only a few commands need a setting:

```fresh
with { DEBUG: "1", PORT: "3000" } {
    npm start
}
```

The first pair of braces is an object with the variables. The second is the code that sees them. After the
block, `DEBUG` and `PORT` are back to what they were.

This replaces the Bash form that puts variables in front of a command:

=== "fresh"

    ```fresh
    with { NODE_ENV: "test" } {
        npm run lint
        npm test
    }
    ```

=== "Bash"

    ```bash
    NODE_ENV=test npm run lint
    NODE_ENV=test npm test
    ```

The Bash form is shorter for one command. `with` lets several commands share the same settings.

The values in the object are expressions, so a bare name is a variable:

```fresh
port = "8080"

with { PORT: port } {
    npm start
}
```

!!! note

    `with` needs the object written in place. You cannot pass it a variable that holds an object.

## Related pages

- [Variables and strings](variables-and-strings.md)
- [Control flow](control-flow.md), to make decisions based on a variable
