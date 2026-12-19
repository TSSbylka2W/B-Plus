# Arrays and slices

> Status: ✅ basic support. Fixed-length arrays `[N]T` and slices `[]T`
> work end to end: literals, reads and writes by index, bounds checks,
> `len`, passing to functions and returning from functions.

## Syntax

Array type:

```bplus
var xs: [3]i64
```

Without an initializer the array is zero-filled.

Array literal:

```bplus
var xs: [3]i64 = [1, 2, 3]
```

If the type is omitted, it is inferred from the literal:

```bplus
var xs = [1, 2, 3]
```

Indexing:

```bplus
print_i64(xs[0])
xs[1] = 42
```

Slice type and implicit `[N]T` to `[]T` coercion:

```bplus
var xs: [3]i64 = [1, 2, 3]
var s: []i64 = xs
print_i64(len(xs))
print_i64(len(s))
```

A slice is a `(pointer, length)` pair pointing at the original array:
writing through a slice mutates the array. Slices can be passed to
functions:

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

## What works

- the `[N]T` type and the slice type `[]T` in variable, parameter and
  return annotations;
- array literals in a `var` declaration; the literal fills the array;
- array type inference from a literal;
- reads `xs[i]` and writes `xs[i] = v` for arrays and slices;
- implicit coercion from `[N]T` to `[]T` (in `var`, arguments, returns);
- zero-fill when there is no initializer;
- indexing with an integer expression, including inside a loop;
- bounds checks: for `[N]T` — `0 <= i < N`, for slices — against the
  actual length; otherwise the program prints
  `panic: index out of bounds` and exits with code `134`;
- the `len` builtin for arrays and slices: for `[N]T` it folds to the
  constant `N`, for `[]T` it reads the length word from the slice.

## Limitations

- only one-dimensional arrays and slices with scalar elements are
  supported; nested literals such as `[[1, 2], [3, 4]]` are not;
- no range slicing (`xs[1..3]`) and no resizing;
- no lifetime checking: a slice returned from a function over a local
  array will dangle;
- literals are only allowed in a `var` declaration, not in an expression;
- collections cannot be stored in struct fields;
- no array or slice comparison;
- slice bounds checks are dynamic.

## See also

- [Types](types.md)
- [Control flow](control-flow.md)
- [Roadmap](../../ROADMAP.md)
- Examples: `examples/arrays.bplus`, `examples/slices.bplus`
