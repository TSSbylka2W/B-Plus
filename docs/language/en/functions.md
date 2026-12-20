# Functions

## Declaration

```bplus
fn <name>(<param>: <type>, ...) -> <type> {
    <body>
}
```

If the function returns nothing, the result type may be omitted:

```bplus
fn main() {
    print("Hello, B+\n")
}
```

## Parameters and return

```bplus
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

```bplus
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
```

Recursion without a termination proof is rejected (`E0425`). Besides `#[total]`
with `decreases(...)`, an explicit depth budget is given by `#[depth(N)]`
(`1 <= N <= 4096`), for example `#[depth(64)] fn walk(n: i64)`. A missing or
invalid `#[depth]` argument also reports `E0425`.

## Calls

```bplus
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
`examples/file_io.bplus`.

`mem_*` operate on raw addresses in the runtime heap (bump allocator):
`mem_alloc` returns a block, `mem_free` is kept for compatibility and does not
release memory, and negative offsets or lengths return `-1`. `str_concat` and
`i64_to_string` allocate their result in the same heap. See
`examples/memory_strings.bplus`.

## Extern functions

```bplus
extern fn print_i64(x: i64);
extern fn read_i64() i64;
extern fn bplus_malloc(size: i64) i64;
extern fn bplus_free(ptr: i64);
extern fn bplus_exit(code: i64);
```

`extern fn` declares a function implemented by the runtime or another
library.

Dynamic C calls (`dll_open`, `dll_sym`, `c_call`) are completely forbidden in
B+ code: any reference to these builtins is rejected by the strict checker with
`E0450`. OS and hardware interaction goes through checked syscalls and built-in
drivers (network, files, `io_uring`, METAL).

Isolated threads (Windows x64 and Linux x64): `thread_spawn(func, arg)` runs
`fn(arg: i64) -> i64` on a new thread and returns a handle (or `0` on
failure); `thread_join(handle)` waits and returns the result. Windows uses
`CreateThread`, Linux uses `clone`/`wait4`. Thread memory is not shared with
the caller. Example: `examples/threads.bplus`.

Atomics: `func_addr(fn)` returns the address of a B+ function inside the
process (passing it to C is blocked by the FFI ban `E0450`).
`atomic_load(addr)`, `atomic_store(addr, value)`,
`atomic_add(addr, value)` (returns the old value), `atomic_cas(addr,
expected, desired)` (returns the old value), and `atomic_fence()` operate on
an `i64` cell at an address on Windows and Linux x64 (`lock`/`mfence`).
Example: `examples/atomics.bplus`.

## Generics

Functions and structs may declare type parameters; monomorphization creates a
separate function/struct per type argument set.

```bplus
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
See `examples/generics.bplus`.

Trait bounds are written inline on function type parameters:

```bplus
pure trait Score {
    fn score(x: Self) -> i64;
}

struct Pair {
    a: i64,
    b: i64
}

impl Score for i64 {
    fn score(x: i64) -> i64 { return x + 1 }
}

fn apply<T: Score>(x: T) -> i64 {
    return Score.score(x)
}
```

Multiple bounds use `+` (`fn f<T: Add + Scale>(...)`). Trait method signatures
may use `Self` for the implementing type. Every concrete type argument must
implement all its bounds; otherwise the frontend reports `E0443`. See
`examples/trait_bounds.bplus`.

Const generic parameters use `const N: i64` or `const N: u64` and can be mixed
with type parameters:

```bplus
struct Buf<const N: i64> {
    data: [N]i64
}

fn count<const N: i64>() -> i64 {
    return N
}

fn main() {
    let b: Buf<3> = Buf::<3> { data: [1, 2, 3] }
    print_i64(count::<5>() + b.data[0])
}
```

Const parameters may appear in array lengths (`[N]i64`, `[N + 1]i64`,
`[N - 1]i64`) and expressions. Simple arithmetic `N + C` / `N - C` is evaluated
during monomorphization in array lengths and static-range bounds. Integer
arguments are required for const params, type arguments for type params. See
`examples/const_generics.bplus` and `examples/stage4_const_arith.bplus`.

