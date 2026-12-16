# Structs and enums

> Status: ⚠️ partially implemented. Struct fields with `i64` elements, struct
> literals, enum variants as integer constants, and `match` work end to end.
> Nested fields and structs with non-`i64` fields are not supported.

## Structs

Declaration:

```b+
struct Point {
    x: i64
    y: i64
}
```

Usage:

```b+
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

```b+
var p = Point { x: 10, y: 20 }
```

Fields may be listed in any order; omitted fields are zero-filled:

```b+
var q: Point = Point { y: 7, x: 3 }
```

If the type is omitted it is inferred from the literal. Literals are allowed
in a `var`/`let` declaration and are lowered to per-field assignments.

Structs may be generic: `struct Box<T> { value: T }`. Use `Box<i64>` in
annotations and `Box::<i64> { value: 7 }` for literals; monomorphization creates
a separate struct per type argument set. Example: `examples/generics.b+`.

## Enums

```b+
enum Color {
    Red
    Yellow
    Green
}
```

Variants are integer constants: `Red` = 0, `Yellow` = 1, `Green` = 2.

```b+
fn main() {
    var c: Color = Color.Green
    if c == Color.Green {
        print_i64(1)
    }
}
```

## Match

```b+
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
| parse `enum` | ✅ |
| field access `p.x` (fields `i64`) | ✅ |
| field write `p.x = v` | ✅ |
| struct literal | ✅ |
| nested structs and fields | ⛔ |
| enum variants as constants | ✅ |
| `match` over integers and enums | ✅ |
| `match` as an expression | ⛔ |

## Limitations

- struct fields are assumed to be 8 bytes; `i32`, `u8`, `f64` and other
  field types are not accounted for;
- structs cannot be passed to functions or returned from functions;
- `match` supports no string patterns and no ranges;
- `match` is not checked for exhaustiveness: if no pattern matches and there
  is no `_`, execution simply continues.

## See also

- [Types](types.md)
- [Arrays and slices](collections.md)
- [Control flow](control-flow.md)
- [Roadmap](../../ROADMAP.md)
- Example: `examples/types_lite.b+`
- Example: `examples/struct_literals.b+`
