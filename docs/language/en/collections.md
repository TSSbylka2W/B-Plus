# Arrays and slices

> Status: ⚠️ partially implemented. Fixed-length arrays `[N]T` with scalar
> elements work end to end: literals, reads and writes by index. Slices
> `[]T` and bounds checks are not implemented yet.

## Syntax

Array type:

```b+
var xs: [3]i64
```

Without an initializer the array is zero-filled.

Array literal:

```b+
var xs: [3]i64 = [1, 2, 3]
```

If the type is omitted, it is inferred from the literal:

```b+
var xs = [1, 2, 3]
```

Indexing:

```b+
print_i64(xs[0])
xs[1] = 42
```

Complete example:

```b+
fn main() {
    var xs: [4]i64 = [3, 1, 4, 2]
    var total: i64 = 0
    for i in 0..4 {
        total += xs[i]
    }
    print_i64(total)
}
```

## What works

- the `[N]T` type in a variable annotation;
- array literals in a `var` declaration;
- array type inference from a literal;
- reads `xs[i]` in expressions;
- writes `xs[i] = v`;
- zero-fill when there is no initializer;
- indexing with an integer expression, including inside a loop.

## Limitations

- only fixed-length arrays; slices `[]T` are not supported;
- no bounds checks: out-of-range access reads or corrupts neighboring
  memory without a diagnostic;
- literals are only allowed in a `var` declaration, not in an expression;
- literal elements must be scalars; nested literals such as
  `[[1, 2], [3, 4]]` are not supported;
- arrays cannot be passed to functions, returned from functions, or stored
  in struct fields;
- no whole-array operations (copy, compare).

## See also

- [Types](types.md)
- [Control flow](control-flow.md)
- [Roadmap](../../ROADMAP.md)
- Example: `examples/arrays.b+`
