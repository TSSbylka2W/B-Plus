# Changelog

All notable changes to B+ are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Release archives and per-version notes live in [`releases/`](releases/README.md);
the version-by-version overview is [`releases/HISTORY.md`](releases/HISTORY.md).

## [Unreleased]

### Added

- Windows IOCP network builtins (`net_iocp_create`, `net_iocp_associate`, `net_iocp_recv`, `net_iocp_send`, `net_iocp_wait`) backed by `CreateIoCompletionPort`, `GetQueuedCompletionStatus`, `WSARecv` and `WSASend` (VM reports IOCP as unavailable), SSE2 `mem_find_header_end(ptr, len)` searching `\r\n\r\n` 16 bytes at a time with `pcmpeqb` + `pmovmskb` in the x64 backend, and a linear-scan register allocator keeping up to five live vregs per function in callee-saved `rbx`/`r12`-`r15` with loop-extended intervals and save/restore in the prologue/epilogue.
- Native x64 strength reduction for division and remainder by positive constants (power-of-two shifts, magic-number multiply using the high 64 bits for other divisors; unit tests plus checks against hardware `idiv` on edges and random values), and `TCP_NODELAY` on TCP connect in the Windows and Linux network runtimes (accepted sockets avoid an extra `setsockopt` per request).
- Generics (monomorphized `fn f<T>`, `struct S<T>`, turbofish `f::<i64>(...)`, nested instantiations, `sizeof(T)`), `defer { ... }` with reverse order on every return, inline `test "..." { ... }` blocks with `bpc test <file.b+>` and builtin `assert(cond)`, generic `std/vec.b+` and `std/string.b+`, examples `generics.b+`, `defer.b+`, `inline_tests.b+`, E2E coverage.
- Callbacks and atomics: `func_addr(fn)` yields a callable code address for C callbacks (`qsort` via `ucrtbase.dll`), and `atomic_load`/`atomic_store`/`atomic_add`/`atomic_cas`/`atomic_fence` use hardware `lock`/`mfence` instructions on Windows and Linux x64 (single-threaded equivalents in the VM); examples `callbacks.b+` and `atomics.b+`, E2E coverage.
- FFI builtins `dll_open`, `dll_sym`, `c_call` (Windows x64: `LoadLibraryA`/`GetProcAddress`, up to 6 Win64 arguments) and isolated threads `thread_spawn`/`thread_join` (`CreateThread`/`WaitForSingleObject`), examples `ffi.b+` and `threads.b+`, E2E coverage.
- MIR optimizer enabled in `lower_checked`: local constant propagation/folding (binary, unary, casts with truncation), algebraic simplification, constant branch folding, unreachable block removal and dead pure-instruction elimination; unit tests in `bpc-mir`.
- Borrow checker for safe references: E0333 on conflicting `&T`/`&mut T` borrows, reads/writes/assignments through borrowed owners and double mutable borrows; E0334 when returning a reference to a local or letting a reference outlive its owner; borrows end at last use, reference parameters/globals may be returned; tests plus `examples/borrow.b+`.
- Pointer indexing `p[i]`: read/write at `i * sizeof(T)` without bounds checks in HIR/BIR/MIR/VM/x64, `examples/pointers.b+`.
- Raw pointers `*T`: parser, typechecker, `null` typed only for pointers, casts between pointers/refs/integers, `*p` deref, auto-deref for `p.field`, layout/sizeof = 8, VM/native tests and `examples/pointers.b+`.
- `read_i64()` stdin builtin: line with optional `-` and digits (`0` on EOF/error).
- Windows PE startup sets the console output code page to UTF-8 (`SetConsoleOutputCP(65001)`), so Cyrillic text renders correctly.
- Compile-time `sizeof`/`alignof` over `LayoutEngine` (structs, enums, arrays, scalars, refs, packed/aligned), `examples/sizeof.b+`.
- Memory/string builtins `mem_alloc`..`mem_write_i64`, `str_concat`, `i64_to_string` in resolver, HIR, typechecker, VM and native runtimes, plus `examples/memory_strings.b+` E2E coverage.
- File I/O builtins `file_open`, `file_read`, `file_write`, `file_close`, `file_size`, `file_exists`, `file_remove`, `read_file`, `write_file`, `append_file` across resolver, HIR, typechecker, VM and native x64 runtimes, `examples/file_io.b+`.
- Diagnostics fixes and `bpc fix <file> [-w|--write]`: safe fixes for parser errors (missing `)`/`]`/`}`), strict errors `E0402`/`E0403`/`E0405` and `E0315`, multi-round application, `fix [safe]` output, tests.
- Standard library lite: builtins `print_bool`, `strlen`, `strcmp`,
  `abs_i64`, `min_i64`, `max_i64` implemented in the resolver, HIR,
  typechecker, VM and native x64 runtimes (Windows and Linux), with static
  argument type checking, an `examples/stdlib.b+` E2E case, and empty string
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
  `examples/mixed_structs.b+` with E2E case.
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
- `examples/references.b+` and `examples/floats.b+` E2E cases (19 per target).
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
  transition, with guarded chains and cycle back-edges (`always.b+`).
- PLAN programs may declare `entry main`; its body runs before the machine
  starts (`prelude.b+`).
- Multiple guarded `on` handlers for the same event are tried in declaration
  order; the first passing guard wins (`guards_chain.b+`).
- Bounds checks for fixed-size arrays `[N]T`: every access verifies
  `0 <= index < N`. Out-of-range accesses print
  `panic: index out of bounds` and exit with code `134`.
- Runtime helper `bpc_bounds_check` in both the Windows and Linux runtimes.
- E2E case `bounds` (`examples/bounds.b+`).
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

- Textual `bir_bplus_frontend` and its fallback. `.b+` is compiled only through
  the verified pipeline; a pipeline failure is now a compile error instead of a
  silent switch to the legacy path.

## [0.1.0] - 2026-11-08

### Added

- Self-contained `bpc` compiler for B+ (`.b+`) programs.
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
