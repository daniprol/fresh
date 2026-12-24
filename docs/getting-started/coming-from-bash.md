---
status: planned
description: A cheat sheet that puts Bash and fresh syntax side by side, grouped by task.
---

# Coming from Bash

!!! planned "Planned for phases 2 and 3"

    Each section names its phase, and the fresh syntax in sections marked phase 2 or 3 is not available
    yet. What works today is in [Commands and pipes](../guide/commands-and-pipes.md).

Running commands feels the same as in Bash. Writing scripts feels closer to Python or JavaScript.

## What stays the same

- Commands and arguments: `git status`, `ls -la`.
- Pipes between programs: `ls -la | grep Cargo`.
- `cd`, `cd -`, `echo`, `exit` and ++ctrl+c++.
- Wildcards such as `*.log`, and `~` for your home folder.
- Comments that start with `#`. `//` works too.
- Single quotes, as in `'costs $5'`, for text that is taken literally.

## What is different

- **A failing command stops the rest**, as if Bash had `set -e` and `pipefail` on. `cd build; rm -r *` deletes
  nothing when there is no `build` folder. There is no `&&` or `||`.

These arrive in phase 2:

- **Values are not split on spaces.** A file name with spaces stays one argument, without quotes
  around the variable.
- **`$` is for command arguments.** Write `echo $count` in a command, but `count > 10` in a condition
  and `count + 1` in a calculation.
- **Text needs quotes outside commands.** Write `name = "api"`, because a bare `api` is a variable name
  there.
- **Built-in commands return data.** `ls` gives you a table with typed columns, not lines of text.

## Variables

*Phase 2.* Put spaces around `=`.

| Task | Bash | fresh |
| --- | --- | --- |
| Store text | `name="report 2026.pdf"` | `name = "report 2026.pdf"` |
| Store a number | `count=5` | `count = 5` |
| Pass to a command | `rm "$name"` | `rm $name` |
| Calculate | `total=$((count + 1))` | `total = count + 1` |
| Store a list | `names=(api web)` | `names = ["api", "web"]` |
| Store a size in bytes | `limit=$((50 * 1024 * 1024))` | `limit = 50mb` |

More in [Variables and strings](../guide/variables-and-strings.md).

## Strings

*Phase 2.*

| Task | Bash | fresh |
| --- | --- | --- |
| Insert a variable | `"Hello $name"` or `"Hello ${name}"` | `"Hello ${name}"` |
| Insert a calculation | `"Next: $((count + 1))"` | `"Next: ${count + 1}"` |
| Build a path | `"$folder/app.log"` | `"${folder}/app.log"` |
| Keep text as it is | `'\d+\.\d+'` | `'\d+\.\d+'` or `r"\d+\.\d+"` |

Inside double quotes, the braces are required. What goes between them is a normal fresh expression, so
Bash forms such as `${name:-default}` and `${#name}` do not carry over.

## Environment variables

*Phase 2.* They live under `env`, separate from your own variables, so there is no `export`.

| Task | Bash | fresh |
| --- | --- | --- |
| Read | `echo "$HOME"` | `echo $env.HOME` |
| Set | `export NODE_ENV=production` | `env.NODE_ENV = "production"` |
| Set for one command | `DEBUG=1 npm start` | `with { DEBUG: "1" } { npm start }` |

More in [Environment variables](../guide/environment-variables.md).

## Conditions

*Phase 3.*

=== "fresh"

    ```fresh
    if count > 10 and env.MODE == "prod" {
        echo "Too many files"
    } else {
        echo "OK"
    }
    ```

=== "Bash"

    ```bash
    if [[ $count -gt 10 && $MODE == "prod" ]]; then
        echo "Too many files"
    else
        echo "OK"
    fi
    ```

Numbers use `<`, `<=`, `>` and `>=` instead of `-lt`, `-le`, `-gt` and `-ge`. Inside conditions, `and`,
`or` and `not` replace `&&`, `||` and `!`.

`match` takes the place of `case`:

=== "fresh"

    ```fresh
    match ext {
        "jpg" | "png" => echo "Image",
        "mp4"         => echo "Video",
        _             => echo "Other",
    }
    ```