## Closures

Closures `|x: i64| x + 1`, `|| 7`, and block bodies `|x: i64| -> i64 { ... }`
are lowered to ordinary stack functions and have the type `fn(T) -> U`. They do
not allocate and capture no environment; referencing an outer local is rejected
by the resolver instead of silently allocating a closure object. Closure frames
obey the same stack budget as functions (`E0426`), and non-capturing function
values can be passed to `thread_spawn`. See `examples/closures.bplus`.

Capturing closures use `move` and copy the captured locals into the closure
when it is created:

```bplus
fn apply(f: fn(i64) -> i64, x: i64) -> i64 {
    return f(x)
}

fn main() {
    var offset: i64 = 10
    let add = move |x: i64| x + offset
    offset = 100
    print_i64(add(5))
    print_i64(apply(add, 7))
}
```

The first call prints `15` because changing `offset` later does not affect the
snapshot. Captured variables become extra parameters of a lifted stack
function, so there is no heap allocation or closure object. A capturing
closure can be bound with `let` and called directly (including through an alias
bound with `let`), called immediately, or passed to a non-generic
user-defined function, which is specialized for the closed-over values.
Capturing closures cannot escape (for example returned or stored in an
aggregate), be passed to generic functions or builtins, or be used as a value
other than a direct call or supported argument; those cases report `E0001`.
Non-`move` closures remain non-capturing. See `examples/stage7_closures.bplus`.

## Static ranges, symbolic bounds, and total contracts

Integer types may carry a static range suffix `base[lo..hi]` with an exclusive
upper bound, for example `i64[0..100]` (values `0` through `99`). Integer bases
`i8` through `i64` and `u8` through `u64` are supported; bounds may be signed or
written in decimal, hex, binary, or octal. A bound may also name a const generic
parameter (optionally signed) or a simple `N + C` / `N - C` expression, so
signatures can tie an index to a buffer size (for example `i64[0..N - 1]` or
`i64[1..N]`). Symbolic bounds are substituted during monomorphization before
strict analysis. The range is erased to its base integer at runtime, while the
strict checker keeps interval metadata.

```bplus
struct Buf<const N: i64> {
    data: [N]i64
}

#[total]
fn at<const N: i64>(buf: Buf<N>, idx: i64[0..N]) -> i64 {
    return buf.data[idx]
}

total trait Bounded {
    fn add(x: i64[0..100], y: i64[0..100]) -> i64[0..200];
}

impl Bounded for i64 {
    fn add(x: i64[0..100], y: i64[0..100]) -> i64[0..200] {
        let sum: i64[0..200] = x + y;
        return sum
    }
}
```

The strict checker proves each index interval lies within `[0, length)` of its
array or slice. Proven indices carry a flag through HIR, BIR, and MIR, and the
runtime `BoundsCheck` is omitted. In `#[total]` functions an unproven index is
rejected with `E0448`; ordinary functions keep `E0411`. Ordinary `i64` values are
narrowed by path-sensitive guards such as `if idx >= 0 && idx < N { ... }` and
by `for i in 0..N { ... }`. In total functions `/` and `%` additionally require a
provably non-zero divisor, for example `i64[1..100]` or `i64[-50..-1]`; otherwise
`E0449` is reported (non-total functions keep `E0412`). See
`examples/static_ranges.bplus` and `examples/stage3_ranges.bplus`.

For bitwise operations, strict interval analysis tracks non-negative constant
masks: `x & mask` lies in `[0, mask]`, `x | y` and `x ^ y` stay within the
covering bitmask for non-negative operands, and shifts account for the shift
range. A guard such as `(x & mask) < K` narrows `x` itself when the mask covers
every bit of its known range. For example, `buf[flags & 7]` proves the bound for
`[8]i64`, and `if (x & 63) < 8` narrows `x: i64[0..64]` to `0..8`.

