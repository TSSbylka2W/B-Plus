# Changelog

All notable changes to B+ are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Release archives and per-version notes live in [`releases/`](releases/README.md);
the version-by-version overview is [`releases/HISTORY.md`](releases/HISTORY.md).

## [Unreleased]

### Added

- Native ABI stack arguments: calls with more arguments than the Win64 (4) or SysV (6) register slots, and `sret` beyond the register window, spill extras to the caller stack area and read them from the callee frame; VM/native/LLVM differential tests cover 10-argument calls, spills, divisions, arrays/pointers and PLAN machines.
- PLAN state dispatch uses a balanced comparison tree per phase instead of a linear state chain; `timeout(ms) -> State` transitions with an optional guard and body, checked during settle and restarted on entry or `Self`. The strict checker validates literal ranges `1..=600000` (`E0467`), treats timeout edges in graph/reachability checks and `bpc graph` output, and `examples/plan_timeout.bplus` is covered by E2E.
- `view struct` and `*View` view pointers: a view reuses plain struct layout, is accessible only through a pointer rooted in one owner (`(&mut owner) as *View`), freezes direct mutation of its source, rejects copies/storage/returns/second views as `E0333`, and allows reads of the source. Covered by `examples/view_structs.bplus`, E2E and typecheck tests.
- Standard library expansion: `std/json.bplus` (validation, key lookup, typed getters, escaping), `std/http.bplus` (HTTP/1.1 request/response and header helpers), `std/redis.bplus` (RESP commands and reply parsing), `std/pg.bplus` (hex-encoded PostgreSQL wire messages), `std/auth.bplus` (HMAC tokens, bearer headers, password hashing), `std/tls.bplus` (TLS 1.3 record/ClientHello and HKDF/expand-label helpers), and `std/crypto.bplus` ChaCha20-Poly1305 plus RFC 7748 X25519. New examples (`json`, `http`, `redis`, `pg`, `auth`, `tls`, extended `crypto`) run in E2E.
- Plan/GPU/E2E/strict safety, hot-path CPU/SIMD and kernel-bypass networking: `#[hot_path]` (implies `no_alloc`, 4096-byte stack budget and `#[pin_core(0)]`) and `#[pin_core(N)]` with `SetThreadAffinityMask`/`sched_setaffinity`; `mem_find_pattern`/`mem_checksum32` SIMD runtime and `monotonic_ms()`; `af_xdp_*` and `rio_*` kernel-bypass builtins with `NetRaw` capability gating, bounded buffers/timeouts, in-flight `E0423`/`E0428` protection and graceful `-1` fallback; `std/net.bplus`, `std/raw_net.bplus`, `std/packet.bplus` deadline/address/zero-copy packet helpers; complete taint/secret/nonce rules (`E0460`–`E0466`) and `examples/net_helpers.bplus` E2E.
- LLM/tooling commands: `bpc llms` prints the embedded `llms.txt`; `bpc init [dir]` creates `main.bplus` and `llms.txt` without overwriting an existing project; `bpc mcp` serves JSON-RPC 2.0 over stdio with `bpc_check`, `bpc_explain`, and `bpc_guide` tools. Integration coverage lives in `crates/bpc-cli/tests/tooling.rs`.

