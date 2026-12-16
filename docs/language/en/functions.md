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
| `file_open(path, mode)` | open a file: `mode` 0 — read, 1 — write (create/truncate), 2 — append; returns `fd` or `-1` |
| `file_read(fd, buf, len)` | read up to `len` bytes into a buffer; returns bytes read or `-1` |
| `file_write(fd, buf, len)` | write `len` bytes from a buffer; returns bytes written or `-1` |
| `file_close(fd)` | close a descriptor (`0` or `-1`) |
| `file_size(path)` | file size in bytes or `-1` |
| `file_exists(path)` | whether the file exists (`bool`) |
| `file_remove(path)` | remove a file (`0` or `-1`) |
| `read_file(path)` | read the whole file into a string (empty string on error) |
| `write_file(path, text)` | overwrite a file with text; returns bytes written or `-1` |
| `append_file(path, text)` | append text to a file; returns bytes written or `-1` |

Strings are NUL-terminated byte sequences. The empty string is written as
`""`; multiline strings start with `"""`.

File I/O uses NUL-terminated paths and buffers (for example `&mut buf[0]`).
The low-level `file_open`/`file_read`/`file_write`/`file_close` pair is
suitable for binary data, while `read_file`/`write_file`/`append_file` handle
text; `read_file` allocates its result in the runtime heap. See
`examples/file_io.b+`.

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
