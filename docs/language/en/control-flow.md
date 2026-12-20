# Control flow

## 1. `if` / `else if` / `else`

```text
if_stmt ::= "if" expr block ("else" "if" expr block)* ("else" block)?
block   ::= "{" stmt* "}"
```

The condition must have type `bool` (`E0313`); parentheses around it are
optional.

```bplus
if x > 10 {
    print("large\n")
} else if x > 5 {
    print("medium\n")
} else {
    print("small\n")
}
```

## 2. `while`

```text
while_stmt ::= "while" expr block
```

The condition is checked before each iteration.

```bplus
var i: i64 = 0
while i < 3 {
    print_i64(i)
    i = i + 1
}
```

## 3. `for`

Two forms:

```text
for_c ::= "for" ident "=" expr ";" expr ";" assign block
for_r ::= "for" ident "in" expr ".." expr block
```

```bplus
for i = 1; i <= 15; i = i + 1 {
    print_i64(i)
}

for i in 0..10 {
    print_i64(i)
}
```

The range `a..b` is half-open: `[a, b)`, the upper bound is excluded. The loop
variable is visible inside the body.

## 4. `break` and `continue`

```bplus
var i: i64 = 0
while i < 10 {
    i += 1
    if i == 2 { continue }
    if i == 5 { break }
    print_i64(i)
}
```

- `break` exits the nearest enclosing loop;
- `continue` jumps to the next iteration of the nearest loop;
- outside a loop — `E0312`;
- termination is checked by `bpc-strict`: `loop`/`while true` without a
  reachable `break` and recursion without a measure are `E0425`.

Nesting:

```bplus
for i in 0..3 {
    for j in 0..2 {
        print_i64(i * 10 + j)
    }
}
```

## 5. `match`

```text
match_stmt ::= "match" expr "{" (pattern "=>" block)* "}"
pattern    ::= int | enum_path | "_" | "else"
```

```bplus
match value {
    0 => { print_i64(100) }
    1 => { print_i64(200) }
    _ => { print_i64(0) }
}
```

Semantics: `match` is a statement (not an expression), lowered to an
`if`/`else if` chain over a temporary variable. Integer patterns, enum variants
and the `_`/`else` branch are supported; arms may contain `return`,
assignments and other statements.

Strict checks:

- enum exhaustiveness — `E0401`/`E0510` (integer patterns without `_` do not
  require a default arm);
- unreachable arm after a catch-all — `E0402`;
- duplicate pattern — `E0403`;
- arm type mismatch (for `when`) — `E0314`.

String patterns and ranges are not supported in `match`.

## 6. `when`

`when` is a flat conditional expression; the final `_` arm is mandatory:

```text
when_expr ::= "when" "{" (expr "=>" expr ",")+ "_" "=>" expr ","? "}"
```

```bplus
let label: i64 = when {
    x < 0 => -1,
    x == 0 => 0,
    _ => 1,
}
```

Invariants:

- conditions are tested in order; the first true arm is selected;
- all arms have the same type;
- omitting the trailing `_ => value` arm is `E0335`;
- the expression lowers to `if`/`else` and works on every backend.

## 7. Status

| Construct | Status |
|-----------|--------|
| `if` / `else if` / `else` | ✅ |
| `while` | ✅ |
| `for init; cond; update` | ✅ |
| `for x in a..b` | ✅ |
| `break` / `continue` | ✅ |
| `match` (statement) | ✅ |
| `when` (expression) | ✅ |

## 8. See also

- [Operators](operators.md)
- [Functions](functions.md)
- [Structs and enums](structs-enums.md)