=== "Bash"

    ```bash
    case "$ext" in
        jpg | png) echo "Image" ;;
        mp4)       echo "Video" ;;
        *)         echo "Other" ;;
    esac
    ```

More in [Control flow](../guide/control-flow.md).

## Loops

*Phase 3.*

=== "fresh"

    ```fresh
    for name in ["api", "web"] {
        npm test --workspace $name
    }
    ```

=== "Bash"

    ```bash
    for name in api web; do
        npm test --workspace "$name"
    done
    ```

## Functions

*Phase 3.* Parameters have names and can have default values.

=== "fresh"

    ```fresh
    fn deploy(target, branch = "main") {
        git checkout $branch
        ./deploy.sh $target
    }

    deploy("staging")
    ```

=== "Bash"

    ```bash
    deploy() {
        local target="$1"
        local branch="${2:-main}"
        git checkout "$branch"
        ./deploy.sh "$target"
    }

    deploy staging
    ```

In Bash, `return` sets an exit status from 0 to 255. In fresh, it returns a value. More in
[Functions](../guide/functions.md).

## Errors

*Phase 3.* A failing command already stops the script. Inside `try`, it moves on to the `catch` block.

=== "fresh"

    ```fresh
    try {
        git pull
    } catch (err) {
        echo "Failed (code ${err.code})"
        exit 1
    }
    ```

=== "Bash"

    ```bash
    git pull || {
        code=$?
        echo "Failed (code $code)"
        exit 1
    }
    ```

More in [Error handling](../guide/error-handling.md).

## Redirections and captured output

*Phase 3.* Names replace the file descriptor numbers.

| Task | Bash | fresh |
| --- | --- | --- |
| Write output to a file | `npm test > out.log` | `npm test > out.log` |
| Append output | `npm test >> out.log` | `npm test >> out.log` |
| Write errors to a file | `npm test 2> errors.log` | `npm test err> errors.log` |
| Write both to a file | `npm test > all.log 2>&1` | `npm test all> all.log` |
| Read input from a file | `sort < names.txt` | `sort < names.txt` |
| Capture output | `branch=$(git branch --show-current)` | `branch = $(git branch --show-current)` |

A captured result also has `.stdout`, `.stderr` and `.code`. More in
[Redirections and capture](../guide/redirections-and-capture.md).

## Background work

*Phase 3.*

| Task | Bash | fresh |
| --- | --- | --- |
| Start in the background | `npm run dev &` | `server = spawn { npm run dev }` |
| Wait two seconds | `sleep 2` | `sleep 2s` |
| Stop it | `kill $!` | `server.kill()` |

In Bash, `$!` is the most recent background process. In fresh, you name the process when you start it.
More in [Background and parallel work](../guide/background-and-parallel.md).

## Parsing output

*Phase 3, except the first row, which is phase 2.* In Bash you cut text into pieces. In fresh you turn
it into data once, then use field names.

| Task | Bash | fresh |
| --- | --- | --- |
| Names of files over 1 MB | `find . -maxdepth 1 -type f -size +1M` | `ls | filter(f => f.type == "file" and f.size > 1mb) | map(f => f.name)` |
| One column of a table | `ps | awk 'NR > 1 { print $1 }'` | `ps | detect columns | map(p => p.PID)` |
| One field from JSON | `cat users.json | jq -r '.[].name'` | `cat users.json | from json | map(u => u.name)` |

More in [Converting text to data](../guide/converting-text-to-data.md).

## Your existing Bash scripts

Keep them. fresh does not read Bash syntax and does not try to. A script that starts with a shebang runs
with the shell named on that line:

```bash
#!/bin/bash
echo "Still running in Bash"
```

Make the file executable once, then run it like any other program:

```console
$ chmod +x backup.sh
$ ./backup.sh
```

If a script has no shebang, name the shell yourself: `bash backup.sh`.

The script runs as a separate process, so variables it sets and folders it changes to do not affect your
fresh session. Bash works the same way unless you load a script with `source`.
