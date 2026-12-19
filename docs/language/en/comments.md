# Comments

Two kinds of single-line comments are supported.

## Slashes

```bplus
// comment to end of line
```

## Double dash

```bplus
-- also a comment to end of line
```

## Example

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