- Bare-metal target and intrinsics: `--freestanding`/`--target x86_64-none` compiles a standalone ELF64 or flat binary (`--flat`, `--base`, `--entry`) without syscalls, imports or runtime startup, rejecting syscall-backed builtins and LLVM; `asm!("...")` and builtin intrinsics cover `cli`, `sti`, `hlt`, `iretq`, `inb`, `outb`, `lgdt`, `lidt`, `read_cr0/3/4`, `write_cr0/3/4`, plus typed MMIO `mmio_read_u8/u16/u32/u64` and `mmio_write_*` with the `std/mmio.bplus` wrapper types (`MmioU8`/`U16`/`U32`/`U64`, alignment/range checks); `#[stack_limit(N)]` (`1 <= N <= 65536`, `E0452`) budgets a function's stack frame (`E0426` when exceeded). `examples/freestanding_kernel.bplus` is covered by E2E.
- Safety hardening (item 4): `#[depth(N)]` (`1 <= N <= 4096`) admits bounded recursion and rejects missing/invalid bounds with `E0425`; strict range analysis tracks bitwise intervals (`x & mask`, `|`, `^`, shifts) and refines guarded variables such as `if (x & 63) < 8`; `std/arena.bplus` adds generic `Arena<T>`/`Handle<T>` with generation checks; MIR `bit_and_range` understands constant masks. `examples/stage10_safety.bplus` and `examples/arena_handles.bplus` cover the features with E2E.
- Repeated `mutex_lock` on the same mutex while it is already held in scope is rejected with `E0451`.
- Native FFI ban: `dll_open`, `dll_sym`, and `c_call` are rejected by the strict checker with `E0450`; Windows PE import table drops `LoadLibraryA`/`GetProcAddress`, and VM/backend never dispatch FFI builtins. OS/hardware access stays on checked syscalls and built-in drivers.
- Native Linux `io_uring_*` runtime: `bpc-sys` wraps `io_uring_setup` (425), `io_uring_enter` (426), `io_uring_register` (427), `mmap` (9), and `munmap` (11) via raw syscalls without libc; the ELF backend builds real SQ/CQ rings and keeps in-flight buffer safety (`E0423`/`E0428`); the VM emulates rings over held sockets.
- Linux `thread_spawn`/`thread_join` via anonymous `mmap` stack/context, `clone` (56), and `wait4` (61); the VM caches isolated function results per handle.
- Scope-based lifecycle/Drop checks: lexical scope stack unwinds resources, mutex locks, tasks, unchecked statuses, pending sends, and in-flight buffers on every exit, match arm, loop `break`/`continue`, and `?` path (`E0413`/`E0420`/`E0416`/`E0419`/`E0423`/`E0428`); parser RAII now closes `io_uring` handles with `io_uring_close`.
- Stage 9 unified core: `state`/`pipeline` flow through `bpc-strict` (pipeline passes default to `no_alloc` with `E0513`, pipeline resources/passes enforce the stack budget with `E0426`, state variables enforce declared static ranges with `E0445` and guard refinement), relational range constraints (`if a < b` proves `b - a` bounds and resets on assignment), and `examples/stage9_unified.bplus` covers pipeline + state + `#[total]`/`decreases` in native and `emit-llvm` E2E.
- Source extension migrated from `.b+` to `.bplus` across compiler source paths, CLI scripts, examples, standard library, lessons, docs and E2E cases.
- `#[total]` loops now infer linear `decreases` measures for counted loops (`while i > 0 { i -= 1 }`, `while i < n { i += 1 }`) without an explicit annotation; recursive `#[total]` functions still require an explicit `decreases` clause.
- Unified sync/async I/O syntax: `async fn` plus prefix `await expr` and postfix `expr.await` lower to the same checked native calls and capability/timeout rules; `examples/async_io.bplus` and E2E cover it.
- Compile-time evaluation: `comptime fn` integer functions are interpreted at compile time when called with constant arguments (loops, branches, local variables, inter-comptime calls, `sizeof`/`alignof` reflection); `examples/comptime.bplus` and E2E cover it.
- Stage 7.3 zero-overhead lazy iterators: `std/iter.bplus` provides `Iterator` with an associated `Item` type, `RangeIter`, `SliceIter<T>`, `MapIter<T>`, `FilterIter<T>`, and `map_iter`/`filter_iter`/`fold<I: Iterator>` generic functions; `examples/stage7_iter.bplus` and E2E cover the pipeline.
- Strict extended safety: `E0510`–`E0515` enforcement is documented and covered by unit tests, new `E0436` rejects non-`Send`/`Sync` or secret values passed to `thread_spawn`.
- Learning regression suite in `tests/lessons/` (manifest `cases.txt` plus standalone programs) executed by the `bpc-cli` integration test `lessons`, one lesson per strict/common diagnostic.
- `BPC_DIAG_LOG=<path>` appends best-effort JSONL diagnostic envelopes for every failed CLI command, enabling post-mortem traces without changing exit codes.
- Contracts, effects and strict safety: `requires(...)`/`ensures(...)`/`decreases(...)` function clauses, `pure fn` and `#[pure]`/`#[no_alloc]`/`#[no_io]`/`#[must_use]` attributes, and `#![forbid(unsafe)]`/`#![forbid(unsafe_code)]` inner attributes. New strict diagnostics `E0510` exhaustive matches (bool, enums, static ranges), `E0511` total loops/recursion `decreases` proof via linear measures, `E0512` call-site preconditions and return-site postconditions, `E0513` effect promises (allocation, I/O, globals, FFI), `E0514` ignored must-use/Result/Option/status values, and `E0515` raw pointers or `unsafe` identifiers under `forbid(unsafe)`.
- Capturing `move` closures `move |x: i64| x + offset`, lowered by a parser-crate AST pass into ordinary stack functions with captured locals snapshotted at creation and passed as extra parameters. Supports direct calls, `let` aliases, immediate calls and passing to non-generic user-defined functions via generated specializations; escaping closures, generic/builtin callees and non-call uses report `E0001`, while non-`move` captures remain resolver-rejected. Added `examples/stage7_closures.bplus`, E2E and parser unit coverage.
- Built-in `#[derive(Clone, Eq, Debug)]` for structs and enums (including generic types after monomorphization), expanded by a parser-crate AST pass into ordinary trait declarations, `impl`s and helper functions. Supports integer, `bool`, `string`, fixed-array and nested derived fields; floating-point fields work for `Clone`/`Eq` while `Debug` on floats, unsupported field types and missing nested derives report `E0001`. Added `examples/stage7_derive.bplus` and E2E coverage, plus strict-checker/resolver fixes for struct/array initialization, match-pattern bindings and tail-expression booleans, and VM frame allocation that no longer overlaps heap strings.
- Windows IOCP network builtins (`net_iocp_create`, `net_iocp_associate`, `net_iocp_recv`, `net_iocp_send`, `net_iocp_wait`) backed by `CreateIoCompletionPort`, `GetQueuedCompletionStatus`, `WSARecv` and `WSASend` (VM reports IOCP as unavailable), SSE2 `mem_find_header_end(ptr, len)` searching `\r\n\r\n` 16 bytes at a time with `pcmpeqb` + `pmovmskb` in the x64 backend, and a linear-scan register allocator keeping up to five live vregs per function in callee-saved `rbx`/`r12`-`r15` with loop-extended intervals and save/restore in the prologue/epilogue.
- Native x64 strength reduction for division and remainder by positive constants (power-of-two shifts, magic-number multiply using the high 64 bits for other divisors; unit tests plus checks against hardware `idiv` on edges and random values), and `TCP_NODELAY` on TCP connect in the Windows and Linux network runtimes (accepted sockets avoid an extra `setsockopt` per request).
- Generics (monomorphized `fn f<T>`, `struct S<T>`, turbofish `f::<i64>(...)`, nested instantiations, `sizeof(T)`), `defer { ... }` with reverse order on every return, inline `test "..." { ... }` blocks with `bpc test <file.bplus>` and builtin `assert(cond)`, generic `std/vec.bplus` and `std/string.bplus`, examples `generics.bplus`, `defer.bplus`, `inline_tests.bplus`, E2E coverage.
- Callbacks and atomics: `func_addr(fn)` yields a callable code address for C callbacks (`qsort` via `ucrtbase.dll`), and `atomic_load`/`atomic_store`/`atomic_add`/`atomic_cas`/`atomic_fence` use hardware `lock`/`mfence` instructions on Windows and Linux x64 (single-threaded equivalents in the VM); examples `callbacks.bplus` and `atomics.bplus`, E2E coverage.
- FFI builtins `dll_open`, `dll_sym`, `c_call` (Windows x64: `LoadLibraryA`/`GetProcAddress`, up to 6 Win64 arguments) and isolated threads `thread_spawn`/`thread_join` (`CreateThread`/`WaitForSingleObject`), examples `ffi.bplus` and `threads.bplus`, E2E coverage.
- MIR optimizer enabled in `lower_checked`: local constant propagation/folding (binary, unary, casts with truncation), algebraic simplification, constant branch folding, unreachable block removal and dead pure-instruction elimination; unit tests in `bpc-mir`.
- Borrow checker for safe references: E0333 on conflicting `&T`/`&mut T` borrows, reads/writes/assignments through borrowed owners and double mutable borrows; E0334 when returning a reference to a local or letting a reference outlive its owner; borrows end at last use, reference parameters/globals may be returned; tests plus `examples/borrow.bplus`.
- Pointer indexing `p[i]`: read/write at `i * sizeof(T)` without bounds checks in HIR/BIR/MIR/VM/x64, `examples/pointers.bplus`.
- Raw pointers `*T`: parser, typechecker, `null` typed only for pointers, casts between pointers/refs/integers, `*p` deref, auto-deref for `p.field`, layout/sizeof = 8, VM/native tests and `examples/pointers.bplus`.
- `read_i64()` stdin builtin: line with optional `-` and digits (`0` on EOF/error).
- Windows PE startup sets the console output code page to UTF-8 (`SetConsoleOutputCP(65001)`), so Cyrillic text renders correctly.
- Compile-time `sizeof`/`alignof` over `LayoutEngine` (structs, enums, arrays, scalars, refs, packed/aligned), `examples/sizeof.bplus`.
- Memory/string builtins `mem_alloc`..`mem_write_i64`, `str_concat`, `i64_to_string` in resolver, HIR, typechecker, VM and native runtimes, plus `examples/memory_strings.bplus` E2E coverage.
- File I/O builtins `file_open`, `file_read`, `file_write`, `file_close`, `file_size`, `file_exists`, `file_remove`, `read_file`, `write_file`, `append_file` across resolver, HIR, typechecker, VM and native x64 runtimes, `examples/file_io.bplus`.
- Diagnostics fixes and `bpc fix <file> [-w|--write]`: safe fixes for parser errors (missing `)`/`]`/`}`), strict errors `E0402`/`E0403`/`E0405` and `E0315`, multi-round application, `fix [safe]` output, tests.
- Standard library lite: builtins `print_bool`, `strlen`, `strcmp`,
  `abs_i64`, `min_i64`, `max_i64` implemented in the resolver, HIR,
  typechecker, VM and native x64 runtimes (Windows and Linux), with static
  argument type checking, an `examples/stdlib.bplus` E2E case, and empty string
  literals `""` no longer misparsed as triple-quoted strings.
