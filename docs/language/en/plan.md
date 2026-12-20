# PLAN: states and events

PLAN is a deterministic state machine. A program declares states,
transitions, and entry points; `fire` fixes the event order.

## State

```bplus
state Red {
    on timer -> Green
    entry { print("RED\n") }
}
```

A state can contain variables (`var`), transitions (`on`, `always`, `timeout`), and
`entry` / `exit` blocks.

## Event transition

```bplus
on <event> -> <TargetState>
```

When the event fires, `exit` of the current state runs first, then the
transition body, then `entry` of the target state.

```bplus
state Green {
    on timer -> Yellow
    on pedestrian -> Red
}
```

## Guard

A condition in square brackets is checked before the transition:

```bplus
on open [key == 1] -> Opened
```

If it is false, that handler is skipped and the next `on` for the same event is
tried. Handlers are tried in declaration order; the first one whose guard passes
(or the first without a guard) wins. Guards are compiled into a function
returning `bool`.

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

## Transition body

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

## Self target

`-> Self` stays in the current state. `exit` and `entry` do not run, but the
transition body does:

```bplus
state Active {
    on bump -> Self { print("bump\n") }
    entry { print("active\n") }
}

fire bump
```

## Unconditional transition

```bplus
always -> <TargetState>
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

An `always` chain runs until it settles. A cycle must have a guard, otherwise
the program loops forever; a guarded cycle re-checks the condition on every
iteration.

`fire` never triggers `always`: events are handled only by `on` transitions.

## Timeout transition

```bplus
timeout(<milliseconds>) -> <TargetState>
```

`timeout(N)` fires when the state has stayed active for at least `N`
milliseconds; `N` must be an integer literal from 1 to 600000, otherwise the
strict checker reports `E0467`. A guard and transition body are allowed:

```bplus
state Wait {
    timeout(5000) [connected] -> Ready {
        print("timed out\n")
    }
}
```

Timeouts are checked during settle after `always` transitions and are
restarted whenever the state is entered or a `Self` transition runs. With a
static `fire` sequence a pending timeout only fires if its deadline has already
passed; on the final settle the machine waits for the deadline.

## Entry and exit

```bplus
state Door {
    entry { print("entered\n") }
    exit  { print("left\n") }
    on open -> Opened
}
```

- `entry { ... }` runs on entering the state;
- `exit { ... }` runs before leaving it.

For `-> Self` neither block runs.

## Event order

```bplus
fire open
fire knock
```

`fire` lists events in the order they arrive. The compiler builds a
deterministic dispatcher that selects the handler for the current state.

## Events from stdin

Instead of a static `fire` list, a program can read events line by line from
stdin:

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

`fire stdin` starts a loop: `bpc_read_line` reads a line, strips the newline,
and matches it against the program's known events. Unknown lines are
ignored, and EOF ends the program. An event only fires if the current state
has a transition for it.

```console
$ printf 'open\nclose\n' | bpc run stdin_events.bplus
idle
opened
idle
```

## Entry points

```bplus
entry main {
    print("Starting...\n")
}
```

`entry` runs once at startup. In a PLAN program `entry main` runs before the
state machine starts: its body first, then `entry` of the initial state.

```bplus
export entry Plugin_Init {
    print("init\n")
}
```

`export entry` is exported from a DLL (`bpc dll -exports`).

## Print

```bplus
print("text")
```

Escapes: `\n`, `\r`, `\t`, `\\`, `\"`.

## Complete example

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

## Limitations

| Feature | Status | Note |
|---------|--------|------|
| `state`, `on`, `always` | ✅ | E2E covered |
| `entry`, `exit` | ✅ | E2E covered |
| guard `[expr]` | ✅ | E2E covered |
| transition body `{ ... }` | ✅ | E2E covered |
| `-> Self` | ✅ | E2E covered |
| `fire` | ✅ | deterministic order |
| state variables across transitions | ✅ | slots, E2E covered |
| `stdin` to events | ✅ | `fire stdin`, E2E covered |
| `timeout(ms) -> State` | ✅ | monotonic deadlines, strict `E0467`, E2E covered |
| `final state` | ✅ | terminal states and strict checks E0454–E0459 |
| `bpc graph [--mermaid\|--html]` | ✅ | PLAN + pipeline diagrams |

## Final states and graph checks

The first declared state is the initial state. A state with no outgoing
transitions is a terminal state only when it is declared `final`:

```b+
final state Done {
    entry { print("done\n") }
}
```

The strict checker builds the state graph at compile time and rejects:

- `E0454` — a state that is unreachable from the initial state through
  `on`/`always`/`timeout` transitions (`Self` loops back to the same state; guards are
  treated as possibly true);
- `E0455` — a non-`final` state that has no outgoing transitions;
- `E0456` — a reachable cycle made entirely of unguarded `always` transitions
  (including `always -> Self`): add a guard, a fallback event, or break the cycle;
- `E0457` — a transition for an event after an earlier unguarded transition for
  the same event in the same state can never be selected (shadowed);
- `E0458` — a transition guard is impure: it assigns, accesses a global variable,
  or calls an effectful builtin or transitively impure function; pure expressions
  and effect-free functions are accepted;
- `E0459` — a `fire` with no `on` handler in any reachable state (`fire stdin` is
  exempt because event names are read dynamically);
- `E0467` — a `timeout(...)` duration is not a literal integer in `1..=600000`.

The `always`-cycle, shadowed-transition, and `fire` checks consider only reachable
states and executable transitions to avoid duplicating unreachable-code diagnostics.

`bpc graph <file>` prints the PLAN state diagram and pipeline stages as
Mermaid `stateDiagram-v2` / `flowchart` source; `bpc graph <file> --html
[-o out.html]` writes a self-contained HTML page with inline SVG, transition
tables and the pass dependency table. For pipelines the page lists
independent pass pairs that share a read buffer and write disjoint buffers
without hazards. Dispatch between states uses a balanced comparison tree, and
timeout state is allocated only for states that declare `timeout(...)`.

State variables keep their values across transitions and separate `fire`
calls. Variables declared inside one handler body are locals. A state variable
is visible only inside its own `state`; cross-state access is rejected by
resolver scopes.

## See also

- [Variables](variables.md)
- [Types](types.md)
- [Operators](operators.md)
- [Control flow](control-flow.md)