An invalid range is reported by the parser as `E0444`, and an invalid resolved
symbolic range by monomorphization as `E0444` (`E0001` for an unknown const
parameter). In the strict checker, values assigned, passed, or returned must fit
the declared range, otherwise `E0445` is reported. Implementations of `total`
traits, and functions marked `#[total]`, must prove that arithmetic cannot
overflow; failures report `E0446`. A total function may only call other functions
marked `#[total]` (`E0447`). Runtime/typecheck compatibility uses the base
integer, so a range value can be used where the plain base type is expected.

## MIR optimizer (Stage 5)

Declared parameter ranges are carried from signatures through HIR and BIR into
MIR and seed branch-sensitive range analysis. Proven nonnegative dividends turn
`x / 2^k` and `x % 2^k` into shifts and masks, branches with a proven outcome
are folded, `Offset`/`Index` chains are simplified, and loads from distinct stack
slots or globals are not treated as aliases. Small functions and non-capturing
closures are inlined at direct call sites. The backend uses proven nonnegativity
of offsets to omit the negative-offset branch in inline `mem_read_*` /
`mem_write_*` builtins while keeping the error path for unproven offsets. See
`examples/stage5_optimizer.bplus`.

## Hybrid LLVM backend (Stage 6)

After the MIR pipeline (Stages 1–5), a program can be exported to annotated
LLVM IR and built with the system `clang`:

```text
bpc run <file.bplus> --backend=native|llvm [-o <output>] [--release]
bpc emit-llvm <file.bplus> [-o <output.ll>]
```

- `--backend=native` (default) — the stock native x64 backend after MIR
  optimizations.
- `--backend=llvm` — the hybrid path `MIR -> LLVM IR -> clang -O3 -march=native`.
  It requires `clang` on `PATH` and reports a clear diagnostic when it is
  missing. Only the host target is supported. The IR carries
  `nounwind willreturn` and `range(...)` for `#[total]` functions and static
  ranges, `noalias` for borrowed buffers and `mem_alloc` results, `nsw`/`nuw`
  for proven arithmetic, `!range` metadata on loads and direct calls, and
  `!alias.scope`/`!noalias` for stack slots; proven `BoundsCheck` instructions
  and nonnegative `mem_read_*`/`mem_write_*` offsets are not emitted, and
  impossible branches are folded away.
- `#[secret]` functions, their callers (secretness propagates upward through the
  call graph), and the `mem_mark_secret`, `mem_free_secret`, `mem_const_eq`
  runtime builtins carry the LLVM `optnone` attribute (with `nounwind
  willreturn noinline`) so the optimizer cannot spread secret data; MIR skips
  inlining and optimization for these functions.
- `--release` — selects `--backend=llvm` automatically when `clang` is
  available and otherwise stays on the Stage 5 native backend.
- `bpc emit-llvm` — prints the `.ll` to stdout or writes it to `-o` without
  invoking `clang`; useful for auditing annotations and for tests in
  environments without LLVM.

See `examples/stage6_llvm_hybrid.bplus`.

## defer

`defer { ... }` runs the block on every exit from the function, including early
`return`s; multiple `defer` blocks run in reverse order. Example:
`examples/defer.bplus`.

## Inline tests

Top-level `test "name" { ... }` blocks (also from imported modules) are stripped
from normal builds; `bpc test <file.bplus>` builds and runs them in order, printing
`test <name> ... ok`. The builtin `assert(condition)` exits with code 1 when the
condition is false, so a failing test makes `bpc test` fail. Example:
`examples/inline_tests.bplus`.

## Stack budget and bare metal

`#[stack_limit(N)]` overrides a function's stack frame budget (`1 <= N <= 65536`
bytes), for example `#[stack_limit(8192)]` on an interrupt handler. The strict
checker rejects out-of-range or duplicate attributes with `E0452`; exceeding the
frame budget reports `E0426`.

## Network safety and hot paths