- Struct fields of any scalar/nested/array/reference type with natural layout
  (plus `#[packed]`/`#[align]`), auto-deref for field/index access through
  `&`/`&mut`, write-through-`&T` rejection, f32 memory conversion in native/VM,
  and compile-time diagnostics `E0328` (constant array index out of bounds),
  `E0329` (constant division by zero), `E0330` (duplicate struct field, along
  with resolver `E0102`/`E0202`), `E0331` (constant arithmetic overflow for any
  integer width, including unary negation), `E0332` (constant shift amount out
  of range for the operand bit width);
  `bpc-strict` checks (`E0401`-`E0406`) now run
  automatically in the normal compiler pipeline; new example
  `examples/mixed_structs.bplus` with E2E case.
- Zero-copy foundation M5: SIMD-accelerated Internet checksum (SSE2/AVX2 with
  runtime feature detection and scalar fallback) and CRC32C (SSE4.2) in
  `bpc-sys::simd`, integrated into `bpc-proto`; zero-copy IPv4/UDP/TCP packet
  header parsers with IPv4/UDP/TCP checksum calculation over pseudo-headers;
  `RawSocket` wrapper over raw FFI with a privilege-less test skip; Linux
  io_uring probe (`IoUring`, `EventBackend`) with epoll fallback; native
  benchmark `cargo bench -p bpc-proto` via `benchmarks/zero_copy.ps1`;
  deterministic mutation fuzz test in `cargo test` and cargo-fuzz targets in
  `fuzz/`.
