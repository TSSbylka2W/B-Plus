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
| `E0411` | index not provably in bounds |
| `E0412` | possible division by zero or overflow |
| `E0413` | linear resource not released on every path |
| `E0414` | read before initialization |
| `E0415` | thread writes a shared global directly |
| `E0416` | error status never checked |
| `E0417` | reference stored in a field/global or returned to a local |
| `E0418` | network wait while a lock is held |
| `E0419` | network send not completed |
| `E0420` | child task not joined |
| `E0421` | allocation or buffer exceeds the hard limit |
| `E0422` | network wait has no valid timeout |
| `E0423` | kernel buffer is freed while an asynchronous operation is in flight |
| `E0424` | boolean result is discarded without being used |
| `E0425` | function or loop termination cannot be proven |
| `E0426` | function stack frame exceeds the hard limit |
| `E0427` | abort mechanism `assert` is not allowed in total functions |
| `E0428` | in-flight kernel buffer or handle is reused before completion |
| `E0429` | fresh linear resource is discarded or stored in an aggregate without release |
| `E0430` | network, filesystem, global, or FFI effect requires a missing capability |
| `E0431` | capability constructor `cap_*()` is called outside a trusted entry root |
| `E0432` | secret buffer is released with `mem_free` instead of `mem_free_secret` |
| `E0433` | secret data is printed or written to output |
| `E0434` | secret data is compared, branched on, or used as a divisor |
| `E0435` | thread borrow target is not a parent local or conflicts with another thread |

## Full reference

- [Error codes](../../../AGENTS/ERROR_CODES.md)
- [Common AI agent errors](../../../AGENTS/AI_ERRORS.md)
- [Commands and checks](../../../AGENTS/COMMANDS.md)
