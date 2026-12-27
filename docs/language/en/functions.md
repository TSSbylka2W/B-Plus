# Functions

## 1. Declaration and calls

```text
fn_decl ::= ("async" | "comptime" | "pure" | "total")* "fn" ident ("<" params ">")?
            "(" (param ("," param)*)? ")" ("->" type)? block
param   ::= ident ":" type
call    ::= ident ("::" "<" type_args ">")? "(" args ")"
```

```bplus
fn add(a: i64, b: i64) -> i64 {
    return a + b
}

fn main() {
    print_i64(add(3, 4))
}
```

- `return expr` ends the function and returns a value;
- a function with a declared result type must return on every path (`E0406`);
  a type mismatch is `E0307`;
- implicit return of the last expression is not supported;
- the result type may be omitted only for a function with no result (`void`);
- the argument count is checked (`E0305`), argument types are `E0306`,
  callability is `E0304`.

## 2. Recursion and termination

```bplus
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
```

Recursion without a termination proof is rejected (`E0425`). Two ways to admit
it:

- `#[total]` with a `decreases(...)` measure (also inferred automatically for
  counted loops; recursive `#[total]` functions need an explicit measure);
- an explicit depth limit `#[depth(N)]`, `1 ≤ N ≤ 4096`, e.g.
  `#[depth(64)] fn walk(n: i64) -> i64`.

A missing or invalid `#[depth]` argument is `E0425`. A `loop`/`while true`
without a reachable `break` is also rejected with `E0425`.

## 3. Builtin functions

| Function | Semantics |
|----------|-----------|
| `print("...")` | print a string |
| `print_i64(x)` | print an integer |
| `print_bool(x)` | print `true`/`false` |
| `len(x)` | array length (`N`) or slice length word; otherwise `E0306` |
| `strlen(s)` | string length without the terminating NUL |
| `strcmp(a, b)` | lexicographic comparison: `-1`, `0`, `1` |
| `abs_i64(x)` | integer absolute value |
| `min_i64(a, b)`, `max_i64(a, b)` | minimum/maximum of two integers |
| `read_i64()` | stdin line → integer: sign and digits up to the first non-digit; `0` on EOF/error |
| `file_open(path, mode)` | `mode`: 0 — read, 1 — write (create/truncate), 2 — append; `fd` or `-1` |
| `file_read(fd, buf, len)` | read up to `len` bytes; byte count or `-1` |
| `file_write(fd, buf, len)` | write `len` bytes; byte count or `-1` |
| `file_close(fd)` | close a descriptor (`0` or `-1`) |
| `file_size(path)` | size in bytes or `-1` |
| `file_exists(path)` | `bool` |
| `file_remove(path)` | delete a file (`0` or `-1`) |
| `file_list(path)` | names of regular files in a directory (including hidden), sorted by bytes and joined by `\n`; empty string on error or empty directory |
| `file_make_dir(path)` | create a directory and all missing parents (`0` or `-1`) |
| `read_file(path)` | whole file as a string (empty string on error) |
| `write_file(path, text)` | overwrite a file; byte count or `-1` |
| `append_file(path, text)` | append a string; byte count or `-1` |
| `mem_alloc(size)` | allocate `size` bytes in the runtime heap; address or `0` |
| `mem_free(ptr)` | free a block (no-op in the bump allocator, always `0`) |
| `mem_copy(dst, src, len)` | copy `len` bytes; byte count or `-1` |
| `mem_set(dst, value, len)` | fill `len` bytes with a value; byte count or `-1` |
| `mem_read_u8(addr, offset)`, `mem_write_u8(addr, offset, value)` | byte at `addr + offset`; write returns `0` or `-1` |
| `mem_read_i64(addr, offset)` | little-endian `i64` at `addr + offset` |
| `mem_write_i64(addr, offset, value)` | write an `i64`; `0` or `-1` |
| `str_concat(a, b)` | new string in the runtime heap |
| `i64_to_string(x)` | decimal string in the runtime heap |

Strings are NUL-terminated byte sequences. The empty string is `""`;
multiline strings start with `"""`.

File I/O uses NUL-terminated paths and buffers (e.g. `&mut buf[0]`). The
low-level `file_open`/`file_read`/`file_write`/`file_close` suit binary data;
`read_file`/`write_file`/`append_file` handle text. `read_file` allocates the
result in the internal heap. See `examples/file_io.bplus`.

