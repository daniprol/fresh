---
description: Run a process in the background with spawn, wait with sleep, and use every core with parallel.
---

# Background and parallel work

There are two reasons to run things at the same time. You need a process to keep running while you do
something else, or you have many items and want them done sooner. fresh has one tool for each: `spawn`
and `parallel`.

## Run a process in the background

This starts a development server, waits for it, sends a request and stops it again:

```fresh
server = spawn { npm run dev }
sleep 2s
curl http://localhost:3000
server.kill()
```

`spawn` runs the block in the background and returns immediately. What you get back is a process handle, a
value that stands for the running process. Keep it in a variable, and call `kill()` on it when
you are done.

`kill()` also ends the programs that your program has started, which matters for `npm run`. It asks them to end, and
forces the ones that are still there after two seconds.

!!! note "Nothing is left behind"

    When the shell or the script ends, everything it started in the background ends too, also after an error.

Bash does the same with `&` and `$!`:

=== "fresh"

    ```fresh
    server = spawn { npm run dev }
    server.kill()
    ```

=== "Bash"

    ```bash
    npm run dev &
    server=$!
    kill "$server"
    ```

`$!` holds the ID of the most recent background process, so in Bash you have to save it before you start
another one. In fresh, each `spawn` returns its own handle:

```fresh
api = spawn { npm run api }
web = spawn { npm run web }

curl http://localhost:3000

web.kill()
api.kill()
```

The block can hold several commands, which run one after the other. It has its own variables and its own current folder,
so a `cd` inside it doesn't move your shell:

```fresh
api = spawn { cd api; npm start }
```

### Wait for the end

`wait()` pauses until the block has finished. If something failed in there, or it ended with a code other than 0, as in
`exit 1`, `wait()` fails too:

```fresh
tests = spawn { npm test }
npm run lint
tests.wait()
echo "Tests and lint passed"
```

If a background block fails and nobody waits for it, fresh prints the error and your script continues.

## Pause with `sleep`

`sleep` pauses for a duration. Write the number and the unit together:

```fresh
sleep 500ms
sleep 2s
sleep 5m
```

The units are `ms`, `s`, `m` (minutes) and `h`. A duration is an ordinary value, so you can
give it a name:

```fresh
startup_time = 2s
sleep $startup_time
```

## Work through a list in parallel

`parallel` runs a function on every item of a list, using several processor cores. This converts all PNG
images in the current folder:

```fresh
ls *.png | parallel(img => convert $img "${img.stem}.webp")
```

Step by step:

1. `ls *.png` returns a [table](structured-data.md) with one row per image.
2. `parallel` calls the arrow function once per row, with several calls running at the same time.
3. `convert`, the ImageMagick command, runs for that image. `cat.png` becomes `cat.webp`.

In Bash, `xargs` can do this:

```bash
find . -maxdepth 1 -name "*.png" -print0 | xargs -0 -P 4 -I{} convert {} {}.webp
```

Here `-P 4` sets the number of processes by hand, and `-print0` with `-0` is needed to keep names with
special characters intact.

### When to use it

`parallel` helps when each item takes real work, such as converting an image or compressing a file, and when
the items don't depend on each other.

The results come back in the order of the list, but the work doesn't happen in that order: the second item may finish
before the first. If one step needs the result of another, use a [`for` loop](control-flow.md).

## Next steps

- [Types and units](../reference/types-and-units.md) lists all duration units.
- [Redirections and capture](redirections-and-capture.md) explains `$(...)`.
- [Functions](functions.md) covers arrow functions.