- Zero-copy foundation M4: new `bpc-proto` crate with zero-copy HTTP/1.1
  request/response parsers borrowing header and body slices, fixed-buffer
  request/response builders with automatic `Content-Length` and optional
  `X-Checksum` headers, CRC32C/FNV1a32/FNV1a64/Internet checksums, and
  WebSocket frame parser/builder with masking and 7/16/64-bit lengths;
  unit tests for checksum vectors and protocol framing plus loopback TCP
  round-trip tests over `bpc-sys`.
- Zero-copy foundation M3: new `bpc-sys` crate with safe `TcpListener`,
  `TcpStream`, `UdpSocket` and `EventLoop` wrappers over raw Windows
  `ws2_32`/`kernel32` and Linux libc FFI, IOCP/epoll event loops, non-blocking
  sockets and `Result`-based errors; 11 network builtins (`net_tcp_listen`,
  `net_tcp_accept`, `net_tcp_connect`, `net_send`, `net_recv`, `net_close`,
  `net_udp_bind`, `net_local_port`, `net_udp_send_to`, `net_udp_recv_from`,
  `net_set_nonblocking`) in the resolver, HIR, typechecker, VM and native
  Windows PE/Linux ELF backends; loopback TCP/UDP echo E2E cases `echo_tcp`
  and `echo_udp` (25 cases per target).
