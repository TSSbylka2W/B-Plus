# B+ Language Reference

One index, split by topic. The large README sections are broken into small
documents so each topic can be read on its own.

## Start here

| Topic | Document | Status |
|-------|----------|--------|
| States, events, guards, transition bodies | [plan.md](plan.md) | ✅ |
| Variables and assignments | [variables.md](variables.md) | 🟡 |
| Types and literals | [types.md](types.md) | ✅ |
| Operators and precedence | [operators.md](operators.md) | ✅ |
| `if`, `while`, `for`, `break`, `continue` | [control-flow.md](control-flow.md) | ✅ |
| Functions, parameters, `return`, `extern fn` | [functions.md](functions.md) | ✅ |
| Arrays and slices | [collections.md](collections.md) | ✅ |
| Structs and enums | [structs-enums.md](structs-enums.md) | ⛔ |
| Comments | [comments.md](comments.md) | ✅ |
| Errors and diagnostics | [diagnostics.md](diagnostics.md) | ✅ |
| METAL overview | [metal.md](metal.md) | ✅ |

Russian originals: [../README.md](../README.md).

## Legend

| Mark | Meaning |
|------|---------|
| ✅ | works and is verified |
| 🟡 | syntax is accepted, behavior is limited |
| ⛔ | WIP: not implemented, do not use in production |

## Two domains

B+ has exactly two domains in one syntax:

- **PLAN** — state machines: `state`, `on`, `always`, `entry`, `exit`, `fire`.
- **METAL** — regular code: `fn`, `var`, `if`, `while`, `for`, `extern fn`.
  GPU/pipeline (`pipeline`, HLSL generation) belongs to METAL, not to a
  separate domain.

The parser reads the whole file and classifies each declaration by its kind.

## Verified baseline

```powershell
zig build
zig build test
powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1 check
```

`build.ps1 check` runs strict checks, the verified pipeline over `examples/`,
and E2E on Windows and Linux images.

## Important

WIP features are marked honestly. A ⛔ construct may parse but does not
produce correct code yet. Do not rely on it in working programs.

## Links

- [Documentation index](../../README.md)
- [Roadmap](../../ROADMAP.md)
- [Project status](../../../AGENTS/STATUS.md)
- [Error codes](../../../AGENTS/ERROR_CODES.md)