`file_list` returns only regular file names, excluding subdirectories and
including hidden files, sorted by bytes and joined by `"\n"` with no trailing
newline; missing, unreadable, non-directory or empty paths return `""`.
`file_make_dir` creates a directory and all missing parents and returns `0`,
including for an already existing directory; an empty path or error returns
`-1`.

`mem_*` operate on raw heap addresses (bump allocator): `mem_alloc` returns a
block, `mem_free` is kept for compatibility and does not release memory;
negative offsets and lengths return `-1`. `str_concat` and `i64_to_string`
allocate in the same heap. See `examples/memory_strings.bplus`.

Network builtins (`net_tcp_listen`, `net_tcp_accept`, `net_tcp_connect`,
`net_send`, `net_recv`, `net_close`, `net_udp_bind`, `net_local_port`,
`net_udp_send_to`, `net_udp_recv_from`, `net_set_nonblocking`) take and return
`i64`; timeouts, statuses and obligations are checked by `bpc-strict` (`E0418`,
`E0419`, `E0422`).

## 4. `extern fn`, threads, atomics, networking

```bplus
extern fn print_i64(x: i64);
extern fn read_i64() i64;
extern fn bplus_malloc(size: i64) i64;
extern fn bplus_free(ptr: i64);
extern fn bplus_exit(code: i64);
```

`extern fn` declares a function implemented by the runtime or a library. Dynamic
calls to C functions (`dll_open`, `dll_sym`, `c_call`) are forbidden in B-Plus code:
any use is rejected by the strict checker with `E0450`. OS/hardware interaction
happens only through checked syscalls and builtin drivers (network, files,
`io_uring`, METAL).

Threads (Windows x64 and Linux x64): `thread_spawn(func, arg)` starts
`fn(arg: i64) -> i64` in a separate thread and returns a handle (or `0` on
error); `thread_join(handle)` waits for completion and returns the result.
Windows uses `CreateThread`, Linux uses `clone`/`wait4`. Thread memory is not
shared with the caller. The strict checker requires `thread_join` on every path
(`E0420`), forbids writes to shared globals from workers (`E0415`), and rejects
non-`Send`/`Sync` or secret values (`E0436`). See `examples/threads.bplus`.

Atomics: `func_addr(fn)` returns the in-process address of a B-Plus function
(passing the address to C is blocked by `E0450`);
`atomic_load(addr)`, `atomic_store(addr, value)`, `atomic_add(addr, value)`
(returns the old value), `atomic_cas(addr, expected, desired)` (returns the old
value), `atomic_fence()` operate on an `i64` cell by address on Windows and
Linux x64 (`lock`/`mfence`). See `examples/atomics.bplus`.

Networking and hot paths: `#[heap_budget(N)]` bounds a function's allocations
(`E0462`), `#[pin_core(N)]` (`0 ≤ N ≤ 63`) pins a thread to a core,
`#[hot_path]` requires `no_alloc`, a frame ≤ 4096 bytes and `pin_core(0)`
(`E0466`). Network data is untrusted until `sanitize_string`/`sanitize_i64` or
`taint_slice_checked(buf, offset, len, recv_len)` (`E0460`); secrets cannot be
passed to the network (`E0461`) or used in branches/comparisons without
`secret_eq_ct`/`mem_eq_secret`/`constant_time_equal` (`E0434`, `E0464`);
`nonce_consume(ptr, len)` consumes a `csprng_fill` buffer exactly once
(`E0465`). Local addresses require `NetLocal` (`E0463`). For searching and
checksums use `mem_find_pattern`/`mem_checksum32`, for deadlines
`monotonic_ms`; `raw_net_*`, `af_xdp_*`, `rio_*` require `NetRaw` and return
`-1` on unsupported platforms. Helpers: `std/net.bplus`, `std/raw_net.bplus`,
`std/packet.bplus`; example: `examples/net_helpers.bplus`.

## 5. Generics, traits, const generics

Functions and structs may take type parameters; monomorphization creates a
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

Syntax: annotation `Box<i64>` (no `::`), literal `Box::<i64> { ... }`, call
`identity::<i64>(...)`. Multiple parameters, nested generics
(`Wrap<Wrap<i64>>`) and `sizeof(T)` are supported. See
`examples/generics.bplus`.

Type bounds go in parameters:

```bplus
pure trait Score {
    fn score(x: Self) -> i64;
}

impl Score for i64 {
    fn score(x: i64) -> i64 { return x + 1 }
}

fn apply<T: Score>(x: T) -> i64 {
    return Score.score(x)
}
```

