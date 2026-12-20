# Arrays and slices

## 1. Types and syntax

```text
array_type ::= "[" expr "]" type          -- [N]T, N is a constant
slice_type ::= "[" "]" type               -- []T
literal    ::= "[" expr ("," expr)* "]"
index      ::= place "[" expr "]"
```

| Type | Representation | Bounds |
|------|----------------|--------|
| `[N]T` | `N` contiguous `T` elements | static `0 ≤ i < N` |
| `[]T` | pair `(ptr : *T, len : i64)` | dynamic `0 ≤ i < len` |

```bplus
var xs: [3]i64              -- no initializer: zero-filled
var ys: [3]i64 = [1, 2, 3]
var zs = [1, 2, 3]          -- inferred: [3]i64
print_i64(ys[0])
ys[1] = 42
```

A literal is allowed only in a `var`/`let` declaration and fills the whole
array; nested literals (`[[1, 2], [3, 4]]`) are not supported.

## 2. Slices and coercion

`[N]T` coerces implicitly to `[]T` (in `var`, arguments and `return`):

```bplus
var xs: [3]i64 = [1, 2, 3]
var s: []i64 = xs
print_i64(len(xs))
print_i64(len(s))
```

A slice points at the original array: writing through the slice mutates the
array.

```bplus
fn sum(values: []i64) -> i64 {
    var total: i64 = 0
    var i: i64 = 0
    while i < len(values) {
        total += values[i]
        i += 1
    }
    return total
}
```

## 3. Invariants

- **Bounds.** For `[N]T`: `0 ≤ i < N`; for `[]T`: `0 ≤ i < len`. A runtime
  violation prints `panic: index out of bounds` and exits with code `134`. The
  strict checker proves bounds statically (`E0411`); a proven index removes
  the MIR `BoundsCheck`.
- **`len`.** Folds to the constant `N` for `[N]T`; reads the length word for
  `[]T`.
- **Initialization.** An array without an initializer is zero-filled;
  aggregates are zeroed on function entry.
- **Indexing.** The index is an integer expression (`E0309`); indexing a
  non-array/non-slice is `E0308`.
- **Constant errors.** A constant out-of-bounds index is `E0328`.

## 4. Status

| Feature | Status |
|---------|--------|
| `[N]T`, `[]T` in variable, parameter and return annotations | ✅ |
| array literal in `var`, type inference from literal | ✅ |
| read/write `xs[i]` | ✅ |
| coercion `[N]T → []T` | ✅ |
| zero-fill without initializer | ✅ |
| bounds check and panic `134` | ✅ |
| `len` for arrays and slices | ✅ |

## 5. Limitations

- only one-dimensional arrays and slices with scalar elements; nested literals
  are not supported;
- no range slicing (`xs[1..3]`) and no resizing;
- no lifetime checking: a slice returned from a function over a local array
  dangles;
- a literal is allowed only in a `var` declaration, not in an arbitrary
  expression;
- collections cannot be stored in struct fields;
- no array or slice comparison;
- slice bounds are checked dynamically unless proven.

## 6. See also

- [Types](types.md)
- [Control flow](control-flow.md)
- [Roadmap](../../ROADMAP.md)
- Examples: `examples/arrays.bplus`, `examples/slices.bplus`
