# Operators

## Arithmetic

| Operator | Meaning |
|----------|---------|
| `+` | addition |
| `-` | subtraction |
| `*` | multiplication |
| `/` | integer division |
| `%` | remainder |
| `-x` | unary minus |

```bplus
fn main() {
    var a: i64 = 7
    var b: i64 = 3
    print_i64(a + b)
    print_i64(a - b)
    print_i64(a * b)
    print_i64(a / b)
    print_i64(a % b)
}
```

## Comparisons

| Operator | Meaning |
|----------|---------|
| `==` | equal |
| `!=` | not equal |
| `>` | greater |
| `<` | less |
| `>=` | greater or equal |
| `<=` | less or equal |

A comparison produces `bool`.

## Logical

| Operator | Meaning |
|----------|---------|
| `&&` | logical AND |
| `\|\|` | logical OR |

```bplus
if a > b && b != 0 {
    print("ok\n")
}
```

## Pipeline

| Operator | Equivalent |
|----------|------------|
| `x ~> f` | `f(x)` |
| `x ~> f(a, b)` | `f(x, a, b)` |

Left-associative with precedence below `\|\|`. The left operand becomes the
first argument of the call; the right operand is a function name or call.

```bplus
let a: i64 = 5 ~> double ~> add(3)
let b: i64 = 5 ~> add(3) ~> double
```

## Compound assignment

| Operator | Equivalent |
|----------|------------|
| `x += y` | `x = x + y` |
| `x -= y` | `x = x - y` |
| `x *= y` | `x = x * y` |
| `x /= y` | `x = x / y` |
| `x %= y` | `x = x % y` |

## Precedence

High to low:

1. unary `-`;
2. `*`, `/`, `%`;
3. `+`, `-`;
4. `==`, `!=`, `<`, `<=`, `>`, `>=`;
5. `&&`;
6. `\|\|`;
7. `~>` (left-associative).

Parentheses override precedence:

```bplus
var r: i64 = (2 + 3) * 4
```

## Limitations

- string concatenation with `+` is not supported (WIP);
- there is no operator overloading;
- use parentheses in complex expressions.

## See also

- [Types](types.md)
- [Control flow](control-flow.md)
- [Functions](functions.md)