- Zero-copy foundation M2: GPU-layout validator for structured pipeline
  resources (`element = StructName`) checking `#[repr(C)]` natural offsets,
  non-overlapping fields, array stride and 16-byte element size, rejecting
  `#[packed]` (E0325), big-endian fields (E0326) and invalid GPU layouts
  (E0327); HLSL generator emits struct definitions with `LayoutEngine`
  offsets/size comments and typed `StructuredBuffer<T>`/`RWStructuredBuffer<T>`
  declarations.
- Zero-copy foundation M1: deterministic `LayoutEngine` shared by typecheck,
  HIR, MIR, x64 PE/ELF backends, VM and CLI; struct attributes `#[repr(C)]`,
  `#[packed]` and `#[align(N)]` with exact offsets/sizes/alignment and
  diagnostics E0320–E0323; big-endian integer types `be_u16`/`be_u32`/`be_u64`
  with MIR `LoadBe`/`StoreBe`, x64 `bswap`/`rol ax, 8`, VM `from_be_bytes`/
  `to_be_bytes`, explicit-cast enforcement (E0324), and E2E case `endian`
  (23 cases per target).
- Rust workspace rewrite of the compiler: `bpc-lexer`, `bpc-parser`,
  `bpc-resolver`, `bpc-typecheck`, `bpc-strict`, `bpc-hir`, `bpc-bir`,
  `bpc-mir`, `bpc-vm`, `bpc-backend` and the `bpc` CLI.
- Native x64 backends for Windows PE and Linux ELF64 with a static runtime,
  plus `bpc run <file> [--target windows|linux] [-o <output>]`.
- Real reference semantics: `&T` / `&mut T` (`ref T` / `ref mut T`) types,
  `&expr` / `&mut expr` address-of, `*p` reads and writes, and addresses of
  struct fields and array elements; writing through `&T` is rejected (E0315)
  and `&x` cannot be passed where `&mut T` is expected (E0306).
- Native `fire stdin` event support on both PE and ELF targets.
- Real `f64`/`f32` arithmetic, comparisons, negation and conversions using
  SSE2 instructions in the native backends, matching float semantics in the
  VM; `%` on floats is rejected (E0302).
