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
| `read_i64()` | read a line from stdin and parse an integer (sign and digits up to the first non-digit; `0` on EOF or error) |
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
| `mem_alloc(size)` | allocate `size` bytes in the runtime heap; returns the address or `0` |
| `mem_free(ptr)` | release a block (no-op in the bump allocator, always `0`) |
| `mem_copy(dst, src, len)` | copy `len` bytes; returns bytes copied or `-1` |
| `mem_set(dst, value, len)` | fill `len` bytes with `value`; returns bytes filled or `-1` |
| `mem_read_u8(addr, offset)` | read a byte at `addr + offset` |
| `mem_write_u8(addr, offset, value)` | write a byte; returns `0` or `-1` |
| `mem_read_i64(addr, offset)` | read an `i64` (little-endian) |
| `mem_write_i64(addr, offset, value)` | write an `i64`; returns `0` or `-1` |
| `str_concat(a, b)` | concatenate two strings into a new string in the runtime heap |
| `i64_to_string(x)` | format an integer as a decimal string (in the runtime heap) |

Strings are NUL-terminated byte sequences. The empty string is written as
`""`; multiline strings start with `"""`.

File I/O uses NUL-terminated paths and buffers (for example `&mut buf[0]`).
The low-level `file_open`/`file_read`/`file_write`/`file_close` pair is
suitable for binary data, while `read_file`/`write_file`/`append_file` handle
text; `read_file` allocates its result in the runtime heap. See
`examples/file_io.b+`.

`mem_*` operate on raw addresses in the runtime heap (bump allocator):
`mem_alloc` returns a block, `mem_free` is kept for compatibility and does not
release memory, and negative offsets or lengths return `-1`. `str_concat` and
`i64_to_string` allocate their result in the same heap. See
`examples/memory_strings.b+`.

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

Dynamic C calls (Windows x64): `dll_open(name)` returns a DLL handle or `0`,
`dll_sym(handle, name)` returns a function address or `0`, and
`c_call(func, argv, argc)` calls a function with 0–6 integer or pointer
arguments (`argv` points to an `i64` array). The result is `i64` in `rax`.
On Linux and in the VM these functions return `-1` or a VM error.
Example: `examples/ffi.b+` (`MulDiv(6, 7, 2) == 21`).

Isolated threads (Windows x64): `thread_spawn(func, arg)` runs
`fn(arg: i64) -> i64` on a new thread and returns a handle (or `0` on
failure); `thread_join(handle)` waits and returns the result. Thread memory
is not shared with the caller. Example: `examples/threads.b+`.

Callbacks and atomics: `func_addr(fn)` returns the code address of a B+
function for passing to C (for example a `qsort` comparator,
`examples/callbacks.b+`). `atomic_load(addr)`, `atomic_store(addr, value)`,
`atomic_add(addr, value)` (returns the old value), `atomic_cas(addr,
expected, desired)` (returns the old value), and `atomic_fence()` operate on
an `i64` cell at an address on Windows and Linux x64 (`lock`/`mfence`).
Example: `examples/atomics.b+`.

## Generics

Functions and structs may declare type parameters; monomorphization creates a
separate function/struct per type argument set.

```b+
struct Box<T> {
    value: T
}

fn identity<T>(x: T) -> T {
    return x
}

fn main() {
    print_i64(identity::<i64>(42))
    let boxed: Box<i64> = Box::<i64> { value: 7 }
    print_i64(boxed.value)
}
```

Struct types in annotations use `Box<i64>` (no `::`), struct literals use
`Box::<i64> { ... }`, and function calls use `identity::<i64>(...)`. Multiple
parameters, nested generics (`Wrap<Wrap<i64>>`) and `sizeof(T)` are supported.
There are no trait bounds. Example: `examples/generics.b+`.

## defer

`defer { ... }` runs the block on every exit from the function, including early
`return`s; multiple `defer` blocks run in reverse order. Example:
`examples/defer.b+`.

## Inline tests

Top-level `test "name" { ... }` blocks (also from imported modules) are stripped
from normal builds; `bpc test <file.b+>` builds and runs them in order, printing
`test <name> ... ok`. The builtin `assert(condition)` exits with code 1 when the
condition is false, so a failing test makes `bpc test` fail. Example:
`examples/inline_tests.b+`.

## std

`std/vec.b+` provides a generic `Vec<T>` (`vec_new`, `vec_len`, `vec_get`,
`vec_set`, `vec_push`, `vec_pop`, `vec_clear`, `vec_free`) over
`mem_alloc`/`mem_copy`. `std/string.b+` provides string helpers (`str_empty`,
`str_append`, `str_equals`, `str_at`, `str_repeat`, `str_reverse`). Import them
with `import "../std/vec.b+"`. Strings can be explicitly cast to `i64` and back
(`s as i64`, `ptr as string`).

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
| generics | ✅ (no traits) |
| `defer` | ✅ |
| inline `test` and `bpc test` | ✅ |

## See also

- [Variables](variables.md)
- [Control flow](control-flow.md)
- [METAL](metal.md)
