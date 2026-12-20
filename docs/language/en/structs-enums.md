# Structs and enums

> Status: ✅ implemented. Struct fields of any scalar, nested struct, array and
> reference type, struct literals, passing and returning structs by value,
> auto-deref through `&`/`&mut`, enum variants as integer constants, `match`,
> and the built-in `#[derive(Clone, Eq, Debug)]` traits work end to end.

## Structs

Declaration:

```bplus
struct Point {
    x: i64
    y: i64
}
```

Usage:

```bplus
fn main() {
    var p: Point
    p.x = 10
    p.y = 20
    print_i64(p.x + p.y)
}
```

A struct lives on the stack as a set of 8-byte slots; field `k` is at offset
`k * 8`. A declaration without an initializer is zero-filled.

Struct literal:

```bplus
var p = Point { x: 10, y: 20 }
```

Fields may be listed in any order; omitted fields are zero-filled:

```bplus
var q: Point = Point { y: 7, x: 3 }
```

If the type is omitted it is inferred from the literal. Literals are allowed
in a `var`/`let` declaration and are lowered to per-field assignments.

Structs may be generic: `struct Box<T> { value: T }`. Use `Box<i64>` in
annotations and `Box::<i64> { value: 7 }` for literals; monomorphization creates
a separate struct per type argument set. Example: `examples/generics.bplus`.

## View structs

A `view struct` is a typed view over memory owned by another value. Its field
layout matches a plain struct, but a view value cannot be stored, copied,
returned or passed by value:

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

Views are accessed only through `*View` pointers. Casting `(&mut owner) as
*View` creates a view rooted at exactly one owner (a variable, field or array
element). An active view freezes direct mutation of its source and rejects a
second view of the same root until the first is no longer used; reading the
source remains allowed. Violations are reported as `E0333`: local `View`
values, `View`/`*View` fields or globals, returning `*View`, a second view, and
writing the source while a view is active. Example: `examples/view_structs.bplus`.

### Field views and `Bytes<N>`

`field Name : Bytes<N> { field: type @ offset ... }` declares a fixed-size
zero-copy view struct of exactly `N` bytes with explicit field offsets. Layout
checking reports `E0323` when a field crosses the `Bytes<N>` bounds; the struct
has size `N` and alignment 1. Access it through `view Name` (equivalent to
`*Name`) from a rooted owner:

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
`BitPlane<N>` is a dense N-bit plane (`N` a multiple of 8; 8/16/32/64 bits map
to an unsigned integer of that size, 128/256 bits map to `u8x16`/`u8x32`) with
`+ - ^ & | ~ == !=`.

## Derived traits

Structs and enums can derive the built-in traits `Clone`, `Eq` and `Debug`:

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

The traits provide these methods:

| Trait | Method | Result |
|-------|--------|--------|
| `Clone` | `T.clone(x)` | independent copy of `x` |
| `Eq` | `T.eq(x, y)` | `bool`, equal field-by-field / variant-by-variant |
| `Debug` | `T.debug(x)` | formatted `string`, e.g. `Point { x: 3, y: 4 }` |

Derives are supported for both structs and enums, including generic types
after monomorphization and enum variants with positional fields
(`Shape.Circle(7)`). Supported field types are integers, `bool`, `string`,
floating-point types (`Clone` and `Eq` only), fixed arrays and other structs or
enums that derive the same trait. Generic code can use trait bounds such as
`fn show<T: Clone + Eq + Debug>(x: T)`. The generated traits and `impl`s are
ordinary B+ code, so `Type.method(value)` works from non-generic code and
`Trait.method(value)` works inside monomorphized generic functions.

Invalid derives are reported as `E0001`: an unknown trait name, a trait list
missing from `#[derive]` and the attribute on anything other than a struct or
enum; an unsupported field type (such as a raw pointer); a nested struct or
enum that does not derive the same trait; and `Debug` on a struct or enum with
a floating-point field.

Example: `examples/stage7_derive.bplus`.

## Enums

```bplus
enum Color {
    Red
    Yellow
    Green
}
```

Variants are integer constants: `Red` = 0, `Yellow` = 1, `Green` = 2.

```bplus
fn main() {
    var c: Color = Color.Green
    if c == Color.Green {
        print_i64(1)
    }
}
```

## Match

```bplus
fn score(c: Color) -> i64 {
    match c {
        Color.Red => { return 10 }
        Color.Green => { return 20 }
        _ => { return 0 }
    }
}
```

`match` is lowered to an `if`/`else if` chain over a temporary variable.
Integer patterns, enum variants, and `_`/`else` are supported.

## Current state

| Feature | Status |
|---------|--------|
| parse `struct` | ✅ |
| `view struct` and `*View` view pointers | ✅ |
| parse `enum` | ✅ |
| field access `p.x` (any field type) | ✅ |
| field write `p.x = v` | ✅ |
| struct literal | ✅ |
| nested structs, arrays and references in fields | ✅ |
| auto-deref `p.x`/`p[i]` for `&`/`&mut` | ✅ |
| pass and return structs by value | ✅ |
| enum variants as constants | ✅ |
| `match` over integers and enums | ✅ |
| `match` as an expression | ⛔ |
| generic structs (`struct Box<T>`) | ✅ |
| `#[derive(Clone, Eq, Debug)]` | ✅ |

## Limitations

- constant array index out of bounds (`E0328`) and constant division by zero
  (`E0329`) are rejected at compile time; dynamic bounds are still checked at
  runtime;
- `(*p).field` inference is supported (see `examples/pointers.bplus`);
- `match` supports no string patterns and no ranges;
- enum `match` exhaustiveness is enforced by the strict checker
  (`E0401`/`E0510`); integer patterns without `_` do not require a default arm;
- `#[derive(Debug)]` does not support floating-point fields yet (`E0001`);
  `Clone` and `Eq` do.

## See also

- [Types](types.md)
- [Arrays and slices](collections.md)
- [Control flow](control-flow.md)
- [Roadmap](../../ROADMAP.md)
- Example: `examples/view_structs.bplus`
- Example: `examples/types_lite.bplus`
- Example: `examples/struct_literals.bplus`
- Example: `examples/mixed_structs.bplus`
- Example: `examples/stage7_derive.bplus`
