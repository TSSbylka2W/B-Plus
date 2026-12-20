# Variables and assignments

## 1. Declaration

```text
var_decl ::= "var" ident ":" type ("=" expr)? ("," ident ":" type)*
```

The type may be omitted when an initializer is present; it is inferred from the
value.

```bplus
var x: i64 = 42
var y = 10
var a: int, b: int, name: int
```

Without an initializer a variable receives the zero value of its type.

### 1.1. `let` and `let mut`

```text
let_decl ::= "let" "mut"? ident (":" type)? "=" expr
```

- `let x` — immutable binding;
- `let mut x` — mutable binding;
- `var x` — mutable variable (explicit or inferred type).

```bplus
fn main() {
    let x: i64 = 42
    let mut y: i64 = 10
    y += x
    print_i64(y)
}
```

Invariant: assignment to a `let` without `mut`, writing through `&T`, or
assigning to an invalid target produces `E0315`. `bpc fix` can add `mut` to
such a binding.

## 2. PLAN state variables

Inside a `state`, variables use the same syntax as in METAL:

```bplus
state Counter {
    var count: int = 0
    on tick -> Self {
        count += 1
    }
}
```

A bare identifier is shorthand:

```bplus
state S {
    x
}
```

It registers an `i64` variable.

Storage semantics: state variable values live in slots that the entry point
allocates once and passes to every handler. The value therefore persists
across transitions and separate `fire` calls:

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

A state variable is visible only inside its own `state`; cross-state access is
rejected by resolver scopes. Variables declared inside one handler body are
local and do not survive the handler call.

## 3. METAL variables and scope

```bplus
fn main() {
    var x: i64 = 42
    var y = 10
    x = 20
    print_i64(x + y)
}
```

Scope rules:

- a function local is visible below its declaration to the end of the body;
- a variable declared in a `{ ... }` block is visible inside that block;
- a state variable is visible in its `entry`/`exit`/guards/transition bodies.

## 4. Assignment

```text
assign ::= place ("=" | "+=" | "-=" | "*=" | "/=" | "%=") expr
place  ::= ident | place "." ident | place "[" expr "]" | "*" expr
```

```bplus
x = 42
x += 1
x -= 5
x *= 2
x /= 3
x %= 2
```

A compound operator expands to `x = x <op> value`:

| Form | Equivalent |
|------|------------|
| `x += y` | `x = x + y` |
| `x -= y` | `x = x - y` |
| `x *= y` | `x = x * y` |
| `x /= y` | `x = x / y` |
| `x %= y` | `x = x % y` |

Pointer assignment: `*p = x` (`examples/pointers.bplus`). Writing through `&T`
is rejected (`E0315`); mutation requires `&mut T` or ownership.

## 5. Printing

```bplus
print("text\n")
print_i64(42)
```

`print` prints a string, `print_i64` an integer, `print_bool` `true` or
`false`.

## 6. Example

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

## 7. Status

| Feature | Status | Check |
|---------|--------|-------|
| `var` with type and inference | ✅ | unit/E2E |
| comma-separated `var` | 🟡 | in PLAN states |
| `=`, `+=`, `-=`, `*=`, `/=`, `%=` | ✅ | unit/E2E |
| `let`, `let mut` | ✅ | `E0315`, `bpc fix` |
| state values across `fire` | ✅ | `examples/plan/statevar.bplus` |
| pointer assignment `*p = x` | ✅ | `examples/pointers.bplus` |

## 8. See also

- [Types](types.md)
- [Operators](operators.md)
- [PLAN](plan.md)
