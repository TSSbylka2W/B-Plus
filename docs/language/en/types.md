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

## 8. Vectors and SIMD

A vector type is `Simd<T, N>` or the equivalent `TxN` form:

```text
T ∈ {i8, u8, i16, u16, i32, u32, i64, u64, f32, f64}
1 ≤ N ≤ 64,   N · sizeof(T) ≤ 256 bytes
examples: Simd<u8, 16> = u8x16, Simd<i32, 8> = i32x8,
          Simd<f32, 4> = f32x4, Simd<f64, 2> = f64x2
```

`Bytes<N>` (`N > 0`) and `BitPlane<N>` (`N mod 8 = 0`,
`N/8 ∈ {1,2,4,8,16,32}`) are built in as well.

- Integer vectors: `+`, `-`, `&`, `|`, `^`, `~`, `==`, `!=`; float vectors:
  `+`, `-`, `*`, `/`, `==`, `!=`. Operations are element-wise; integer
  overflow wraps modulo the element width (`wrap_w`).
- `==`/`!=` return `bool`: true when all lanes match (or differ);
  ordering comparisons `<=`, `<`, `>=`, `>` also return `bool` and are true
  when the condition holds in every lane.
- Vector casts keep the same byte size: `let v: u8x32 = init as u8x32`,
  `let out: [32]u8 = v as [32]u8`; a different-size cast is `E0303`, an
  unsupported operation is `E0302`, division by a literal zero is `E0329`.

SIMD builtins:

| Function | Result | Meaning |
|----------|--------|---------|
| `simd_max(a, b)` | vector `a` | lane-wise `max(a_i, b_i)` |
| `simd_cmpeq(a, b)` | vector `a` | lane mask: all ones or 0 |
| `simd_movemask(v)` | `i64` | bit `i` = high bit of lane `v_i` |
| `simd_reduce_max(v)` | scalar `T` | maximum across all lanes |

Builtin errors: wrong argument count — `E0305`, non-vector argument or
mismatched vector types — `E0306`.

Native backend: 16-byte operations use SSE2; 32-byte operations use AVX2
when CPUID/XGETBV confirms it, otherwise two 16-byte SSE2 passes; other
sizes use a lane-by-lane scalar path with the same result. VM, native and
LLVM backends must agree (`tests/differential.rs`,
`crates/bpc-cli/tests/simd_builtins.rs`).

Not supported: vector shifts, gather/scatter, masked loads, integer vector
division.

## 9. Status

| Feature | Status | Check |
|---------|--------|-------|
| `i64`, `i32`, `bool` in expressions | ✅ | unit/E2E |
| `f64`/`f32`, SSE2 arithmetic | ✅ | `examples/floats.bplus` |
| string literals and escapes | ✅ | unit/E2E |
| `i8`, `i16`, `u8`, `u16`, `u32` | ✅ | unit/E2E |
| `Simd<T,N>`/`TxN`, float vectors, comparisons | ✅ | `tests/differential.rs` |
| `simd_max`/`simd_cmpeq`/`simd_movemask`/`simd_reduce_max` | ✅ | `simd_builtins.rs` |

## 10. See also

- [Variables](variables.md)
- [Operators](operators.md)
- [Arrays and slices](collections.md)
