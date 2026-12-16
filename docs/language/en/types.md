# Types and literals

## Integers and bool

| Type | Size | Note |
|------|------|------|
| `i8`, `int8`, `byte`, `bool` | 1 byte | `bool` is 0 or 1 |
| `i16`, `int16`, `short`, `half` | 2 bytes | |
| `i32`, `int32`, `u32` | 4 bytes | |
| `i64`, `int64`, `u64` | 8 bytes | main integer type |
| `int`, `uint` | 8 bytes | aliases for `i64` and `u64` |

## Floating point

| Type | Size |
|------|------|
| `f32`, `float` | 4 bytes |
| `f64` | 8 bytes |

## Pointers and special types

| Type | Size |
|------|------|
| `*T` | 8 bytes |
| `void` | 0 |

Safe references are checked by the borrow checker: one `&mut T` XOR any number
of `&T` borrows (E0333), no reads/writes/assignments to a borrowed owner,
no returning a reference to a local variable, and no reference outliving its
owner (E0334); a reference binding's borrow ends at its last use. Returning
a global reference or a reference parameter is allowed. There is no shared
mutable threading, so safe code is data-race free by construction.

`*T` is a raw pointer and an explicit low-level escape hatch not tracked by
the borrow checker (like `unsafe` in Rust). Obtain one with an explicit cast:
`(&mut x) as *i64`, `(&x) as *Pair`, `7 as *i64` or `p as *i64`; cast back
with `p as i64`. `null` is compatible only with pointers (`let p: *i64 =
null`, `p == null`, `p != null`); `==`, `!=`, `<`, `>` work on pointers.
`*p` reads and writes through the address, `p.field` auto-dereferences a
pointer to a struct, `p[i]` reads/writes at `i * sizeof(T)` without bounds
checks, and `sizeof(p)` / `alignof(p)` return `8`. Pointers can be passed to
and returned from functions. See `examples/pointers.b+` and
`examples/borrow.b+`.
Precedence: `&mut x as *i64` parses as `&mut (x as *i64)`; write
`(&mut x) as *i64` to form a pointer.

## Literals

```b+
42
-7
3.14
true
false
"text\n"
```

String escapes:

| Form | Meaning |
|------|---------|
| `\n` | newline |
| `\r` | carriage return |
| `\t` | tab |
| `\\` | backslash |
| `\"` | quote |

## Type annotations

```b+
var count: i64 = 0
var ratio: f64 = 0.5
var ok: bool = true
```

Without an annotation the type is inferred from the value.

## Casts

Explicit casts are not documented as stable yet. Arithmetic runs in 64-bit
registers; use `i64` and `u64` for portable code.

## Size and alignment

`sizeof(x)` and `alignof(x)` are evaluated at compile time and return `i64`.
The operand is either a type (`sizeof(Point)`, `sizeof([4]i32)`, `sizeof(i64)`)
or an expression (`sizeof(value)`, `sizeof(&value)`); struct and enum names
resolve as types first. Sizes follow the `LayoutEngine` rules (`#[packed]` and
`#[align]` are honored); references occupy 8 bytes. See `examples/sizeof.b+`.

## Verified

| Feature | Status |
|---------|--------|
| `i64`, `i32`, `bool` in expressions | ✅ |
| `f64` declarations | 🟡 |
| string literals and escapes | ✅ |
| `f32`, `i8`, `i16`, `u8`, `u16` | 🟡 |

## See also

- [Variables](variables.md)
- [Operators](operators.md)
