# Variables and assignments

## Declaration

```b+
var <name>: <type> [= <value>]
```

The type may be omitted; it is inferred from the value:

```b+
var x: i64 = 42
var y = 10
```

Several variables separated by commas:

```b+
var x: int, y: int, name: int
```

## PLAN state variables

```b+
state Counter {
    var count: int = 0
    on tick -> Self {
        count += 1
    }
}
```

Bare identifiers are accepted in state bodies:

```b+
state S {
    x
}
```

Such an identifier is registered as an `i64` variable.

State variable values live in slots that `main` allocates once and passes to
every handler, so a value persists across transitions and separate `fire`
calls:

```b+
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

```b+
fn main() {
    var x: i64 = 42
    var y = 10
    x = 20
    print_i64(x + y)
}
```

`let` declares an immutable variable; `let mut` declares a mutable one:

```b+
fn main() {
    let x: i64 = 42
    let mut y: i64 = 10
    y += x
    print_i64(y)
}
```

Assigning to a `let` without `mut` produces `E0306`.

## Assignment

```b+
x = 42
```

Compound operators:

```b+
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

```b+
print("text\n")
print_i64(42)
```

## Example

```b+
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
| state values across `fire` | ⛔ | WIP |
| pointer assignment `*p = x` | ⛔ | WIP |

## See also

- [Types](types.md)
- [Operators](operators.md)
- [PLAN](plan.md)
