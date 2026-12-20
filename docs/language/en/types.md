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
| `&T`, `ref T` | 8 bytes |
| `&mut T`, `ref mut T` | 8 bytes |
| `void` | 0 |

References are checked by the type checker: `&x` yields `&T`, `&mut x` yields
`&mut T`, passing `&x` where `&mut T` is expected fails with `E0306`, and
writing through `&T` fails with `E0315` (`&mut` example at
`examples/references.bplus`).

Safe references are checked by the borrow checker: one `&mut T` XOR any number
of `&T` borrows (E0333), no reads/writes/assignments to a borrowed owner,
no returning a reference to a local variable, and no reference outliving its
owner (E0334); a reference binding's borrow ends at its last use. Returning
a global reference or a reference parameter is allowed. Threads and atomics are supported: `thread_spawn`/`thread_join` run isolated
threads, while `atomic_load`/`atomic_store`/`atomic_add`/`atomic_cas`/
`atomic_fence` operate on `i64` cells. The strict checker restricts data passed
to threads (`E0436`) and writes to shared globals from workers (`E0415`);
references and `&mut` do not allow sharing mutable state without explicit
primitives. `*T` is a raw pointer and an explicit low-level escape hatch not
tracked by the borrow checker (like `unsafe` in Rust). Obtain one with an explicit cast:
`(&mut x) as *i64`, `(&x) as *Pair`, `7 as *i64` or `p as *i64`; cast back
with `p as i64`. `null` is compatible only with pointers (`let p: *i64 =
null`, `p == null`, `p != null`); `==`, `!=`, `<`, `>` work on pointers.
`*p` reads and writes through the address, `p.field` auto-dereferences a
pointer to a struct, `p[i]` reads/writes at `i * sizeof(T)` without bounds
checks, and `sizeof(p)` / `alignof(p)` return `8`. Pointers can be passed to
and returned from functions. See `examples/pointers.bplus` and
`examples/borrow.bplus`.
Precedence: `&mut x as *i64` parses as `&mut (x as *i64)`; write
`(&mut x) as *i64` to form a pointer.

## Literals

```bplus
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

```bplus
var count: i64 = 0
var ratio: f64 = 0.5
var ok: bool = true
```

Without an annotation the type is inferred from the value.

## Casts

Explicit casts use the `as` operator:

```bplus
let whole: i64 = (7.9) as i64
let real: f64 = 7 as f64
let raw: *i64 = (&mut x) as *i64
let addr: i64 = raw as i64
```

Scalar types, references, pointers, strings and `null` are accepted; an
invalid pair produces `E0303` ("cannot cast value of type ... to ..."). Strings
can be cast to `i64` and back (`s as i64`, `ptr as string`). See
`examples/floats.bplus` and `examples/pointers.bplus`. Arithmetic runs in 64-bit
registers; use `i64` and `u64` for portable code.

## Size and alignment

`sizeof(x)` and `alignof(x)` are evaluated at compile time and return `i64`.
The operand is either a type (`sizeof(Point)`, `sizeof([4]i32)`, `sizeof(i64)`)
or an expression (`sizeof(value)`, `sizeof(&value)`); struct and enum names
resolve as types first. Sizes follow the `LayoutEngine` rules (`#[packed]` and
`#[align]` are honored); references occupy 8 bytes. See `examples/sizeof.bplus`.

## Verified

| Feature | Status |
|---------|--------|
| `i64`, `i32`, `bool` in expressions | ✅ |
| `f64`/`f32` and SSE2 arithmetic | ✅ | `examples/floats.bplus` |
| string literals and escapes | ✅ |
| `i8`, `i16`, `u8`, `u16`, `u32` | ✅ |

## See also

- [Variables](variables.md)
- [Operators](operators.md)

## Vectors

Built-in fixed-size vector types (16 or 32 bytes): `u8x16`, `i8x16`, `u16x8`,
`i16x8`, `u32x4`, `i32x4`, `u64x2`, `i64x2`, `u8x32`, `i8x32`, `u16x16`,
`i16x16`, `u32x8`, `i32x8`, `u64x4`, `i64x4`.

- `+`, `-`, `^`, `&`, `|`, `~` are element-wise (wrapping). `==` and `!=`
  return `bool`: true when every byte (lane) of both vectors matches (or
  differs for `!=`).
- Create and read vectors with same-size casts:
  `let v: u8x32 = init as u8x32`, `let out: [32]u8 = v as [32]u8`.
  Cross-size casts are `E0303`, unsupported operations are `E0302`.
- The native backend checks CPUID/XGETBV: 32-byte operations use YMM when AVX2
  is present and an SSE2 fallback otherwise; 16-byte operations always use SSE2.
- VM, native and LLVM backends must agree (differential test and
  `examples/vectors.bplus`).

Not supported yet: ordering comparisons, shifts, gather/scatter, masked loads.
