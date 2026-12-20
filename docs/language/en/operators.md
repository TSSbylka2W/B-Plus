# Operators

## 1. Arithmetic

| Operator | Semantics |
|----------|-----------|
| `+` | addition |
| `-` | subtraction |
| `*` | multiplication |
| `/` | integer division; the divisor is proven by the strict checker (`E0412`) |
| `%` | remainder; rejected on floats (`E0302`) |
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

## 2. Comparisons and logic

| Operator | Result |
|----------|--------|
| `==`, `!=` | `bool` |
| `<`, `<=`, `>`, `>=` | `bool` |
| `&&` | logical AND, short-circuit |
| `\|\|` | logical OR, short-circuit |

```bplus
if a > b && b != 0 {
    print("ok\n")
}
```

`&&` and `||` evaluate the right operand only when needed (separate BIR blocks
and phi nodes).

## 3. Pipeline `~>`

| Form | Equivalent |
|------|------------|
| `x ~> f` | `f(x)` |
| `x ~> f(a, b)` | `f(x, a, b)` |

Left-associative with precedence below `||`. The left operand becomes the
first call argument; the right operand is a function name or call.

```bplus
let a: i64 = 5 ~> double ~> add(3)
let b: i64 = 5 ~> add(3) ~> double
```

## 4. Compound assignment

| Form | Equivalent |
|------|------------|
| `x += y` | `x = x + y` |
| `x -= y` | `x = x - y` |
| `x *= y` | `x = x * y` |
| `x /= y` | `x = x / y` |
| `x %= y` | `x = x % y` |

## 5. Precedence

High to low:

| Level | Operators | Associativity |
|-------|-----------|---------------|
| 1 | unary `-` | prefix |
| 2 | `*`, `/`, `%` | left |
| 3 | `+`, `-` | left |
| 4 | `==`, `!=`, `<`, `<=`, `>`, `>=` | left |
| 5 | `&&` | left |
| 6 | `\|\|` | left |
| 7 | `~>` | left |

Parentheses override precedence:

```bplus
var r: i64 = (2 + 3) * 4
```

Cast precedence is special: `&mut x as *i64` parses as `&mut (x as *i64)`;
write `(&mut x) as *i64` for a pointer.

## 6. Limitations

- string concatenation with `+` is not supported (use `str_concat`);
- there is no operator overloading;
- parenthesize complex expressions.

## 7. See also

- [Types](types.md)
- [Control flow](control-flow.md)
- [Functions](functions.md)
