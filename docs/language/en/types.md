# Types and literals

## 1. Integers and `bool`

| Type | Size | Semantics |
|------|------|-----------|
| `i8`, `int8`, `byte`, `bool` | 1 byte | `bool ∈ {0, 1}` |
| `i16`, `int16`, `short`, `half` | 2 bytes | signed/unsigned by name |
| `i32`, `int32`, `u32` | 4 bytes | |
| `i64`, `int64`, `u64` | 8 bytes | main integer type |
| `int`, `uint` | 8 bytes | aliases for `i64`, `u64` |

Arithmetic runs in 64-bit registers; use `i64`/`u64` for portable code.
Constant-expression overflow is `E0331`.

## 2. Floating point

| Type | Memory | Computation |
|------|--------|-------------|
| `f32`, `float` | 4 bytes | widened to `double` on load |
| `f64` | 8 bytes | `double` |

`+`, `-`, `*`, `/`, comparisons and unary minus use SSE2 instructions
(`addsd`, `divsd`, `ucomisd`, `cvtsi2sd`, `cvttsd2si`), not integer emulation.
`%` on floats is rejected by the type checker (`E0302`): cast to an integer
first.

```bplus
fn main() {
    let x: f64 = 7.5
    let y: f64 = 2.0
    print_i64((x / y) as i64)
    if x > y {
        print("bigger\n")
    }
}
```

## 3. Pointers, references and special types

| Type | Size | Purpose |
|------|------|---------|
| `*T` | 8 bytes | raw pointer, explicit low-level escape from borrow checks |
| `&T`, `ref T` | 8 bytes | shared reference |
| `&mut T`, `ref mut T` | 8 bytes | exclusive reference |
| `void` | 0 | no result |

### 3.1. References

`&x : &T`, `&mut x : &mut T`. Passing `&T` where `&mut T` is expected is
`E0306`; writing through `&T` is `E0315`.

```bplus
fn bump(p: &mut i64) {
    *p += 2
}

fn main() {
    var x: i64 = 5
    bump(&mut x)
    print_i64(x)
}
```

`&mut pair.left` takes the address of a struct field; `*p` reads and writes
through the address. Field/index access through `&`/`&mut` auto-dereferences.

### 3.2. Borrow checker

Borrow invariant for safe references:

```text
borrows(x) = shared* ⊕ exclusive?          (never both)
write(x) ⇒ borrows(x) = ∅
read(x)  ⇒ exclusive ∉ borrows(x)
lifetime(ref) ≤ lifetime(owner)
```

- one `&mut T` XOR any number of `&T` (`E0333`);
- a second `&mut x`, `&x` while `&mut x` is active, and reads or writes of `x`
  (including `x.field`, `x[i]`) under a conflicting borrow are rejected
  (`E0333`);
- a reference does not outlive its owner: returning a reference to a local and
  storing a reference to an inner-block local in an outer binding are rejected
  (`E0334`);
- returning a reference to a global or a reference parameter is allowed;
- a borrow held through a reference variable ends at its last use, so
  `let r = &mut arr; r[0] = 1; print_i64(arr[0])` compiles.

Threads and atomics: `thread_spawn`/`thread_join` run isolated threads;
`atomic_load`/`atomic_store`/`atomic_add`/`atomic_cas`/`atomic_fence` operate
on `i64` cells. The strict checker restricts values passed to threads (`E0436`)
and writes to shared globals from workers (`E0415`); references and `&mut` do
not permit sharing mutable state without explicit primitives.

### 3.3. Raw pointers `*T`

`*T` is an 8-byte raw pointer not tracked by the borrow checker for lifetime.
Obtain and cast back explicitly:

```bplus
let p: *i64 = (&mut x) as *i64
let q: *Pair = (&x) as *Pair
let addr: i64 = p as i64
let raw: *i64 = 7 as *i64
```

- `null` is compatible only with pointers (`let p: *i64 = null`, `p == null`,
  `p != null`); `==`, `!=`, `<`, `>` work on pointers;
- `*p` reads and writes through the address; `p.field` dereferences a pointer
  to a struct; `p[i]` addresses the element at offset `i * sizeof(T)` without
  bounds checks;
- `sizeof(p) == alignof(p) == 8`; pointers can be passed to and returned from
  functions;
- precedence: `&mut x as *i64` parses as `&mut (x as *i64)`; write
  `(&mut x) as *i64` to form a pointer.

See `examples/pointers.bplus`.

## 4. Literals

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
| `\"` | double quote |

A string is a NUL-terminated byte sequence; `""` is empty, `"""` starts a
multiline string.

## 5. Type annotations and inference

```bplus
var count: i64 = 0
var ratio: f64 = 0.5
var ok: bool = true

var n = 10
var name = "b+"
var flag = false
```

Without an annotation the type is inferred from the initializer. Type mismatch
is `E0301`; invalid operands are `E0302`.

## 6. Casts

Explicit casts use `as`:

```bplus
let whole: i64 = (7.9) as i64
let real: f64 = 7 as f64
let raw: *i64 = (&mut x) as *i64
let addr: i64 = raw as i64
```

Scalar types, references, pointers, strings and `null` are accepted; an
invalid pair is `E0303` (`cannot cast value of type ... to ...`). Strings cast
to `i64` and back (`s as i64`, `ptr as string`). See
`examples/floats.bplus`, `examples/pointers.bplus`.

## 7. Size and alignment

`sizeof(x)` and `alignof(x)` are compile-time expressions returning `i64`. The
operand is a type (`sizeof(Point)`, `sizeof([4]i32)`, `sizeof(i64)`) or an
expression (`sizeof(value)`, `sizeof(&value)`); struct and enum names resolve
as types first. Sizes follow `LayoutEngine` (`#[packed]`/`#[align]` honored);
references and pointers occupy 8 bytes. See `examples/sizeof.bplus`.

## 8. Vectors

Built-in fixed-size vector types (16 or 32 bytes):

```text
16B: u8x16, i8x16, u16x8, i16x8, u32x4, i32x4, u64x2, i64x2
32B: u8x32, i8x32, u16x16, i16x16, u32x8, i32x8, u64x4, i64x4
```

- `+`, `-`, `^`, `&`, `|`, `~` are element-wise; overflow wraps modulo the
  element width;
- `==`, `!=` return `bool`: true when every byte (lane) matches (differs for
  `!=`);
- create and read with same-size casts: `let v: u8x32 = init as u8x32`,
  `let out: [32]u8 = v as [32]u8`; cross-size casts are `E0303`, unsupported
  operations are `E0302`;
- the native backend checks CPUID/XGETBV: 32-byte operations use YMM under
  AVX2 and an SSE2 fallback otherwise; 16-byte operations always use SSE2;
- VM, native and LLVM backends must agree (`tests/differential.rs`,
  `examples/vectors.bplus`).

Not supported: ordering comparisons, shifts, gather/scatter, masked loads.

## 9. Status

| Feature | Status | Check |
|---------|--------|-------|
| `i64`, `i32`, `bool` in expressions | ✅ | unit/E2E |
| `f64`/`f32`, SSE2 arithmetic | ✅ | `examples/floats.bplus` |
| string literals and escapes | ✅ | unit/E2E |
| `i8`, `i16`, `u8`, `u16`, `u32` | ✅ | unit/E2E |
| 16/32-byte vectors | ✅ | `tests/differential.rs` |

## 10. See also

- [Variables](variables.md)
- [Operators](operators.md)
- [Arrays and slices](collections.md)
