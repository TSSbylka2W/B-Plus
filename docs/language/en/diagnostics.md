# Errors and diagnostics

## Message format

```text
error[UnknownVariable]: test_error.b+:4:1
   4 |     print_i64(y);
     | ^
```

A diagnostic contains:

- a stable code (`UnknownVariable`);
- path, line, and column;
- a source excerpt;
- `help` and machine-readable `fixes` when available.

## Check without running

```powershell
zig\zig-out\bin\bpc.exe check example.b+
```

The command runs Parser → HIR → THIR → BIR → MIR → x64 and prints `PASS` for
each layer.

## Exit codes

| Code | Meaning |
|------|---------|
| 0 | success |
| 1 | compile or run error |

## Machine format for agents

A JSON Lines stream is available:

```text
bpc.meta/1
bpc.diagnostic/1
bpc.summary/1
```

Diagnostics are deterministic. `expected` and `found` fields support
automatic fixes.

## Common errors

| Code | Cause |
|------|-------|
| `UnknownVariable` | variable is not declared |
| `ReturnTypeMismatch` | a function with a result type has no `return` |
| `store_target_not_pointer` | store target is not a pointer |
| `type_not_pointer` | load source is not a pointer |

## Full reference

- [Error codes](../../../AGENTS/ERROR_CODES.md)
- [Common AI agent errors](../../../AGENTS/AI_ERRORS.md)
- [Commands and checks](../../../AGENTS/COMMANDS.md)