Multiple bounds use `+` (`fn f<T: Add + Scale>(...)`). In method signatures
`Self` denotes the implementing type. Every concrete type argument must
implement all bounds, otherwise `E0443`; an invalid trait/impl is `E0440`.
Effect obligations (`pure`/`total`/capability-limited) are `E0438`, `E0439`.
See `examples/trait_bounds.bplus`.

Const parameters are declared as `const N: i64` or `const N: u64` and mix with
type parameters:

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

Const parameters are allowed in array lengths (`[N]i64`, `[N + 1]i64`,
`[N - 1]i64`) and expressions. `N + C` / `N - C` are evaluated at
monomorphization in array lengths and static range bounds. A const parameter
requires an integer argument; a type parameter requires a type argument. See
`examples/const_generics.bplus`, `examples/stage4_const_arith.bplus`.

## 6. Closures

Closures `|x: i64| x + 1`, `|| 7` and block bodies `|x: i64| -> i64 { ... }`
lower to ordinary stack functions of type `fn(T) -> U`. They allocate nothing
and capture no environment; referencing an outer local is rejected by resolver.
A closure frame obeys the stack budget (`E0426`); non-capturing function values
can be passed to `thread_spawn`. See `examples/closures.bplus`.

Capturing closures are written with `move` and copy captured locals at creation
time:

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

The first call prints `15`: changing `offset` after creation does not affect
the snapshot. Captured variables become extra parameters of a lifted stack
function — no heap allocation and no closure object. A capturing closure can be
bound via `let`, called directly (including through a `let` alias), called
immediately, or passed to a non-generic user function (specialized for the
captured values). Escaping the function (returning it, storing it in an
aggregate), passing it to generic/builtin functions, or any use other than a
direct call or a supported argument yields `E0001`. Closures without `move`
capture no environment. See `examples/stage7_closures.bplus`.

## 7. Static ranges, symbolic bounds, `total`

Integer types may carry a `base[lo..hi]` suffix with an exclusive upper bound:
`i64[0..100]` denotes `0..99`. Bases are `i8..i64`, `u8..u64`; bounds are signed
and may be decimal/hex/binary/octal. A bound may reference a const parameter
(including with a sign) or `N + C`/`N - C`, tying an index to a buffer size
(`i64[0..N - 1]`, `i64[1..N]`). Symbolic bounds are substituted at
monomorphization before strict analysis. At runtime the range erases to the
base type; the strict analyzer keeps intervals.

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

Strict analysis invariants:

- an index must lie in `[0, len)` of the array/slice; a proven index carries a
  flag through HIR/BIR/MIR and the `BoundsCheck` is dropped;
- in `#[total]` an unproven index is `E0448`; in ordinary functions `E0411`;
- plain `i64` values are narrowed path-sensitively (`if idx >= 0 && idx < N`,
  `for i in 0..N`);
- in `#[total]` `/` and `%` require a provably nonzero divisor (`E0449`); in
  ordinary functions `E0412`;
- bit intervals: `x & mask` with a non-negative constant mask lies in
  `[0, mask]`; `x | y`, `x ^ y` are bounded by the covering mask; shifts
  account for the range; a guard `(x & mask) < K` narrows `x` when the mask
  covers all bits of its range (`buf[flags & 7]` for `[8]i64`,
  `if (x & 63) < 8` narrows `i64[0..64]` to `0..8`);
- an invalid range is `E0444` (parser or monomorphization; `E0001` for an
  unknown const parameter);
- a value outside the range at initialization/assignment/passing/return is
  `E0445`;
- arithmetic overflow in `#[total]`/`total` traits is `E0446`;
- a `#[total]` function may call only `#[total]` functions (`E0447`);
- type compatibility and runtime representation follow the base integer type.

See `examples/static_ranges.bplus`, `examples/stage3_ranges.bplus`.

## 8. `#[total]`, contracts, effects

- `#[total]` — the function must terminate and must not overflow; recursion
  and loops are proven with a `decreases` measure;
- `requires(...)`/`ensures(...)` — precondition/postcondition; unproven is
  `E0512`;
- `pure fn`, `#[pure]`, `#[no_alloc]`, `#[no_io]` — effect promises; violation
  is `E0513`;
- `#[must_use]` — the result may not be discarded (`E0424`, `E0514`);
- `#![forbid(unsafe)]`/`#![forbid(unsafe_code)]` — forbids raw pointers and
  `unsafe` identifiers (`E0515`);