- `examples/references.bplus` and `examples/floats.bplus` E2E cases (19 per target).
- Restored runtime bounds checks for fixed-size arrays `[N]T` in MIR, the
  Windows PE and Linux ELF backends and the VM: out-of-range reads or writes
  print `panic: index out of bounds` to stderr and exit with code `134`
  (E2E case `bounds_fail`, 20 cases per target).
- CLI diagnostics commands: `bpc ir <file>` prints the lowered MIR with
  functions, vregs, slots, blocks and instructions; `bpc hir`/`bpc bir`
  dump the HIR and BIR; `bpc cfg`, `bpc dom` and `bpc loops` print the
  MIR control-flow graph, dominator sets/tree and natural loops;
  `bpc strict` runs the strict checker; `bpc doctor` runs a frontend
  self-test and emits both PE and ELF images in memory.
- Slices `[]T` and the `len` builtin: `[N]T` coerces implicitly to `[]T`,
  slices are `(pointer, length)` aggregates with reads, writes, dynamic
  bounds checks, passing and returning through functions; `len` folds to
  `N` for `[N]T` and reads the length word for slices; aggregate locals are
  zero-initialized on entry (E2E case `slices`, 21 cases per target).
- Modules via `import "path"`: top-level imports with quoted paths and an
  optional semicolon load files relative to the importing file, support
  nested imports and skip duplicate/cyclic loads by canonical path; a missing
  file reports `E0104` at the import statement, all loaded items join the
  program for resolution and lowering (E2E case `imports`, 22 cases per target).
- `bpc fmt <file> [-w|--write]`: token-based B+ formatter with four-space
  indentation, operator spacing, empty `{}` blocks, `} else {` chains,
  one-line `for` headers and preserved comments; validates syntax before
  formatting, prints to stdout by default, rewrites with `-w`, and is
  idempotent on all examples.
- `bpc bpl <file>` as an alias of `bpc bir <file>` and `bpc explain <code>
  [--format=human|json|agent]`: renders an error-code catalog entry (title,
  stage, message template, help, example) for the Rust compiler codes
  `E0001`, `E0101`–`E0702`; accepts `E0301`, `e0301` or `301`, emits JSON
  (`bpc.explain/1`) for `json`/`agent`, and rejects unknown/malformed codes
  with exit code 1.
- `bpc dll <file> [-o <output.dll>] [-exports a,b]`: emits a Windows PE32+ DLL
  with a `DllMain` returning `TRUE`, imports, and a sorted export directory;
  exports come from `export fn` declarations and `-exports`, default output is
  `<input>.dll`, and unknown export names fail with a backend error.
- `bpc hlsl <file> [-o <output.hlsl>]`: generates HLSL from pipeline
  descriptions with `Texture2D`/`RWTexture2D`/`StructuredBuffer`/
  `RWStructuredBuffer` resources, separate `tN`/`uN` registers, per-pass
  `#include`, `[numthreads]` and `SV_DispatchThreadID` bodies; validates
  resource types, read-only writes and `dispatch` arguments, prints to stdout
  without `-o`.
- Zero-copy foundation plan (`docs/ZERO_COPY.md`): `LayoutEngine` as the single
  layout source of truth for typecheck/HIR/MIR/backend/HLSL, attributes
  `#[repr(C)]`, `#[packed]`, `#[align(N)]`, big-endian `be_u16`/`be_u32`/
  `be_u64` via MIR `LoadBe`/`StoreBe` and `bswap`, GPU layout validation, and
  staged milestones M1–M5 for `std::net`, zero-copy HTTP/WebSocket, raw
  sockets, SIMD and io_uring.

## [0.2.2] - 2026-11-13

### Added

