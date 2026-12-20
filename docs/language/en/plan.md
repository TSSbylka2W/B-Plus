# PLAN: states and events

## 1. Model

PLAN is a deterministic state machine:

```text
M = (S, s₀, E, δ, F)
S  — finite set of states (state)
s₀ — first declared state (initial)
E  — events (names, fire, stdin, timeout)
δ  — transitions on / always / timeout with guards and bodies
F  ⊆ S — final states (final state)
```

A program declares states, transitions and entry points; `fire` fixes the
event order. A state contains variables (`var`), transitions `on`, `always`,
`timeout` and `entry`/`exit` blocks.

```bplus
state Red {
    on timer -> Green
    entry { print("RED\n") }
}
```

## 2. Event transition

```text
on_decl ::= "on" ident ("[" expr "]")? "->" target ("{" stmt* "}")?
target  ::= ident | "Self"
```

Execution order:

```text
exit(current) → body(transition) → entry(target)
```

```bplus
state Green {
    on timer -> Yellow
    on pedestrian -> Red
}
```

### 2.1. Guard

A condition in square brackets is checked before the transition:

```bplus
on open [key == 1] -> Opened
```

If the guard is false, the handler is skipped and the next `on` for the same
event is tried. Handlers are tried in declaration order; the first whose guard
passes (or the first without a guard) wins. A guard compiles into a separate
function returning `bool` and must be pure (`E0458`).

```bplus
state Door {
    on open [false] -> Broken
    on knock [true] -> Opened
    entry { print("locked\n") }
    exit { print("unlock\n") }
}

state Opened {
    entry { print("opened\n") }
}

final state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
```

### 2.2. Transition body

A braced body runs between `exit` and `entry`:

```bplus
state Idle {
    on activate -> Active { print("switching\n") }
    entry { print("idle\n") }
    exit { print("leaving idle\n") }
}

state Active {
    entry { print("active\n") }
}

fire activate
```

### 2.3. `Self` target

`-> Self` stays in the current state: `exit` and `entry` do not run, the
transition body does. A `timeout` is restarted.

```bplus
state Active {
    on bump -> Self { print("bump\n") }
    entry { print("active\n") }
}

fire bump
```

## 3. Unconditional transition `always`

```text
always_decl ::= "always" ("[" expr "]")? "->" target ("{" stmt* "}")?
```

`always` is checked right after `entry` of the new state (and after every
transition into it), without waiting for an event. If the guard passes, the
transition runs and the check repeats for the new state; otherwise the machine
stays in the state and waits for an event.

```bplus
state Boot {
    var attempts = 0
    always [attempts < 2] -> Retry {
        attempts += 1
    }
    on go -> Ready
}

state Retry {
    always -> Boot
}
```

Invariants:

- an `always` chain runs until it settles;
- a cycle of unguarded `always` transitions is rejected by the strict checker
  (`E0456`);
- a guard is re-checked on every iteration;
- `fire` never triggers `always`: events are handled only by `on`.

## 4. Timeout

```text
timeout_decl ::= "timeout" "(" int_literal ")" ("[" expr "]")? "->" target ("{" stmt* "}")?
```

`timeout(N)` fires when the state has stayed active for at least `N` ms. `N`
is an integer literal in `1..=600000`, otherwise `E0467`. A guard and body are
allowed:

```bplus
state Wait {
    timeout(5000) [connected] -> Ready {
        print("timed out\n")
    }
}
```

Timeouts are checked during settle after `always` transitions and restart on
entry or `-> Self`. With a static `fire` sequence a timeout fires only if its
deadline has already passed; on the final settle the machine waits for the
deadline. Deadlines use `monotonic_ms`.

## 5. `entry` and `exit`

```bplus
state Door {
    entry { print("entered\n") }
    exit  { print("left\n") }
    on open -> Opened
}
```

- `entry { ... }` runs on entering the state;
- `exit { ... }` runs before leaving it;
- neither runs for `-> Self`.

## 6. Events and `fire`

```bplus
fire open
fire knock
```

`fire` lists events in arrival order. The compiler builds a deterministic
dispatcher selecting the current state's handler for each event. State
dispatch uses a balanced comparison tree; timeout memory is allocated only for
states declaring `timeout(...)`.

