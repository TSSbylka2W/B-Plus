# B-Plus Language Reference

Topic index. B-Plus is a compiled language with its own syntax: `{}` blocks, `fn`,
`let`/`let mut`/`var`, explicit types, and the METAL and PLAN domains. The
formal model and the limits of what is proven are in
[../FORMAL.md](../../FORMAL.md); the language charter is
[../LANGUAGE.md](../../LANGUAGE.md).

## 1. Topics

| Topic | Document | Status |
|-------|----------|--------|
| States, events, guards, transition bodies | [plan.md](plan.md) | ✅ |
| Variables and assignments | [variables.md](variables.md) | ✅ |
| Types and literals | [types.md](types.md) | ✅ |
| Operators and precedence | [operators.md](operators.md) | ✅ |
| `if`, `while`, `for`, `break`, `continue`, `match`, `when` | [control-flow.md](control-flow.md) | ✅ |
| Functions, parameters, `return`, `extern fn` | [functions.md](functions.md) | ✅ |
| Arrays and slices | [collections.md](collections.md) | ✅ |
| Structs and enums | [structs-enums.md](structs-enums.md) | ✅ |
| Comments | [comments.md](comments.md) | ✅ |
| Errors and diagnostics | [diagnostics.md](diagnostics.md) | ✅ |
| METAL overview | [metal.md](metal.md) | ✅ |

Russian originals: [../README.md](../README.md).

Legend: ✅ — implemented and covered by tests; 🟡 — syntax accepted, behaviour
limited; ⛔ — not implemented, not for production use.

## 2. Two domains

```text
B-Plus = METAL ∪ PLAN
METAL : fn, let/let mut/var, types, struct/enum, pipeline, HLSL
PLAN  : state, on, always, timeout, entry, exit, fire, final state
```

- **METAL** — regular code: functions, variables, types, loops, `extern fn`,
  `pipeline`/HLSL.
- **PLAN** — deterministic state machines: `state`, transitions `on`/`always`/
  `timeout`, `entry`/`exit`, `fire`.

The parser reads the whole file and classifies each declaration by its kind:
`state` belongs to PLAN; `fn` and `pipeline` belong to METAL. One file may
contain both domains.

## 3. Verification baseline

The implementation is the Rust compiler `bpc 1.0.0-dev`, 16 crates under
`crates/`. Feature checks:

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
```

`cargo test --workspace` includes crate unit tests and `tests/lessons/`; the
E2E runner executes `tests/e2e/cases.txt` (79 cases on the Windows target, 76
on the Linux target; 3 Windows-only cases are skipped). On an English-locale
host use `cargo test --workspace` and `cargo build -p bpc-cli`.

## 4. Boundaries

The documentation states only verified properties. A ⛔ construct may parse
but is not required to produce correct code; do not use it in working
programs. Where this reference is silent, the source of truth is `crates/` and
the tests.

## 5. Links

- [Documentation index](../../README.md)
- [Formal model](../../FORMAL.md)
- [Roadmap](../../ROADMAP.md)
- [Project status](../../../AGENTS/STATUS.md)
- [Error codes](../../../AGENTS/ERROR_CODES.md)
