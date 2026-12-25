---
description: The formal grammar of the fresh shell in EBNF, split into short sections with an example for each.
---

# Grammar

This page describes the syntax of fresh. To learn the language, start with the [guide](../guide/commands-and-pipes.md)
and come back when you need a precise answer.

## How to read EBNF

EBNF is a notation for describing syntax. Each rule gives a name to a piece of the language:

```ebnf
for_stmt    ::= 'for' IDENT 'in' expr block
```

Read it as: "a `for_stmt` is the word `for`, then a name, then the word `in`, then an expression, then a block."

| Notation | Meaning |
| --- | --- |
| `::=` | "is defined as" |
| `'for'` | This exact text |
| `expr` | Another rule, defined elsewhere on this page |
| `IDENT` | A token, defined under [Tokens](#tokens) |
| `a | b` | Either `a` or `b` |
| `a?` | Optional |
| `a*` | Zero or more times |
| `a+` | One or more times |
| `( ... )` | Grouping |
| `[a-z]` | One character from this set |
| `[^"]` | One character that is not in this set |

## How fresh chooses a mode

The rules alone do not say whether `-` is a minus sign or part of a word like `-la`. That depends on the mode:

- In **command mode**, spaces separate arguments. `-la`, `./logs/app.log` and `*.png` are single words.
- In **expression mode**, `-` is subtraction, `/` is division, and names follow the usual programming rules.
  It is used inside `if`, after `=`, inside the parentheses of a call, and inside `${...}`.

The start of each statement decides how it is read. The first match wins:

1. It starts with `if`, `for`, `fn`, `match`, `try`, `with` or `return`: it is code.
2. It starts with a name, and after any `.name` or `[...]` parts the next token is `=`: it is an assignment.
   The right-hand side is read in expression mode.
3. Anything else is a pipeline, read in command mode.

```fresh
if count > 10 { echo "many" }   // 1: starts with a keyword
env.NODE_ENV = "production"     // 2: a name, then =
ls -la                          // 3: a command
```

Two more rules apply inside a pipeline. A name followed by `(` **with no space** is a function call, and its
arguments are read in expression mode. That is why `>` is a comparison here and not a redirection:

```fresh
ls | filter(f => f.size > 1mb)
```

And a stage that can't be the name of a program is a value: `$files | sort`, `[3, 1, 2] | sort`, `1..10 | map(...)` or
`(a + b)`.

## Programs and statements

A program is a list of statements, and a block is a list of statements in braces. Each statement ends at the end of the
line or at a `;`. Inside brackets, and after a `|` or an operator, it goes on in the next line.

```ebnf
program     ::= (stmt end)* EOF

stmt        ::= assign_stmt
              | if_stmt
              | for_stmt
              | fn_decl
              | match_stmt
              | try_stmt
              | with_stmt
              | return_stmt
              | pipeline

block       ::= '{' (stmt end)* '}'
end         ::= NEWLINE | ';'
```

## Assignments

The left side is a name, optionally followed by fields or indexes. The right side is an expression.

```ebnf
assign_stmt ::= lvalue '=' expr
lvalue      ::= IDENT ('.' IDENT | '[' expr ']')*
```

```fresh
name = "report 2026.pdf"
```

## Conditions, loops and functions

Conditions need no parentheses, and braces are always required. Parameters can have default values, and those go last.

```ebnf
if_stmt     ::= 'if' expr block ('else' (if_stmt | block))?
for_stmt    ::= 'for' IDENT 'in' expr block
fn_decl     ::= 'fn' IDENT '(' param_list? ')' block
param_list  ::= param (',' param)*
param       ::= IDENT ('=' expr)?
```

```fresh
fn deploy(target, branch = "main") {
    git checkout $branch
}
```

## Match

Each arm has one or more patterns separated by `|`, then `=>`, then a statement or a block. `_` matches anything, and
so does a name, which keeps the value. An arm after one of those is an error, because it could never run.

```ebnf
match_stmt  ::= 'match' expr '{' match_arm* '}'
match_arm   ::= pattern ('|' pattern)* '=>' (stmt | block) (',' | NEWLINE)?
pattern     ::= '_' | IDENT | unary
```

```fresh
match ext {
    "jpg" | "png" => echo "Image",
    _             => echo "Other",
}
```

## Try, with and return

`try` always has a `catch`, but naming the error is optional. `with` takes an object, then the block it applies to.

```ebnf
try_stmt    ::= 'try' block 'catch' ('(' IDENT ')')? block
with_stmt   ::= 'with' object block
return_stmt ::= 'return' expr?
```

```fresh
with { PORT: "3000" } {
    npm start
}
```

## Pipelines and commands

A pipeline is one or more stages joined by `|`, with any redirections at the very end. A stage is a function call or
a value or a command, and a command is a word followed by its arguments. Arguments written together, without a space, are
one word: `--name="my file".txt`.

```ebnf
pipeline    ::= stage ('|' stage)* redirect*
stage       ::= expr | command
command     ::= word word*

word        ::= word_part+
word_part   ::= '$' lvalue
              | '${' expr '}'
              | STRING
              | RAW_STRING
              | cmd_subst
              | BARE_WORD

redirect    ::= ('>' | '>>' | 'err>' | 'all>' | '<') word
```

```fresh
git log | grep fix > fixes.txt
```

## Expressions

Each rule is built from the one below it, so operators lower in the list bind more tightly. `*` comes after `+`,
so `1 + 2 * 3` is `1 + (2 * 3)`.

The body of an arrow function can also be a pipeline or a block. It is a pipeline if it starts like a command, with a
name and an argument (`f => rm $f`), and an object if its braces start like one (`{}` or `{ name: ...`).

```ebnf
expr        ::= lambda | logic_or
lambda      ::= (IDENT | '(' param_list? ')') '=>' (expr | pipeline | block)

logic_or    ::= logic_and ('or' logic_and)*
logic_and   ::= logic_not ('and' logic_not)*
logic_not   ::= 'not' logic_not | equality
equality    ::= comparison (('==' | '!=') comparison)*
comparison  ::= range (('<' | '<=' | '>' | '>=') range)?
range       ::= term ('..' term)?
term        ::= factor (('+' | '-') factor)*
factor      ::= unary (('*' | '/' | '%') unary)*
unary       ::= '-' unary | postfix
```

```fresh
too_big = f => f.size > 1mb + 512kb
```

[Operators](operators.md) lists what each one does.

## Values and calls

After a value you can read a field, call it, or index it, as many times as you like.

```ebnf
postfix     ::= primary ('.' IDENT | '(' arg_list? ')' | '[' expr ']')*
arg_list    ::= expr (',' expr)*

primary     ::= literal | IDENT | list | object | cmd_subst | spawn_expr | '(' expr ')'
list        ::= '[' (expr (',' expr)* ','?)? ']'
object      ::= '{' (obj_entry (',' obj_entry)* ','?)? '}'
obj_entry   ::= (IDENT | STRING) ':' expr

cmd_subst   ::= '$(' pipeline ')'
spawn_expr  ::= 'spawn' block

literal     ::= NUMBER UNIT? | STRING | RAW_STRING | 'true' | 'false' | 'null'
```

```fresh
servers = [{ name: "web", port: 3000 }, { name: "db", port: 5432 }]
first_port = servers[0].port
status_code = $(git status).code
```

## Tokens

Tokens are the smallest pieces, produced by the lexer. `BARE_WORD` exists only in command mode.

Comments start with `#` or `//` at the start of a word, and go on until the end of the line.

```ebnf
IDENT       ::= [a-zA-Z_][a-zA-Z0-9_]*
NUMBER      ::= [0-9]+ ('.' [0-9]+)?
UNIT        ::= 'b' | 'kb' | 'mb' | 'gb' | 'ms' | 's' | 'm' | 'h'
STRING      ::= '"' ([^"\] | '\' ESCAPE | '${' expr '}')* '"'
ESCAPE      ::= 'n' | 't' | 'r' | '\' | '"' | '$'
RAW_STRING  ::= 'r"' [^"]* '"' | "'" [^']* "'"
BARE_WORD   ::= ([^ | ; " ' $ ( ) { } < > \] | '\' any_character)+
```

```fresh
pattern = r"\d+\.\d+"
```