- `#[secret]` — the function and its callers receive `optnone` in LLVM IR; MIR
  neither inlines nor optimizes such functions;
- `#[stack_limit(N)]` — frame limit `1 ≤ N ≤ 65536` bytes; an invalid or
  duplicate attribute is `E0452`, frame overflow is `E0426`;
- `#[depth(N)]` — recursion limit `1 ≤ N ≤ 4096` (`E0425`).

## 9. MIR optimizer (Stage 5)

Parameter ranges are carried from signatures through HIR/BIR into MIR and drive
branch-sensitive analysis:

- `x / 2^k`, `x % 2^k` with proven `x ≥ 0` → shift and mask;
- branches with a proven outcome are folded;
- chains of `Offset`/`Index` are coalesced;
- loads from distinct stack slots/globals are not treated as aliasing;
- small functions and non-capturing closures are inlined at the call site;
- the backend drops the negative-offset check of `mem_read_*`/`mem_write_*`
  when the offset is proven non-negative; unproven offsets keep the error
  branch.

MIR Stream Fusion merges adjacent counted loops `for i in S..E` with independent
bodies; power-of-two strength reduction and `magic.rs` for non-power divisors
run on the native path. See `examples/stage5_optimizer.bplus`.

## 10. Hybrid LLVM backend (Stage 6)

```text
bpc run <file.bplus> --backend=native|llvm [-o <output>] [--release]
bpc emit-llvm <file.bplus> [-o <output.ll>]
bpc build <file.bplus> [same flags]
```

- `--backend=native` (default) — native x64 backend after MIR;
- `--backend=llvm` — `MIR → LLVM IR → clang -O3 -march=native`; requires
  `clang` (search: `BPC_CLANG` → `PATH` → standard directories), host target
  only; without `clang` the error is `LLVM backend requires 'clang' ...`;
- `--release` without `--backend` on the host target selects LLVM when `clang`
  is available, otherwise falls back to native; debug always uses native;
- `bpc emit-llvm` prints `.ll` to stdout or `-o` without invoking `clang`.

IR annotations: `nounwind willreturn`, `range(...)` for `#[total]` and static
ranges, `noalias` for borrowed buffers and `mem_alloc` results, `fastcc`,
`@llvm.assume`, `align 16`, `nsw`/`nuw` for proven arithmetic, `!range` on loads
and direct calls, `!alias.scope`/`!noalias` for stack slots, `&mut` params/sret
and fresh allocations (shared `&T` may alias and gets no mutual `noalias`),
`"target-features"="+avx2,+bmi2,+popcnt,+aes"`. Proven `BoundsCheck`s and
negative-offset checks of `mem_read_*`/`mem_write_*` are not emitted; impossible
branches are folded. `#[secret]` functions and
`mem_mark_secret`/`mem_free_secret`/`mem_const_eq` receive `optnone`
(`nounwind willreturn noinline`).

See `examples/stage6_llvm_hybrid.bplus`.

## 11. `defer` and inline tests

`defer { ... }` runs on every function exit, including early `return`s; multiple
`defer` blocks run in reverse order (LIFO). See `examples/defer.bplus`.

```bplus
fn load(flag: bool) -> i64 {
    defer {
        print("cleanup")
    }
    if flag {
        return 1
    }
    return 0
}
```

Top-level `test "name" { ... }` blocks (in the current file and imported
modules) are excluded from regular builds; `bpc test <file.bplus>` compiles
them into a separate program, runs them in order and prints
`test <name> ... ok`. The builtin `assert(condition)` exits with code 1 on a
false condition; `bpc test` returns an error on failure. See
`examples/inline_tests.bplus`.

## 12. Privileged instructions, MMIO, freestanding

Privileged x86-64 instructions are available via `asm!("...")` and as builtins:
`cli`, `sti`, `hlt`, `iretq`, `inb(port)`, `outb(port, value)`, `lgdt(addr)`,
`lidt(addr)`, `read_cr0/3/4()`, `write_cr0/3/4(value)`.

Typed MMIO: `mmio_read_u8/u16/u32/u64(addr)` and
`mmio_write_u8/u16/u32/u64(addr, value)`; wrappers in `std/mmio.bplus`
(`MmioU8`/`U16`/`U32`/`U64`, `mmio_u*_new`, `mmio_u*_valid`, `mmio_u*_read`,
`mmio_u*_write`) validate the address, alignment and value range.

