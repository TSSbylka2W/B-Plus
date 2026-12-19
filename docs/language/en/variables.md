# Variables and assignments

## Declaration

```bplus
var <name>: <type> [= <value>]
```

The type may be omitted; it is inferred from the value:

```bplus
var x: i64 = 42
var y = 10
```

Several variables separated by commas:

```bplus
var x: int, y: int, name: int
```

## PLAN state variables

```bplus
state Counter {
    var count: int = 0
    on tick -> Self {
        count += 1
    }
}
```

Bare identifiers are accepted in state bodies:

```bplus
state S {
    x
}
```

Such an identifier is registered as an `i64` variable.

State variable values live in slots that `main` allocates once and passes to
every handler, so a value persists across transitions and separate `fire`
calls:

```bplus
state Idle {
    var visits = 0
    on ping -> Self {
        visits += 1
        print_i64(visits)
    }
    entry { print("idle\n") }
}
```

## METAL variables

```bplus
fn main() {
    var x: i64 = 42
    var y = 10
    x = 20
    print_i64(x + y)
}
```

`let` declares an immutable variable; `let mut` declares a mutable one:

```bplus
fn main() {
    let x: i64 = 42
    let mut y: i64 = 10
    y += x
    print_i64(y)
}
```

Assigning to a `let` without `mut` (as well as writing through `&T` or using an
invalid assignment target) produces `E0315`; `bpc fix` can add `mut` to such a
binding.

## Assignment

```bplus
x = 42
```

Compound operators:

```bplus
x += 1
x -= 5
x *= 2
x /= 3
x %= 2
```

## Scope

- a function local is visible below its declaration;
- a variable declared in a block is visible inside that block;
- a state variable is visible in its handlers.

## Printing

```bplus
print("text\n")
print_i64(42)
```

## Example

```bplus
fn main() {
    var a: i64 = 7
    var b: i64 = 3
    a += b
    b *= 2
    print_i64(a)
    print_i64(b)
}
```

## Limitations

| Feature | Status | Note |
|---------|--------|------|
| `var` with type and inference | ✅ | verified |
| comma-separated `var` | 🟡 | in PLAN states |
| `=`, `+=`, `-=`, `*=`, `/=`, `%=` | ✅ | verified |
| `let`, `let mut` | ✅ | verified, `let` is immutable |
| state values across `fire` | ✅ | state slots, `examples/plan/statevar.bplus` |
| pointer assignment `*p = x` | ✅ | `examples/pointers.bplus` |

## See also

- [Types](types.md)
- [Operators](operators.md)
- [PLAN](plan.md)
