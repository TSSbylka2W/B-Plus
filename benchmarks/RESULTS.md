# B+ benchmark results

Updated: 2026-12-20. Earlier entries for `bpc 0.2.2` (Zig era) are historical
and no longer describe the current compiler.

## Environment

| Item | Value |
|------|-------|
| CPU | Intel(R) Xeon(R) CPU E5-2696 v4 @ 2.20GHz (AVX2, BMI2, AES, POPCNT) |
| OS | Windows 10 10.0.19045 |
| Compiler | workspace `bpc 1.0.0-dev` from `target\debug\bpc.exe` |
| Native backend | x64 emitter, `bpc run --release` |
| Rust baseline | `rustc 1.100.1`, `-O` (no `-C target-cpu=native`) |
| Method | 1 warm-up run discarded, best and median of 7 runs, wall-clock of the process in ms |
| Algorithm parity | `benchmarks/rust/fib.rs` was changed to the iterative algorithm used by `fib.bplus`; all other pairs already matched |

Run the same measurements with `benchmarks/run.ps1 -Bpc target\debug\bpc.exe`.

## Main benchmarks

Lower is better. B+ and Rust sources compute the same checksum (verified).

| Benchmark | Output | B+ min | B+ median | Rust min | Rust median | B+ / Rust (min) |
|-----------|--------|-------:|----------:|---------:|------------:|----------------:|
| `collatz` | 525 | 560.06 | 582.77 | 133.61 | 139.25 | 4.19x |
| `fib` | 2178309 | 6.21 | 6.98 | 5.69 | 7.60 | 1.09x |
| `loop_sum` | 960000117 | 37.82 | 41.10 | 24.33 | 25.06 | 1.55x |
| `matmul` | 1572090 | 7.97 | 9.35 | 6.59 | 8.52 | 1.21x |
| `sieve` | 5133 | 6.66 | 7.24 | 7.00 | 9.28 | 0.95x |
| `sort` | 627399385 | 13.74 | 14.49 | 7.88 | 8.72 | 1.74x |

What the numbers say honestly:

- B+ is faster than Rust on `sieve` in this run (6.66 vs 7.00 ms min).
- `fib` is near parity (1.09x) and is dominated by process startup.
- `collatz` is still 4.2x slower; the inner loop has unpredictable branches and
  B+ does not yet have a branchless/BDD lowering for them.
- `loop_sum` improved from 60.28 ms to 37.82 ms in this increment (see below)
  and remains 1.55x slower than Rust.
- `sort` is 1.74x slower (bounds checks and loop structure).

## Vector kernel

`vkern.bplus` applies 2000 rounds of `((v + seed) ^ (v & mask)) | (v - seed)`
over 1024 `u8x32` values, then prints the sum of one resulting vector (`7568`).

| Implementation | Output | Min (ms) | Median (ms) |
|----------------|--------|---------:|------------:|
| B+ `bpc run --release` | 7568 | 13.78 | 14.76 |
| Rust explicit AVX2 (`std::arch`) | 7568 | 8.54 | 10.84 |
| Rust safe scalar-looking loop (LLVM auto-vectorized) | 7568 | 10.57 | 11.14 |

Disassembly of the B+ binary contains `vpaddb`, `vpand`, `vpxor`, `vpsubb`,
`vpor` on `ymm` registers in the hot loop. The native backend checks CPUID and
XGETBV at block entry and dispatches to an AVX2 body or an SSE2 fallback; this
host takes the AVX2 path. B+ is ~1.6x slower than hand-written Rust AVX2
because slot copies around the expression are only partly fused.

## Incremental improvements measured in this pass

- **Slot-copy forwarding** (`crates/bpc-mir/src/opt_slot_copy.rs`): on
  `vkern.bplus` the same-output kernel went from 24.67 ms (forwarding disabled
  for comparison) to 14.29 ms, ~1.7x. A latent bug in the AVX2 `copy_block`
  path (32-byte copies emitted as two overlapping 32-byte moves) was found
  while validating this pass and fixed; before the fix the non-forwarded and
  forwarded kernels produced the wrong checksum (`3857` instead of `7568`).
- **Non-negative constant division** (`crates/bpc-backend/src/emit_div.rs`):
  when MIR range analysis proves the dividend non-negative, division and
  remainder by a positive constant skip the signed magic correction and use
  logical shifts. `loop_sum` went from 60.28 ms to 37.82 ms min.

## Roadmap status

Implemented in the compiler today:

- `u8x16/u8x32/i8x32/u16x8/u32x4/u64x2` vector types with `+ - ^ & |` and casts
  between same-size vectors and arrays, runtime AVX2/SSE2 dispatch, per-block
  vector cache.
- CMOV lowering for simple conditional selects in the native backend.
- CPUID/XGETBV feature detection.
- MIR copy propagation, single-def copy coalescing, assignment coalescing into
  the defining instruction, slot-copy forwarding.
- Proven non-negative ranges used for bounds-check elision and division.

Not implemented yet (no benchmark rows are invented for them):

- `Field<T, N>` / `field` declaration with `E0467` bounds error and zero-copy
  `view`.
- `BitPlane<N>` type and bit-plane operations.
- `~>` pipeline operator and Stream Fusion (YMM tiling/register pressure,
  masked tails).
- `when { cond => value, _ => value }` tables and exhaustiveness checks.
- BDD synthesis for light branches and cold-branch thresholds.
- Default SoA layout for internal struct arrays.
- `VPSHUFB` lookup synthesis, `VPTEST` zero-skip, `VPGATHERDD` lowering.
- LLVM proof propagation additions: `fastcc`, `@llvm.assume`, `align 64`,
  `willreturn` on all emitted functions, `-mcpu=native` in `--release`.
- `POPCNT`/`PDEP` builtins and `std/succinct.bplus` rank/select.
- `Bijection<A, B>`, SIMD DFA parser, polyhedral/port-aware scheduling.

## Historical notes

- The old `bpc 0.2.2` table (B+ vs C/C++/Zig/Python, where B+ had no optimizer)
  was measured with the removed Zig implementation; keep it only as history in
  git, not as a current comparison.
- Earlier Stage 5/6 notes described the first MIR optimizer and LLVM hybrid
  experiments; those passes are still present and are part of the current
  pipeline.
- B+ still bounds-checks array access unless range analysis proves it safe.
- Process startup (a few ms) is inside every timing.
