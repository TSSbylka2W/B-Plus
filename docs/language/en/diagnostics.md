# Errors and diagnostics

## Message format

```text
main.b+:67:81: error[E0403]: duplicate match arm pattern
  help: remove the arm that repeats an earlier pattern
  fix [safe]: remove duplicate match arm
```

A diagnostic contains:

- a stable code (`E0001`, `E0101`, `E0315`, `E0403`, and so on);
- file and byte range `start:end`;
- severity (`error`/`warning`) and stage;
- `help` and machine-readable `fixes` when available.

## Check without running

```bash
bpc check example.b+
```

The command runs Parser → Resolver → Typecheck → Strict → HIR → BIR → MIR and
prints `ok` when no errors are found. Exit codes: `0` for success, `1` for a
compile or run error.

## Automatic fixes

Diagnostics may carry safe fixes as a set of edits
`Edit(start, end, replacement)`. `bpc fix` applies them and re-runs the
pipeline until no further fixes are found (at most eight rounds). Conflicting
and unsafe fixes are skipped.

```bash
bpc fix broken.b+          # print fixed source to stdout
bpc fix broken.b+ -w       # rewrite the file in place
```

Currently fixed automatically:

- missing closing `)`, `]`, `}` (inserted at the error position);
- unreachable statement after `return`/`break`/`continue` (`E0405`);
- unreachable after `_` or duplicate `match` arm (`E0402`/`E0403`);
- assignment to an immutable `let` binding (`E0315`) — `mut` is added.

## Common errors

| Code | Cause |
|------|-------|
| `E0001` | parser syntax error |
| `E0101` | name not found in scope |
| `E0102` | duplicate declaration |
| `E0207` | implicit conversion between types |
| `E0301` | type mismatch |
| `E0315` | assignment to an immutable binding or reference |
| `E0328` | constant array index out of bounds |
| `E0329` | constant division by zero |
| `E0331` | constant expression overflow |
| `E0401`–`E0406` | strict checker errors |

## Full reference

- [Error codes](../../../AGENTS/ERROR_CODES.md)
- [Common AI agent errors](../../../AGENTS/AI_ERRORS.md)
- [Commands and checks](../../../AGENTS/COMMANDS.md)