`#[heap_budget(N)]` bounds a function's allocations (`E0462`), `#[pin_core(N)]`
(`0 <= N <= 63`) pins the thread to a core, and `#[hot_path]` additionally
requires `no_alloc`, a frame no larger than 4096 bytes and `pin_core(0)`
(`E0466`). Network data stays tainted until `sanitize_string`/`sanitize_i64` or
`taint_slice_checked(buf, offset, len, recv_len)` (`E0460`); secrets cannot reach
network sinks (`E0461`) or drive branches/comparisons without
`secret_eq_ct`/`mem_eq_secret`/`constant_time_equal` (`E0434`, `E0464`); and
`nonce_consume(ptr, len)` consumes a `csprng_fill` buffer exactly once (`E0465`).
Local endpoints require `NetLocal` (`E0463`). SIMD pattern search and checksums
use `mem_find_pattern`/`mem_checksum32`, deadlines use `monotonic_ms`, and
`raw_net_*`, `af_xdp_*` and `rio_*` require `NetRaw` and return `-1` on
unsupported platforms. Helpers live in `std/net.bplus`, `std/raw_net.bplus` and
`std/packet.bplus`; see `examples/net_helpers.bplus`.

Privileged x86-64 instructions are available through `asm!("...")` and as
built-in functions: `cli`, `sti`, `hlt`, `iretq`, `inb(port)`,
`outb(port, value)`, `lgdt(addr)`, `lidt(addr)`, `read_cr0/3/4()`,
`write_cr0/3/4(value)`. Typed MMIO uses `mmio_read_u8/u16/u32/u64(addr)` and
`mmio_write_u8/u16/u32/u64(addr, value)`; `std/mmio.bplus` adds
`MmioU8`/`U16`/`U32`/`U64` wrappers (`mmio_u*_new`, `mmio_u*_valid`,
`mmio_u*_read`, `mmio_u*_write`) with address, alignment and value-range
checks.

`bpc run <file> --freestanding` (`--target x86_64-none`) builds a standalone
image with no syscalls or imports: `_start`/`--entry <name>` (default
`__bpc_main`/`main`), `--base <addr>` for the load address, and `--flat` for a
flat binary instead of ELF64. Syscall-backed builtins (`print*`, files,
network, `read_i64`, `mem_alloc`, strings, etc.) are rejected in this mode; see
`examples/freestanding_kernel.bplus`.

## std

`std/vec.bplus` provides a generic `Vec<T>` (`vec_new`, `vec_len`, `vec_get`,
`vec_set`, `vec_push`, `vec_pop`, `vec_clear`, `vec_free`) over
`mem_alloc`/`mem_copy`. `std/string.bplus` provides string helpers (`str_empty`,
`str_append`, `str_equals`, `str_at`, `str_repeat`, `str_reverse`).
`std/arena.bplus` provides a generic `Arena<T>` with `Handle<T>` and generation
checks (`arena_new`, `arena_alloc`, `handle_new`, `arena_get`, `arena_get_or`,
`arena_is_valid`, `arena_remove`, `arena_len`, `arena_free`): a removed or stale
handle never reads a reused slot. Import them with `import "../std/vec.bplus"`. Strings can be explicitly cast to `i64` and back
(`s as i64`, `ptr as string`).

## Entry point

```bplus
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
| closures (non-capturing) | ✅ |
| capturing `move` closures | ✅ (stack snapshots, direct/specialized calls) |
| generics | ✅ (traits, bounds, const generics) |
| `defer` | ✅ |
| inline `test` and `bpc test` | ✅ |

## See also

- [Variables](variables.md)
- [Control flow](control-flow.md)
- [METAL](metal.md)

## Async and comptime

B+ uses one I/O runtime for synchronous and asynchronous code. `async fn` marks a
function as awaitable, and `await expr` (prefix) or `expr.await` (postfix) waits
for its result. Both forms compile to the same checked native calls: socket
timeouts, result checks and `Net`/`Fs`/`Global` capabilities apply equally.

`comptime fn` declares a pure integer function whose calls are evaluated at
compile time whenever all arguments are integer constants (loops, branches,
local variables and calls between comptime functions are supported). Calls with
non-constant arguments remain ordinary runtime calls; recursion still follows
the termination rules. `sizeof`/`alignof` provide compile-time layout reflection.
See `examples/async_io.bplus` and `examples/comptime.bplus`.
