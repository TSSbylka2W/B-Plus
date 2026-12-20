# B-Plus benchmark results

Generated: 2026-12-21 01:52  
Compiler: `bpc 1.0.0-dev`  
1 warm-up run(s) discarded, 7 measured run(s) per cell.  
Time is wall-clock of the whole process in milliseconds (startup and output included).  
Memory is the peak working set of the process in MiB, averaged over the measured runs.

## Environment

| Item | Value |
|------|-------|
| CPU | AMD Ryzen 7 7730U with Radeon Graphics |
| Cores / threads | 8 / 16 |
| RAM | 15.4 GB |
| OS | Майкрософт Windows 10 Домашняя 10.0.19045 |
| B-Plus compiler | `bpc 1.0.0-dev`, `bpc run --release` |
| B-Plus backend | LLVM `bpc-llvm` (`clang -O3 -march=native`), auto-selected by `--release` |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -O` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak (MiB) | Rust min (ms) | Rust median (ms) | Rust peak (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `collatz` | `525` | 234.57 | 243.18 | 3.19 | 249.97 | 258.38 | 3.49 | 0.94x | 0.91x |
| `fib` | `2178309` | 5.43 | 6.33 | 3.18 | 6.09 | 7.07 | 3.49 | 0.89x | 0.91x |
| `field_stream` | `701245869` | 13.39 | 14.23 | 3.19 | 48.34 | 56.42 | 3.49 | 0.28x | 0.91x |
| `loop_sum` | `960000117` | 24.34 | 24.91 | 3.19 | 39.74 | 44.66 | 3.49 | 0.61x | 0.91x |
| `matmul` | `1572090` | 5.51 | 5.75 | 3.25 | 6.02 | 6.88 | 3.59 | 0.91x | 0.91x |
| `sieve` | `5133` | 5.82 | 6.33 | 3.39 | 5.99 | 7.02 | 3.55 | 0.97x | 0.96x |
| `sort` | `627399385` | 10.30 | 11.03 | 3.21 | 10.33 | 11.67 | 3.53 | 1.00x | 0.91x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak / Rust peak (below 1.00 means B-Plus uses less memory).

## Notes and caveats

- Every benchmark prints a single integer checksum; the runner compares B-Plus and
  Rust output and marks a row with `(!)` on mismatch (the script exits 2).
- B-Plus programs are built with `bpc run --release`: the release pipeline runs
  the MIR optimizer, then `bpc-llvm` (`clang -O3 -march=native`) when clang
  is available, and otherwise falls back to the native x64 `bpc-backend`.
  The `B-Plus backend` and `LLVM probe` rows record which path was used; this
  run used: **LLVM backend (clang -O3 -march=native)**.
- Rust programs are built with `rustc -O`. Both sides use the same algorithms.
- `field_stream` exercises field views (`field ... @ offset`),
  `BitPlane<256>`, `~>` and `when`. Its Rust equivalent uses `[u8; 32]`
  byte loops because safe portable SIMD is not stable in Rust; the B-Plus side
  uses the language-level 256-bit `BitPlane` type.
- Peak working set is read from the process handle after exit via
  `GetProcessMemoryInfo`; it includes runtime startup overhead and is rounded
  only for display.
- Process startup (a few ms) is inside every timing and is significant for
  the fastest cells (`fib`).
- Earlier results in git history were produced with the removed Zig-era
  compiler and are not comparable with these numbers.
