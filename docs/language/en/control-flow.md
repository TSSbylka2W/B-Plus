# Control flow

## if / else

```bplus
if x > 5 {
    print("big\n")
} else {
    print("small\n")
}
```

Parentheses around the condition are optional.

`else if` is supported:

```bplus
if x > 10 {
    print("large\n")
} else if x > 5 {
    print("medium\n")
} else {
    print("small\n")
}
```

## while

```bplus
var i: i64 = 0
while i < 3 {
    print_i64(i)
    i = i + 1
}
```

The condition is checked before each iteration.

## for

Classic three-part form:

```bplus
for i = 1; i <= 15; i = i + 1 {
    print_i64(i)
}
```

Range form:

```bplus
for i in 0..10 {
    print_i64(i)
}
```

The range `a..b` excludes the upper bound. The loop variable is available
inside the body.

## break and continue

```bplus
var i: i64 = 0
while i < 10 {
    i += 1
    if i == 2 { continue }
    if i == 5 { break }
    print_i64(i)
}
```

- `break` exits the nearest loop;
- `continue` jumps to the next iteration.

## Nesting

```bplus
for i in 0..3 {
    for j in 0..2 {
        print_i64(i * 10 + j)
    }
}
```

## match

```bplus
match value {
    0 => { print_i64(100) }
    1 => { print_i64(200) }
    _ => { print_i64(0) }
}
```

`match` is lowered to an `if`/`else if` chain. Integer patterns, enum
variants, and the `_`/`else` branch are supported. Arms may contain `return`,
assignments, and other statements. `match` is a statement, not an expression.

## when

`when` is a flat conditional expression; the final `_` arm is mandatory:

```bplus
let label: i64 = when {
    x < 0 => -1,
    x == 0 => 0,
    _ => 1,
}
```

Conditions are tested in order and every arm must have the same type. Omitting
the trailing `_ => value` arm produces diagnostic `E0335`. The expression
lowers to an `if`/`else` chain and works on every backend.

## Limitations

| Feature | Status |
|---------|--------|
| `if` / `else if` / `else` | ✅ |
| `while` | ✅ |
| `for init; cond; update` | ✅ |
| `for x in a..b` | ✅ |
| `break` / `continue` | ✅ |
| `match` (statement) | ✅ |
| `when` (expression) | ✅ |

## See also

- [Operators](operators.md)
- [Functions](functions.md)