### 6.1. `fire stdin`

```bplus
state Idle {
    on open -> Opened
    entry { print("idle\n") }
}

state Opened {
    on close -> Idle
    entry { print("opened\n") }
}

fire stdin
```

`fire stdin` runs a loop: `bpc_read_line` reads a line, strips `\n`/`\r\n`,
and matches it against known events. Unknown lines are ignored; EOF ends the
program. An event fires only if the current state has a transition for it.

```console
$ printf 'open\nclose\n' | bpc run stdin_events.bplus
idle
opened
idle
```

## 7. Entry points and printing

```bplus
entry main {
    print("Starting...\n")
}

export entry Plugin_Init {
    print("init\n")
}
```

`entry` runs once at startup. In a PLAN program `entry main` runs before the
machine starts: its body first, then `entry` of the initial state.
`export entry` is exported from a DLL (`bpc dll -exports`).

`print("text")` supports escapes `\n`, `\r`, `\t`, `\\`, `\"`.

## 8. Complete example

```bplus
state Locked {
    on open [false] -> Broken
    on knock [true] -> Opened
    entry { print("locked\n") }
    exit  { print("unlock\n") }
}

state Opened {
    entry { print("opened\n") }
    exit  { print("lock\n") }
    on close -> Locked
}

final state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
fire close
```

## 9. Final states and graph checks

The first declared state is initial. A state with no outgoing transitions is
terminal only when declared `final`:

```bplus
final state Done {
    entry { print("done\n") }
}
```

The strict checker builds the state graph and rejects:

| Code | Condition |
|------|-----------|
| `E0454` | state unreachable from the initial state via `on`/`always`/`timeout` (`Self` loops back; guards are treated as possibly true) |
| `E0455` | non-`final` state with no outgoing transitions |
| `E0456` | reachable cycle made entirely of unguarded `always` transitions (including `always -> Self`) |
| `E0457` | a transition for an event after an earlier unguarded transition for the same event in the same state can never be selected (shadowed) |
| `E0458` | impure guard: assignment, global access, effectful builtin or transitively impure function |
| `E0459` | `fire` event with no `on` handler in any reachable state (`fire stdin` is exempt) |
| `E0467` | `timeout(...)` duration is not an integer literal in `1..=600000` |

The `always`-cycle, shadowed-transition and `fire` checks consider only
reachable states and executable transitions.

`bpc graph <file>` prints the PLAN state diagram and pipeline stages as
Mermaid (`stateDiagram-v2` / `flowchart`); `bpc graph <file> --html
[-o out.html]` writes a self-contained HTML page with inline SVG, transition
and pass tables. For pipelines the page lists independent pass pairs: a shared
read buffer, disjoint written buffers and no read/write hazards. Examples:
`examples/plan/always.bplus`, `examples/stage9_unified.bplus`.

State variable scope: a state variable is visible only inside its own `state`;
cross-state access is rejected by resolver scopes. Variables inside one
handler body are locals.

## 10. Status

| Feature | Status | Note |
|---------|--------|------|
| `state`, `on`, `always` | ✅ | E2E |
| `entry`, `exit` | ✅ | E2E |
| guard `[expr]` | ✅ | E2E, `E0458` |
| transition body `{ ... }` | ✅ | E2E |
| `-> Self` | ✅ | E2E |
| `fire` | ✅ | deterministic order |
| state variables across transitions | ✅ | slots, E2E |
| `stdin` → events | ✅ | `fire stdin`, E2E |
| `timeout(ms) -> State` | ✅ | `monotonic_ms`, `E0467`, E2E |
| `final state` | ✅ | `E0454`–`E0459` |
| `bpc graph [--mermaid\|--html]` | ✅ | PLAN and pipeline |

Examples: `examples/plan/lock.bplus`, `counter.bplus`, `guard.bplus`,
`guards_chain.bplus`, `body.bplus`, `statevar.bplus`, `stdin_events.bplus`,
`always.bplus`, `prelude.bplus`, `examples/plan_timeout.bplus`.

## 11. See also

- [Variables](variables.md)
- [Types](types.md)
- [Operators](operators.md)
- [Control flow](control-flow.md)