`bpc run/build <file> --freestanding` (`--target x86_64-none`) builds a
standalone image without syscalls or imports: `-o` is mandatory; without
`--flat` it emits ELF64 with `--base` (default `0x100000`) and `--entry`; with
`--flat` a flat binary at `--base`. The default entry point is the first of
`_start`, `__bpc_main`, `main`. Syscall-dependent builtins (`print*`, files,
network, `read_i64`, `mem_alloc`, strings, etc.) are rejected. A freestanding
image cannot execute on the host: after writing it, `bpc run` returns code 1
(`cannot run a freestanding image on this host`). See
`examples/freestanding_kernel.bplus`.

## 13. `std` and entry points

- `std/vec.bplus` — generic `Vec<T>` (`vec_new`, `vec_len`, `vec_get`,
  `vec_set`, `vec_push`, `vec_pop`, `vec_clear`, `vec_free`) over
  `mem_alloc`/`mem_copy`;
- `std/string.bplus` — `str_empty`, `str_append`, `str_equals`, `str_at`,
  `str_repeat`, `str_reverse`;
- `std/arena.bplus` — `Arena<T>` with `Handle<T>` and generation checking
  (`arena_new`, `arena_alloc`, `handle_new`, `arena_get`, `arena_get_or`,
  `arena_is_valid`, `arena_remove`, `arena_len`, `arena_free`): a removed or
  stale handle does not read a foreign slot, removed slots are reused through
  an O(1) free-list, capacity up to 1,048,576 elements;
- `std/iter.bplus` — `Iterator`, `RangeIter`, `SliceIter<T>`, `MapIter<T>`,
  `FilterIter<T>`, `map_iter`/`filter_iter`/`fold`.

Include via `import "../std/vec.bplus"`. Strings cast to `i64` and back
(`s as i64`, `ptr as string`).

```bplus
entry main {
    print("Starting...\n")
}
```

`entry` runs once at startup. For DLLs use `export entry <Name> { ... }`.

## 14. Async/await

```text
item ::= [async] fn name "(" params ")" ("->" type)? block
expr ::= "await" unary | postfix ".await"
```

Rules:

- `await` is allowed only inside an `async fn`; outside it the parser reports
  `` `await` is only allowed inside an `async fn` ``;
- `async fn` is an ordinary function with an `async` marker: type, ABI and code
  generation match a synchronous function; `async fn main` is a valid entry
  point;
- `await expr` (prefix) and `expr.await` (postfix) are erased down to their
  operand during lowering; there is no `Future`, `Promise`, scheduler, thread
  switching or separate async runtime — the common I/O runtime is used;
- timeouts, capabilities (`Fs`/`Net`/`Global`), statuses and the ban on waiting
  under a lock (`E0418`) are checked identically for sync and async calls.

```bplus
async fn size_of_file(cap: Fs, path: string) -> i64 {
    let size: i64 = await file_size(path)
    if size < 0 {
        return size
    }
    return size
}

async fn main() {
    let first: i64 = await size_of_file(cap_fs(), "data.bin")
    let second: i64 = size_of_file(cap_fs(), "data.bin").await
    if first == second {
        print_i64(first)
    }
}
```

Full example: `examples/async_io.bplus`.

## 15. `comptime`

`comptime fn` declares a pure integer function whose calls are evaluated at
compile time when all arguments are integer constants. Loops, conditionals,
locals and calls to `comptime` functions are supported. Calls with non-constant
arguments remain ordinary runtime calls; recursion obeys the termination rules.
`sizeof`/`alignof` provide layout reflection at compile time. See
`examples/comptime.bplus`.

## 16. Status

| Feature | Status |
|---------|--------|
| `fn`, parameters, `return` | ✅ |
| recursion (`#[depth]`/`#[total]`) | ✅ |
| `extern fn` | ✅ |
| builtins `print*`, files, memory, strings | ✅ |
| implicit return of the last expression | ⛔ |
| non-capturing closures | ✅ |
| capturing `move` closures | ✅ (stack snapshots, direct/specialized calls) |
| generics, traits, const generics | ✅ |
| static ranges, `#[total]`, contracts | ✅ |
| `defer` | ✅ |
| inline `test` and `bpc test` | ✅ |
| `async fn`/`await` | ✅ (erased at lowering) |
| `comptime fn` | ✅ |

## 17. See also

- [Variables](variables.md)
- [Control flow](control-flow.md)
- [METAL](metal.md)
- [Diagnostics](diagnostics.md)
