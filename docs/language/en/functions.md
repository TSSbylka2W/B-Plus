# Functions

## Declaration

```b+
fn <name>(<param>: <type>, ...) -> <type> {
    <body>
}
```

If the function returns nothing, the result type may be omitted:

```b+
fn main() {
    print("Hello, B+\n")
}
```

## Parameters and return

```b+
fn add(a: i64, b: i64) -> i64 {
    return a + b
}

fn main() {
    print_i64(add(3, 4))
}
```

A function with a declared result type must contain `return`. Implicit
return of the last expression is not supported in the current version.

## Recursion

```b+
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
```

## Calls

```b+
fib(10)
add(3, 4)
print_i64(42)
```

Runtime builtins:

| Function | Purpose |
|----------|---------|
| `print("...")` | print a string |
| `print_i64(x)` | print an integer |
| `print_bool(x)` | print `true` or `false` |
| `len(x)` | length of an array or slice |
| `strlen(s)` | length of a NUL-terminated string |
| `strcmp(a, b)` | lexicographic string comparison: `-1`, `0`, or `1` |
| `abs_i64(x)` | absolute value of an integer |
| `min_i64(a, b)` | minimum of two integers |
| `max_i64(a, b)` | maximum of two integers |

Strings are NUL-terminated byte sequences. The empty string is written as
`""`; multiline strings start with `"""`.

## Extern functions

```b+
extern fn print_i64(x: i64);
extern fn read_i64() i64;
extern fn bplus_malloc(size: i64) i64;
extern fn bplus_free(ptr: i64);
extern fn bplus_exit(code: i64);
```

`extern fn` declares a function implemented by the runtime or another
library.

## Entry point

```b+
entry main {
    print("Starting...\n")
}
```

`entry` runs once at startup. For a DLL use `export entry <Name> { ... }`.

## Limitations

| Feature | Status |
|---------|--------|
| `fn`, parameters, `return` | ✅ |
| recursion | ✅ |
| `extern fn` | ✅ |
| builtins `print` / `print_i64` | ✅ |
| implicit return | ⛔ |
| closures | ⛔ |
| generics | ⛔ |

## See also

- [Variables](variables.md)
- [Control flow](control-flow.md)
- [METAL](metal.md)
