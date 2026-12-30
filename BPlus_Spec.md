# B+ Language Kernel (static reference)

B+ has exactly one canonical syntax. Legacy syntax has no escape hatch.
Statements are newline-separated; `;` only separates two statements on one line.
Do not put `;` after a block `}`. Keep at most one blank line, never before `}`.
No comments are allowed in source files. ASCII only unless inside a string.

## Core grammar

```bplus
import "std/io.bplus"
const LIMIT: i64 = 64
struct Pair { left: i64, right: i64 }
enum Mode { Fast, Safe, Custom(i64) }
view struct Header { magic: u32, size: Bytes<60> }
#[align(64)] struct Block { data: Aligned<64, [8]f32], tag: i64, pad: [40]u8 }

pure fn add(a: i64, b: i64) -> i64 { return a + b }
fn scaled(value: f64, factor: f64) -> f64 requires(factor > 0.0) { return value * factor }
fn copy(src: []u8, dst: []u8, n: i64) needs(Mem) { }
```

- Functions: `fn name(param: Type) -> Ret { ... }`; `pure` promises no effects,
  `needs(Effect)` declares effects, `requires(...)`/`ensures(...)` are contracts.
- Control flow: `if cond { ... } otherwise { ... }`, `when expr { ... } otherwise { ... }`,
  `match`, `for i in 0..N`, `while cond`, `loop`, `break`, `continue`, `return`.
- Calls use named arguments `callee(param: value)`; pipeline `x ~> f(y)` means `f(x, y)`.
- `#[total]` requires termination and proof-friendly arithmetic; recursive total
  functions need `decreases(...)`, or use `#[depth(N)]`. `#[init_alloc]` marks the
  single allowed allocation setup function. `#[hot_path]` requires no allocation.
- `#[derive(Clone, Eq, Debug)]` is the built-in derive form; there are no macros.

## Type system

- Integers `i8..i64`, `u8..u64`, aliases `int` = `i64`, `uint` = `u64`; overflow
  and unchecked arithmetic are rejected (`E0412`, `E0446`). Floats `f32`/`f64`
  follow IEEE-754; `%` on floats is forbidden (`E0302`). `bool` is `{0, 1}`.
- Arrays `[N]T`; slices `[]T` = `(ptr: *T, len: i64)`; one raw pointer kind `*T`.
- Ranged types `i64[0..N]` prove bounds statically (`E0411`, `E0521`).
- `Aligned<64, T>` and `#[align(64)]` prove cache-line alignment (`E0522`);
  hot structs must be field-ordered largest-first and padded to 64 bytes (`E0538`).
- SIMD vectors `u8x16`, `u8x32`, `f32x8`, `f64x4`; `BitPlane<256>` is a dense
  256-bit mask used by 7D vault operations.
- `view struct` and `Bytes<N>` are zero-copy memory views.
- Values larger than 32 bytes pass by reference, slice, or view (`E0537`).
- No `unwrap`/`expect`/`panic`; `assert`/abort are forbidden in `#[total]` (`E0427`).

## Strict contracts and top E-codes

- `E0411` index not provably in bounds; use `i64[0..N]` or a guard.
- `E0412` unsafe integer arithmetic; prove range or use checked intrinsic.
- `E0418` network wait while mutex held; `E0419` incomplete network send.
- `E0420` unjoined child task; `E0421` allocation beyond 16 MiB heap / 1 MiB net.
- `E0422` missing bounded network timeout; `E0423` free/close while kernel I/O in flight.
- `E0424` discarded boolean result; `E0425` unproven termination/recursion/loop.
- `E0426` stack frame over 64 KiB; `E0427` abort in total; `E0428` in-flight handle reused.
- `E0448` unproven index in `#[total]`; `E0449` unproven divisor in `#[total]`.
- `E0511` unproven decreases; `E0512` contract unsatisfied; `E0513` effect promise violated.
- `E0515` unsafe construct forbidden; `E0520` heap allocation outside `init_alloc` or in loop.
- `E0521` runtime bounds check in loop; `E0522` unaligned hot/GPU/SIMD buffer.
- `E0523` unclear call style; use named arguments. `E0524` hot-path not vectorized.
- `E0533` unproven narrowing cast; `E0536` empty branch; `E0537` large aggregate copy.
- `E0538` ragged hot struct layout; `E0539` `var` without mutation; `E0544` body too long.
- `E0562` excessive blank lines; `E0584` mutable shared state in `parallel_batch`.

## Runtime and workflow

Builtins use explicit status returns: I/O returns negative error codes, `mem_alloc`
returns `0` on failure, `mem_free_secret` wipes. `import "std/..."` pulls the
standard library. Entry is `fn main()`. Use `bpc check file.bplus` for strict
diagnostics and `bpc run file.bplus` to execute. The LSP publishes diagnostics
live; the vault supplies signatures and ready-to-edit function bodies.
