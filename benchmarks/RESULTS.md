# B+ benchmark results

Generated: 2026-11-14 12:33  
Compiler: `bpc 0.2.2`  
1 warm-up run(s) discarded, 5 measured run(s) per cell.  
Wall-clock of the whole process (startup and printing included), milliseconds.

## Environment

| Item | Value |
|------|-------|
| CPU | Intel(R) Xeon(R) CPU E5-2696 v4 @ 2.20GHz |
| Cores / threads | 22 / 44 |
| RAM | 31.8 GB |
| OS | Майкрософт Windows 10 Домашняя 10.0.19045 |
| B+ | `bpc 0.2.2` (no optimization flags: 0.2.2 has none) |
| C | `zig cc -O3` / `0.14.1` |
| C++ | `zig c++ -O3 -std=c++17` / `0.14.1` |
| Zig | `0.14.1`, `-O ReleaseFast` |
| Rust | `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `-O` |
| Python | `Python 3.12.8`, CPython |

C and C++ use the bundled Zig toolchain (LLVM) because no gcc/clang/MSVC is
installed on the machine. Both are still compiled with full `-O3`, so they are
not handicapped; the numbers are simply LLVM -O3. Python is CPython without
PyPy, that is the honest baseline for the language.

## Summary

Average time in milliseconds, lower is better. `-` means the language has no
implementation of that benchmark.

| Benchmark | B+ | C | C++ | Zig | Rust | Python |
|-----------|------:|------:|------:|------:|------:|------:|
| `collatz` | 2,615.3 | 157.3 | 154.3 | 415.4 | 140.5 | 27,582.5 |
| `fib` | 28.2 | 17.3 | 15.8 | 14.1 | 16.2 | 632.0 |
| `loop_sum` | 229.4 | 28.8 | 30.1 | 29.2 | 30.1 | 4,764.7 |
| `matmul` | 9.6 | 7.5 | 7.2 | 5.6 | 12.4 | 148.2 |
| `sieve` | 6.9 | 8.0 | 7.3 | 5.9 | 8.4 | 49.2 |
| `sort` | 39.4 | 10.0 | 9.2 | 7.5 | 9.4 | 1,131.5 |

## Relative to C

`Nx` = average time divided by the C average (`1.00x` = as fast as C,
`10.00x` = ten times slower). `-` means no implementation or no C baseline.

| Benchmark | B+ | C++ | Zig | Rust | Python |
|-----------|---:|----:|----:|-----:|-------:|
| `collatz` | 16.62x | 0.98x | 2.64x | 0.89x | 175.32x |
| `fib` | 1.63x | 0.91x | 0.82x | 0.93x | 36.44x |
| `loop_sum` | 7.98x | 1.05x | 1.02x | 1.05x | 165.72x |
| `matmul` | 1.28x | 0.96x | 0.75x | 1.65x | 19.74x |
| `sieve` | 0.86x | 0.92x | 0.74x | 1.05x | 6.15x |
| `sort` | 3.95x | 0.92x | 0.75x | 0.94x | 113.28x |

## `collatz`

Output (all languages): `525`

| Language | Average (ms) | Min (ms) | Max (ms) | Spread |
|----------|-------------:|---------:|---------:|-------:|
| B+ | 2,615.3 | 2,608.4 | 2,626.0 | 0.7% |
| C | 157.3 | 151.0 | 169.0 | 11.9% |
| C++ | 154.3 | 152.5 | 156.7 | 2.8% |
| Zig | 415.4 | 412.2 | 418.5 | 1.5% |
| Rust | 140.5 | 138.7 | 144.4 | 4.1% |
| Python | 27,582.5 | 24,632.2 | 33,589.2 | 36.4% |

## `fib`

Output (all languages): `2178309`

| Language | Average (ms) | Min (ms) | Max (ms) | Spread |
|----------|-------------:|---------:|---------:|-------:|
| B+ | 28.2 | 26.2 | 29.9 | 14.0% |
| C | 17.3 | 15.5 | 22.7 | 46.6% |
| C++ | 15.8 | 14.8 | 17.3 | 17.3% |
| Zig | 14.1 | 13.9 | 14.8 | 6.6% |
| Rust | 16.2 | 15.5 | 17.4 | 12.2% |
| Python | 632.0 | 607.7 | 675.8 | 11.2% |

## `loop_sum`

Output (all languages): `960000117`

| Language | Average (ms) | Min (ms) | Max (ms) | Spread |
|----------|-------------:|---------:|---------:|-------:|
| B+ | 229.4 | 217.2 | 242.7 | 11.8% |
| C | 28.8 | 27.9 | 30.0 | 7.4% |
| C++ | 30.1 | 29.2 | 31.6 | 8.4% |
| Zig | 29.2 | 28.0 | 31.5 | 12.6% |
| Rust | 30.1 | 29.0 | 31.8 | 9.7% |
| Python | 4,764.7 | 4,540.0 | 4,971.5 | 9.5% |

## `matmul`

Output (all languages): `1572090`

| Language | Average (ms) | Min (ms) | Max (ms) | Spread |
|----------|-------------:|---------:|---------:|-------:|
| B+ | 9.6 | 9.1 | 10.2 | 12.3% |
| C | 7.5 | 7.0 | 8.7 | 25.2% |
| C++ | 7.2 | 6.4 | 7.7 | 21.4% |
| Zig | 5.6 | 5.4 | 6.0 | 11.1% |
| Rust | 12.4 | 7.8 | 25.4 | 227.3% |
| Python | 148.2 | 140.3 | 161.2 | 14.9% |

## `sieve`

Output (all languages): `5133`

| Language | Average (ms) | Min (ms) | Max (ms) | Spread |
|----------|-------------:|---------:|---------:|-------:|
| B+ | 6.9 | 6.2 | 8.5 | 37.6% |
| C | 8.0 | 7.5 | 8.8 | 17.8% |
| C++ | 7.3 | 5.7 | 8.9 | 55.1% |
| Zig | 5.9 | 5.8 | 6.1 | 5.0% |
| Rust | 8.4 | 7.9 | 9.5 | 19.5% |
| Python | 49.2 | 45.2 | 52.4 | 15.8% |

## `sort`

Output (all languages): `627399385`

| Language | Average (ms) | Min (ms) | Max (ms) | Spread |
|----------|-------------:|---------:|---------:|-------:|
| B+ | 39.4 | 35.7 | 45.0 | 25.9% |
| C | 10.0 | 8.5 | 11.9 | 39.8% |
| C++ | 9.2 | 8.8 | 9.4 | 7.3% |
| Zig | 7.5 | 7.0 | 8.4 | 20.0% |
| Rust | 9.4 | 9.2 | 9.9 | 7.1% |
| Python | 1,131.5 | 1,079.1 | 1,181.0 | 9.4% |

## Notes and caveats

- `Spread` is `(max - min) / min` over the measured runs. Large spreads mean
  the machine was noisy during that measurement, not that the language is
  unstable; re-run before trusting a difference smaller than the spread.
- Every benchmark prints a single integer checksum. The runner compares the
  printed output of all languages and flags `(!)` when they disagree. A row
  with `(!)` is not a valid comparison and must be fixed first.
- B+ bounds-checks every array access through a runtime call
  (`bpc_bounds_check`). That is deliberate and is part of the measured cost.
- B+ has no optimizer in 0.2.2: no inlining, no loop transformations, no
  constant folding across statements. C, C++, Zig and Rust above all have
  LLVM -O3; the gap is mostly that, plus the bounds checks.
- Registry and console output are not part of the timed region of interest, but
  they are inside the measured process lifetime; that matters only for the
  fastest cells (`fib`), where startup dominates.

## Stage 5 optimizer (2026-12-19)

Baseline = previous pass pipeline with no MIR range/strength/branch/chain/memory/
inline passes and without proven-nonnegative offset hints. Optimized = current
Stage 5 pipeline. Both binaries compiled the same benchmark sources and produced
identical output (matmul: `1572090`, `sieve`: `5133`). Timings are
wall-clock milliseconds on the local Windows host; stage timings are noisy, so
the repeated-workload column runs each benchmark body 30 times in one process.

| Benchmark | Whole process, 31 runs (base -> opt) | Repeated x30, 7 runs (base -> opt) | Speedup (repeated) |
|-----------|-------------------------------------|-------------------------------------|--------------------|
| `matmul` | 11.74 -> 11.15 avg (9.99 -> 9.83 min) | 73.78 -> 64.68 avg | 1.14x |
| `sieve` | 10.08 -> 10.65 avg (9.04 -> 9.13 min) | 33.11 -> 30.84 avg | 1.07x |

Whole-process numbers are dominated by process startup and run-to-run noise;
the repeated workload amortizes startup and shows the compute-path gain.

## Stage 6 hybrid LLVM pipeline (2026-12-19)

Modes compared on the same host for `benchmarks/matmul.bplus` and
`benchmarks/sieve.bplus` (all produce identical checksums, `1572090` and `5133`):

1. **baseline** - native image built by a pre-Stage-5 compiler binary (no MIR
   range/strength/branch/chain/memory/inline passes).
2. **native + Stage 5** - native image built by the current compiler after the
   full Stage 5 MIR pipeline (`--backend=native`).
3. **hybrid LLVM** - `MIR (Stage 5) -> annotated LLVM IR -> clang -O3 -march=native`.

31 measured runs per cell, wall-clock of the executable process in milliseconds.
The host has no `clang`/`llc` in `PATH`, so the hybrid column could not be
timed here; `bpc emit-llvm` output was verified textually instead (triple,
`define i32 @main`, runtime helpers, `nounwind willreturn`, `range(...)`,
`nsw`/`nuw`, `!range`, `noalias`, `!alias.scope`).

| Benchmark | Mode | Average (ms) | Min (ms) | Max (ms) | Speedup vs baseline (avg) |
|-----------|------|-------------:|---------:|---------:|--------------------------:|
| `matmul` | baseline | 18.81 | 11.32 | 169.47 | 1.00x |
| `matmul` | native + Stage 5 | 16.40 | 10.21 | 145.53 | 1.15x |
| `matmul` | hybrid LLVM | n/a (no clang/llc on host) | n/a | n/a | n/a |
| `sieve` | baseline | 12.84 | 9.30 | 86.17 | 1.00x |
| `sieve` | native + Stage 5 | 12.73 | 9.30 | 82.87 | 1.01x |
| `sieve` | hybrid LLVM | n/a (no clang/llc on host) | n/a | n/a | n/a |

The host was noisy (large max outliers), so the minimum and average columns
should be read together. `bpc run --release` selects the LLVM backend
automatically when `clang` is available and otherwise falls back to the native
Stage 5 backend, which is what the native numbers above measure.
