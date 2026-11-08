# Structs and enums

> Status: ⛔ WIP. Declarations parse, but field access and enum variants in
> expressions are not lowered yet. Do not use them in working programs:
> the result may be wrong without an error.

## Structs

```b+
struct Point {
    x: i64
    y: i64
}
```

Single line:

```b+
struct Point { x: i64, y: i64 }
```

Planned usage:

```b+
var p: Point
p.x = 10
p.y = 20
print_i64(p.x)
```

Struct literal:

```b+
var p = Point { x: 10, y: 20 }
```

## Enums

```b+
enum Color {
    Red
    Yellow
    Green
}
```

Variants are intended to be named constants. In the current version, using
`Red` in an expression produces `undefined variable`.

## Current state

| Feature | Status |
|---------|--------|
| parse `struct` | ✅ |
| parse `enum` | ✅ |
| field access `p.x` | ⛔ |
| struct literal | ⛔ |
| enum variant in an expression | ⛔ |

## Workaround

Use separate variables instead of a struct:

```b+
fn main() {
    var px: i64 = 10
    var py: i64 = 20
    print_i64(px + py)
}
```

Use integer constants instead of an enum:

```b+
fn main() {
    var color: i64 = 1
    if color == 1 {
        print("green\n")
    }
}
```

## Implementation plan

1. lower field access and struct literals;
2. stack layout and passing structs by value;
3. enum variants as integer constants;
4. `match` over enums;
5. E2E examples.

## See also

- [Types](types.md)
- [Arrays and slices](collections.md)
- [Roadmap](../ROADMAP.md)
