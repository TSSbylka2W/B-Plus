# Comments

## 1. Lexical rule

A comment starts with `//` or `--` and runs to the end of the line:

```text
comment ::= ("//" | "--") char* EOL
```

```bplus
// comment to end of line
-- also a comment to end of line
```

Comments are allowed on any line, including trailing after statements. The
lexer discards them: they do not affect syntax, types, code generation or the
binary.

## 2. Example

```bplus
-- PLAN example
state Idle {
    on start -> Running
    entry { print("idle\n") }
}

state Running {
    entry { print("running\n") }
}

fire start
```

## 3. Limitations

| Form | Status |
|------|--------|
| `// ...` | ✅ |
| `-- ...` | ✅ |
| block `/* ... */` | ⛔ (not supported) |

Comments are forbidden in the compiler sources (`crates/`) by `CODE_RULES.md`;
that rule does not apply to user `.bplus` programs.

## 4. See also

- [PLAN](plan.md)
- [Functions](functions.md)
- [Lexer in FORMAL.md](../../FORMAL.md)
