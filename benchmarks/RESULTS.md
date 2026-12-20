# B+ benchmark results

Generated: 2026-12-20 22:16  
Compiler: `bpc 1.0.0-dev`  
1 warm-up run(s) discarded, 7 measured run(s) per cell.  
Time is wall-clock of the whole process in milliseconds (startup and output included).  
Memory is the peak working set of the process in MiB, averaged over the measured runs.

## Environment

| Item | Value |
|------|-------|
| CPU | Intel(R) Xeon(R) CPU E5-2696 v4 @ 2.20GHz |
| Cores / threads | 22 / 44 |
| RAM | 31.9 GB |
| OS | Майкрософт Windows 10 Домашняя 10.0.19045 |
| B+ compiler | `bpc 1.0.0-dev`, `bpc run --release` |
| B+ backend | LLVM `bpc-llvm` (`clang -O3 -march=native`), auto-selected by `--release` |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -O` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B+ min (ms) | B+ median (ms) | B+ peak (MiB) | Rust min (ms) | Rust median (ms) | Rust peak (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `collatz` | `525` | 238.79 | 244.57 | 3.18 | 126.77 | 128.29 | 3.48 | 1.88x | 0.91x |
| `fib` | `2178309` | 4.07 | 4.61 | 3.19 | 5.19 | 6.12 | 3.48 | 0.78x | 0.91x |
| `field_stream` | `701245869` | 8.99 | 9.36 | 3.18 | 37.05 | 39.08 | 3.49 | 0.24x | 0.91x |
| `loop_sum` | `960000117` | 32.99 | 33.73 | 3.19 | 22.49 | 23.28 | 3.49 | 1.47x | 0.91x |
| `matmul` | `1572090` | 4.66 | 4.79 | 3.28 | 5.44 | 5.58 | 3.58 | 0.86x | 0.92x |
| `sieve` | `5133` | 5.02 | 5.34 | 3.39 | 5.62 | 5.78 | 3.54 | 0.89x | 0.96x |
| `sort` | `627399385` | 6.61 | 7.00 | 3.22 | 6.93 | 7.29 | 3.53 | 0.95x | 0.91x |

Time ratio = B+ min / Rust min (below 1.00 means B+ is faster).
Memory ratio = B+ peak / Rust peak (below 1.00 means B+ uses less memory).

## Notes and caveats

- Every benchmark prints a single integer checksum; the runner compares B+ and
  Rust output and marks a row with `(!)` on mismatch (the script exits 2).
- B+ programs are built with `bpc run --release`: the release pipeline runs
  the MIR optimizer, then `bpc-llvm` (`clang -O3 -march=native`) when clang
  is available, and otherwise falls back to the native x64 `bpc-backend`.
  The `B+ backend` and `LLVM probe` rows record which path was used; this
  run used: **LLVM backend (clang -O3 -march=native)**.
- Rust programs are built with `rustc -O`. Both sides use the same algorithms.
- `field_stream` exercises field views (`field ... @ offset`),
  `BitPlane<256>`, `~>` and `when`. Its Rust equivalent uses `[u8; 32]`
  byte loops because safe portable SIMD is not stable in Rust; the B+ side
  uses the language-level 256-bit `BitPlane` type.
- Peak working set is read from the process handle after exit via
  `GetProcessMemoryInfo`; it includes runtime startup overhead and is rounded
  only for display.
- Process startup (a few ms) is inside every timing and is significant for
  the fastest cells (`fib`).
- Earlier results in git history were produced with the removed Zig-era
  compiler and are not comparable with these numbers.
