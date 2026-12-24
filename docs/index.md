---
title: fresh, a friendlier shell
description: An ergonomic, user-friendly shell written in Rust. Commands work as you know them, and data keeps its shape.
hide:
  - navigation
  - toc
  - path
---

<div class="hero" markdown>

# A friendlier shell, without the traps

fresh keeps the short commands and pipes you know from Bash and leaves out the surprises.
It is written in Rust, in code you can read even if you have never used Rust.
{ .hero-text }

[Get started](getting-started/install.md){ .md-button .md-button--primary }
[See the design](internals/design-decisions.md){ .md-button }

</div>

## Works today

The core shell runs your programs, connects them with pipes, and stops when something goes wrong.

```fresh
cd build; rm -r *
```

What if there is no `build` folder? Bash carries on and deletes the files in the folder you are in.
In fresh, nothing is deleted.

<div class="grid cards" markdown>

-   :lucide-shield-check: **Safe by default**

    ---

    A failing command stops the script, anywhere in a pipeline. No `set -e` to remember.

-   :lucide-workflow: **Large data, little memory**

    ---

    The operating system connects your programs directly, so a 10 GB log never fills the shell's memory.

-   :lucide-message-circle-warning: **Errors that help**

    ---

    `deploy.fresh:3:1: command not found: gti` tells you what went wrong, and where.

-   :lucide-file-check: **Your scripts still run**

    ---

    Scripts that start with `#!/bin/bash` run in Bash, as before. You don't have to rewrite anything.

</div>

[Take the five-minute tour](getting-started/first-steps.md)

Data keeps its shape, too. `ls` and `open` give you a table, and so does the output of any program once you
[convert it](guide/converting-text-to-data.md):

```fresh
docker ps | detect columns | first 5
```

## Where it is going

!!! planned "Planned for phase 2"

    This is the design, and it does not run yet. The [roadmap](roadmap.md) shows what comes when.

Most shells pass text from one command to the next, and you cut it back into pieces. In the table that `ls` gives
you, a size is a size, so you can ask for it by name:

```fresh
ls | filter(f => f.size > 1mb) | map(f => f.name) | sort
```

The same question in Bash:

```bash
find . -maxdepth 1 -type f -size +1M -printf '%f\n' | sort
```

[Read about structured data](guide/structured-data.md)

## Find your way

<div class="grid cards" markdown>

-   :lucide-terminal: **[Coming from Bash](getting-started/coming-from-bash.md)**

    ---

    A cheat sheet with both languages side by side.

-   :lucide-book-open: **[Guide](guide/commands-and-pipes.md)**

    ---

    Learn fresh one topic at a time.

-   :lucide-list: **[Reference](reference/built-in-commands.md)**

    ---

    Every command, type, operator and grammar rule.

-   :lucide-cog: **[Internals](internals/architecture.md)**

    ---

    How a line of text becomes running programs, and why fresh works this way.

</div>