- Short-circuit evaluation for `&&` and `||` with new BIR blocks and phis.
- Benchmarks for six tasks (`fib`, `loop_sum`, `sieve`, `collatz`, `sort`,
  `matmul`) in six languages: B+, C, C++, Zig, Rust and Python
  (`benchmarks/`, `benchmarks/compare.ps1`). The runner times every language,
  verifies that they print the same checksum and writes
  [`benchmarks/RESULTS.md`](benchmarks/RESULTS.md).
- GitLab CI pipeline (`.gitlab-ci.yml`): `verify-linux`, `verify-windows`,
  `package-linux`, `package-windows` and a manual `toolchain-zig` helper.
- `tools/bootstrap.ps1` falls back to the `ziglang` PyPI wheel (sha256-checked)
  when `ziglang.org` is unreachable, so a clean machine can still bootstrap.
- Release archives committed to `releases/0.2.2/`:
  `bpc-0.2.2-windows-x64.zip`, `bpc-0.2.2-linux-x64.zip` and `SHA256SUMS.txt`.
- `releases/HISTORY.md` with the full version history, plus per-version
  `NOTES.md` and `TEST-REPORT.md` for 0.2.2, 0.2.1, 0.2.0 and 0.1.0.

### Changed

- Documentation matches the current code: `lld-link`, `BPC_USE_LLD`,
  `BPC_LLD` and `linker/windows.zig` references removed from README and
  `AGENTS/` (the built-in COFF→PE writer is the only Windows path).
- `AGENTS/STATUS.md` re-encoded from broken double-UTF-8 to proper UTF-8.

### Fixed

- Stack-slot layout: spill slots and alloca regions no longer overlap. Spill
  offsets now start below the callee-saved push area, allocas start below the
  spill area, matching `FrameManager.computeLayout`.
- Register allocator no longer splits live ranges per vreg (split maps were
  global and silently corrupted values); it now spills a victim with a later
  end or the current interval.
- Loop-carried values are no longer rematerialised as constants: only values
  defined exactly once by `mov dst, imm` qualify, so loop counters advance.
- mem2reg keeps allocas that still have non-promotable uses and falls back to
  the alloca for phi incomings.
- Correct parsing of `c * 31 + xs[i]` (indexing binds after binary operators,
  `findBinOp` respects `[]`/`{}` nesting).
- Zero-initialisation of `[N]T` arrays is emitted as a loop instead of
  unrolled stores.
- `selectLea` supports spilled base/index registers via scratch registers.
- Bounds checks are a single `bpc_bounds_check(i, N)` call without splitting
  blocks (CFG splitting broke SSA).
- Stack frame size: `total_frame` did not cover the lowest alloca, so it sat
  below `rsp` and the return address of every call overwrote local arrays
  (visible as wrong `matmul`/`sort` results). The frame now covers the xmm
  save area, the spill area, the local area and grows by a further 8 bytes with
  parity compensation for the pushed GPRs.
- `emitChkstk` probes now read `[rsp]` instead of writing it; the write
  clobbered the first element of the local array.
- xmm spill slots start below the push area, so they no longer overlap it.
- SSE encoding: `MOVQ xmm,r64` is `66 REX.W 0F 6E` and `MOVQ r64,xmm` is
  `66 REX.W 0F 7E`; the old encodings degraded to 32-bit MOVD moves and
  corrupted every `f64` value loaded from a register.
- `f64` `add/sub/mul/div` are routed to `fadd/fsub/fmul/fdiv` instead of being
  performed on the raw bit pattern with integer instructions; `phi` nodes
  record their result type so `f64` accumulators are allocated to xmm registers.
- `addr_fold` no longer panics on immediates that do not fit `i32`.
- Removed the unconditional register-allocator debug logging; allocation traces
  are only printed with `BPC_RA_DEBUG` set.

## [0.2.1] - 2026-11-13

### Added

- `--` line comments are accepted on any line inside function bodies,
  including trailing comments, matching the documented comment syntax.

## [0.2.0] - 2026-11-13

### Added

- PLAN state variables persist across transitions: `main` allocates hidden
  `*T` slots passed to entry/exit/guard/transition hooks.
