# Comments

Two kinds of single-line comments are supported.

## Slashes

```b+
// comment to end of line
```

## Double dash

```b+
-- also a comment to end of line
```

## Example

```b+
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

Comments do not affect code generation and are not emitted into the binary.

## Limitations

| Feature | Status |
|---------|--------|
| `// ...` | ✅ |
| `-- ...` | ✅ |
| block `/* ... */` | ⛔ |

## See also

- [PLAN](plan.md)
- [Functions](functions.md)
