---
status: planned
description: The formal grammar of the fresh shell in EBNF, split into short sections with an example for each.
---

# Grammar

!!! planned "Planned across phases 1 to 3"

    This page describes the design. The part for commands and pipes works today. Assignments, `with` and expressions
    come in phase 2. The other statements, redirections, `$(...)` and `spawn` come in phase 3.

This is the syntax fresh is designed around. To learn the language, start with the [guide](../guide/commands-and-pipes.md)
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

One more rule applies inside a pipeline. A name followed by `(` **with no space** is a function call, and its
arguments are read in expression mode. That is why `>` is a comparison here and not a redirection:

```fresh
ls | filter(f => f.size > 1mb)
```

## Programs and statements

A program is a list of statements, and a block is a list of statements in braces.

```ebnf
program     ::= stmt* EOF

stmt        ::= assign_stmt
              | if_stmt
              | for_stmt
              | fn_decl
              | match_stmt
              | try_stmt
              | with_stmt
              | return_stmt
              | pipeline

block       ::= '{' stmt* '}'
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

Conditions need no parentheses, and braces are always required. Parameters can have default values.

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

Each arm has one or more patterns separated by `|`, then `=>`, then a statement or a block. `_` matches anything.

```ebnf
match_stmt  ::= 'match' expr '{' match_arm* '}'
match_arm   ::= pattern ('|' pattern)* '=>' (stmt | block) ','?
pattern     ::= '_' | literal | IDENT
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
a command, and a command is a word followed by its arguments.

```ebnf
pipeline    ::= stage ('|' stage)* redirect*
stage       ::= call_expr | command
command     ::= cmd_word arg*

arg         ::= '$' lvalue
              | '${' expr '}'
              | STRING
              | RAW_STRING
              | cmd_subst
              | BARE_WORD

redirect    ::= ('>' | '>>' | 'err>' | 'all>' | '<') arg
```

```fresh
git log | grep fix > fixes.txt
```

## Expressions

Each rule is built from the one below it, so operators lower in the list bind more tightly. `*` comes after `+`,
so `1 + 2 * 3` is `1 + (2 * 3)`.

```ebnf
expr        ::= lambda | logic_or
lambda      ::= IDENT '=>' expr
              | '(' ident_list? ')' '=>' expr

logic_or    ::= logic_and ('or' logic_and)*
logic_and   ::= equality ('and' equality)*
equality    ::= comparison (('==' | '!=') comparison)*
comparison  ::= range (('<' | '<=' | '>' | '>=') range)*
range       ::= term ('..' term)?
term        ::= factor (('+' | '-') factor)*
factor      ::= unary (('*' | '/' | '%') unary)*
unary       ::= ('not' | '-') unary | postfix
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

Today's lexer accepts more than this list. A word can hold any character except spaces and
`| ; " ' $ ( ) { } < >`, single quotes work too, and a newline or `;` ends a statement.

```ebnf
IDENT       ::= [a-zA-Z_][a-zA-Z0-9_]*
NUMBER      ::= [0-9]+ ('.' [0-9]+)?
UNIT        ::= 'b' | 'kb' | 'mb' | 'gb' | 'ms' | 's' | 'm' | 'h'
STRING      ::= '"' (char | '${' expr '}')* '"'
RAW_STRING  ::= 'r"' [^"]* '"'
BARE_WORD   ::= [a-zA-Z0-9_./\-*?:@+=]+
```

```fresh
pattern = r"\d+\.\d+"
```

Four names have no rule of their own yet: `call_expr` (a function call used as a pipeline stage), `cmd_word` (the name
of the command to run), `ident_list` (the parameters of a lambda) and `char` (one character of a string).