- PLAN `fire stdin`: events are read line by line from stdin via
  `bpc_read_line`, matched against known events, EOF terminates the loop.
- E2E cases `statevar` and `stdin_events` (with stdin fixture support in the
  runner).
- PLAN `always` transitions run at runtime: after `entry` and after every
  transition, with guarded chains and cycle back-edges (`always.bplus`).
- PLAN programs may declare `entry main`; its body runs before the machine
  starts (`prelude.bplus`).
- Multiple guarded `on` handlers for the same event are tried in declaration
  order; the first passing guard wins (`guards_chain.bplus`).
- Bounds checks for fixed-size arrays `[N]T`: every access verifies
  `0 <= index < N`. Out-of-range accesses print
  `panic: index out of bounds` and exit with code `134`.
- Runtime helper `bpc_bounds_check` in both the Windows and Linux runtimes.
- E2E case `bounds` (`examples/bounds.bplus`).
- Struct literals in `var`/`let` declarations:
  `var p = Point { x: 10, y: 20 }`. Fields may be listed in any order,
  omitted fields are zero-filled, and the type is inferred from the literal
  unless annotated. Adds E2E case `struct_literals`.
- `//` comments are now accepted on any line inside function bodies,
  including trailing comments and statements after a comment.

### Changed

- `__plan_event_dispatch` is no longer a stub: the legacy MIR path reads a
  numeric event id via `read_i64`.
- `bpc_read_line` returns the line length without the newline, or `-1` on EOF
  (byte-wise reads in both Windows and Linux runtimes).
- `bpc run` inherits stdio so programs can read stdin.
- `bpc run` accepts redirected or piped stdin for interactive programs.

### Fixed

- x64 codegen for `unreachable_op` / `trap`: `UD2` is now emitted without an
  operand, so the x64 verifier no longer rejects the block with
  `ExtraOperands`.

### Removed

- Textual `bir_bplus_frontend` and its fallback. `.bplus` is compiled only through
  the verified pipeline; a pipeline failure is now a compile error instead of a
  silent switch to the legacy path.

## [0.1.0] - 2026-11-08

### Added

- Self-contained `bpc` compiler for B+ (`.bplus`) programs.
- Frontend pipeline: parser, semantic analysis, HIR, THIR, BIR, MIR, x64.
- Verified pipeline with per-layer verifiers and `bpc check`.
- Native x86-64 code generator with register allocation and stack frames.
- Native PE32+ writer for Windows and ELF64 writer for Linux.
- Embedded runtimes: `minrt` (Windows) and `linuxrt` (Linux syscalls only).
- Static Linux images without `PT_INTERP`, `DT_NEEDED`, or libc.
- PLAN state machines: `state`, `on`, `always`, `entry`, `exit`, guards,
  transition bodies, `-> Self`, and deterministic `fire` dispatch.
- METAL functions, arrays, structs, enums, `let`/`let mut`, and `match`.
- Strict checker with machine-readable `human`, `agent`, and `json` output,
  safe auto-fixes (`bpc fix`), baselines, and error explanations.
- `bpc doctor` health check.
- Language reference in `docs/language` (Russian and English).
- Agent documentation in `AGENTS/`.

### Changed

- Windows linking uses the built-in COFF-to-PE writer only; the external
  `lld-link` fallback and `BPC_USE_LLD` were removed.
- CLI reports `bpc 0.1.0` via `bpc --version`; `bpc --help` exits successfully.
- Unknown CLI commands fail with exit code 2 instead of being treated as input.
- E2E runner detects the host platform and validates both PE and ELF images.
- `build.ps1` works on Windows and Linux and adds `release` and `package`.

[Unreleased]: https://gitlab.com/vibecodersru/B-Plus/-/commits/main
[0.2.2]: releases/0.2.2/NOTES.md
[0.2.1]: releases/0.2.1/NOTES.md
[0.2.0]: releases/0.2.0/NOTES.md
[0.1.0]: releases/0.1.0/NOTES.md
