# Arrays and slices

> Status: ⛔ WIP. The syntax exists in the parse tree, but array lowering and
> indexing are not finished. Do not use arrays in working programs yet:
> the result may be wrong without an error.

## Planned syntax

Array type:

```b+
var xs: [3]i64
```

Array literal:

```b+
var xs: [3]i64 = [1, 2, 3]
```

Indexing:

```b+
print_i64(xs[0])
xs[1] = 42
```

Slice:

```b+
var part: []i64 = xs[1..3]
```

## Current state

- the parser accepts `[N]T` and `[]T`;
- AST and HIR contain indexing nodes and array/slice types;
- code generation and bounds checks are not implemented for `.b+` yet.

## Workaround

Use separate variables for a fixed set of values:

```b+
fn main() {
    var a: i64 = 1
    var b: i64 = 2
    var c: i64 = 3
    print_i64(a + b + c)
}
```

Use a loop for repeated computations:

```b+
fn main() {
    var sum: i64 = 0
    for i in 0..4 {
        sum += i
    }
    print_i64(sum)
}
```

## Implementation plan

1. lower array literals to HIR;
2. indexing and assignment by index;
3. bounds checks with diagnostics;
4. slices as pointer plus length;
5. E2E examples for arrays and slices.

## See also

- [Types](types.md)
- [Control flow](control-flow.md)
- [Roadmap](../ROADMAP.md)
