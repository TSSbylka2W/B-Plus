# Structs and enums

## 1. Structs

```text
struct_decl ::= "struct" ident ("<" params ">")? "{" (field ("," field)* ","?)* "}"
field       ::= ident ":" type
```

```bplus
struct Point {
    x: i64
    y: i64
}

fn main() {
    var p: Point
    p.x = 10
    p.y = 20
    print_i64(p.x + p.y)
}
```

A plain struct uses natural field sizes and alignments (`#[repr(C)]`):
`bool`/`u8` — 1 byte, `u16` — 2, `i32`/`u32`/`f32` — 4, `i64`/`f64`/
references/pointers — 8. `#[packed]` and `#[align(N)]` change layout
explicitly; invalid/conflicting attributes are `E0320`–`E0322`. A declaration
without an initializer is zero-filled.

Field and index access through `&`/`&mut` auto-dereferences:

```bplus
fn bump(p: &mut Outer) {
    p.tag = 5
    p.inner.a = 13
    p.data[1] = 7
}
```

Writing through `&T` is rejected (`E0315`); `&mut T` or ownership is required.

### 1.1. Struct literals

```bplus
var p = Point { x: 10, y: 20 }
var q: Point = Point { y: 7, x: 3 }
```

Fields may be listed in any order; omitted fields are zero-filled; the type is
inferred from the literal. A literal is allowed in `var`/`let` and lowers to
per-field assignments. Unknown field — `E0202`/`E0310`; duplicate field
initializer — `E0102`/`E0330`; duplicate field in a declaration — `E0330`.

### 1.2. Generic structs

`struct Box<T> { value: T }`: annotation `Box<i64>`, literal
`Box::<i64> { value: 7 }`. Monomorphization creates a separate struct per type
argument set. See `examples/generics.bplus`.

## 2. View structs

A `view struct` is a typed view over memory owned by another value. Its layout
matches a plain struct, but a view value cannot be stored, copied, returned or
passed by value:

```bplus
struct Packet {
    kind: i64
    size: i64
}

view struct PacketView {
    kind: i64
    size: i64
}

fn total(view: *PacketView) -> i64 {
    return (*view).kind + (*view).size
}

fn main() {
    var packet = Packet { kind: 40, size: 2 }
    let view: *PacketView = (&mut packet) as *PacketView
    print_i64(total(view))
}
```

View invariants:

- access only through `*View`; `(&mut owner) as *View` roots a view at one
  owner (variable, field or element);
- an active view freezes direct mutation of the source; reading the source
  remains allowed;
- a second view of the same root before the first ends is rejected;
- `E0333`: local `View` values, `View`/`*View` fields/globals, returning
  `*View`, a second view, writing the source while a view is active.

See `examples/view_structs.bplus`.

### 2.1. Field views and `Bytes<N>`

```text
field_decl ::= "field" ident ":" "Bytes" "<" N ">" "{" (ident ":" type "@" offset)* "}"
```

`field Name : Bytes<N> { ... }` declares a fixed-size zero-copy view struct of
exactly `N` bytes with explicit field offsets. Checks:

- a field crossing `Bytes<N>` bounds — `E0323`;
- `sizeof(Name) == N`, `alignof(Name) == 1`;
- access through `view Name` (alias of `*Name`) from a rooted owner.

```bplus
field Header : Bytes<8> {
    kind: u16 @ 0
    len: u16 @ 2
    payload: u32 @ 4
}

fn total(header: view Header) -> i64 {
    return ((*header).kind as i64) + ((*header).payload as i64)
}

fn main() {
    var raw: [8]u8 = [1, 0, 2, 0, 5, 0, 0, 0]
    let header: view Header = (&mut raw) as view Header
    print_i64(total(header))
}
```

`Bytes<N>` is an alias for `[N]u8` and also works as an ordinary type.

`BitPlane<N>` is a dense N-bit plane (`N` a multiple of 8): 8/16/32/64 bits map
to an unsigned integer of that size, 128/256 bits map to `u8x16`/`u8x32`;
operators `+ - ^ & | ~ == !=`. See `benchmarks/field_stream.bplus`.

## 3. Derived traits (`derive`)

```bplus
#[derive(Clone, Eq, Debug)]
struct Point {
    x: i64
    y: i64
}

fn main() {
    let p: Point = Point { x: 3, y: 4 }
    let q: Point = Point.clone(p)
    print(Point.debug(q))
    print_bool(Point.eq(p, q))
}
```

| Trait | Method | Result |
|-------|--------|--------|
| `Clone` | `T.clone(x)` | independent copy of `x` |
| `Eq` | `T.eq(x, y)` | `bool`, field-by-field/variant-by-variant equality |
| `Debug` | `T.debug(x)` | formatted string, e.g. `Point { x: 3, y: 4 }` |

Derive works for structs and enums, including generic types after
monomorphization and enum variants with positional fields (`Shape.Circle(7)`).
Supported field types: integers, `bool`, `string`, fixed-size arrays, nested
structs/enums deriving the same trait; floating point for `Clone`/`Eq` only
(not `Debug`). Generic code may use bounds such as
`fn show<T: Clone + Eq + Debug>(x: T)`.

`E0001` — invalid derive: unknown trait, empty list, attribute on a non-struct/
non-enum, unsupported field type (e.g. raw pointer), nested type missing the
same derive, `Debug` with a floating-point field.

See `examples/stage7_derive.bplus`.

## 4. Enums and `match`

```bplus
enum Color {
    Red
    Yellow
    Green
}
```

Variants are integer constants: `Red = 0`, `Yellow = 1`, `Green = 2`.

```bplus
fn score(c: Color) -> i64 {
    match c {
        Color.Red => { return 10 }
        Color.Green => { return 20 }
        _ => { return 0 }
    }
}
```

`match` lowers to an `if`/`else if` chain over a temporary variable; integer
patterns, enum variants and `_`/`else` are supported. String patterns, ranges
and `match` as an expression are not supported. Enum exhaustiveness is
enforced by the strict checker (`E0401`/`E0510`); integer patterns without `_`
do not require a default arm. See [control-flow.md](control-flow.md).

## 5. Status

| Feature | Status |
|---------|--------|
| parse `struct` | ✅ |
| `view struct` and `*View` | ✅ |
| parse `enum` | ✅ |
| `p.x` access and `p.x = v` write | ✅ |
| struct literal | ✅ |
| nested structs, arrays and references in fields | ✅ |
| auto-deref `p.x`/`p[i]` through `&`/`&mut` | ✅ |
| pass and return structs by value | ✅ |
| enum variants as constants | ✅ |
| `match` over integers and enums (statement) | ✅ |
| `match` as an expression | ⛔ |
| generic structs `struct Box<T>` | ✅ |
| `#[derive(Clone, Eq, Debug)]` | ✅ |
| field views `field Name : Bytes<N>` | ✅ |

## 6. Limitations and diagnostics

- constant array index out of bounds — `E0328`; constant division by zero —
  `E0329`; dynamic bounds are checked at runtime;
- `(*p).field` inference is supported (`examples/pointers.bplus`);
- `match` supports no string patterns and no ranges;
- `#[derive(Debug)]` does not support floating-point fields (`E0001`);
  `Clone` and `Eq` do;
- `E0324` — implicit big-endian/native integer conversion is forbidden;
- `E0325`–`E0327` — GPU resource layout checks.

## 7. See also

- [Types](types.md)
- [Arrays and slices](collections.md)
- [Control flow](control-flow.md)
- [Roadmap](../../ROADMAP.md)
- Examples: `examples/types_lite.bplus`, `examples/struct_literals.bplus`,
  `examples/mixed_structs.bplus`, `examples/view_structs.bplus`,
  `examples/stage7_derive.bplus`
