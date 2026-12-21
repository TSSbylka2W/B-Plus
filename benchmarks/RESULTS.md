# B-Plus benchmark results

Generated: 2026-12-21 13:15  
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
| `chacha20` | `2958336011` | 113.82 | 123.44 | 3.22 | 112.01 | 117.72 | 3.52 | 1.02x | 0.91x |
| `collatz` | `525` | 232.89 | 238.46 | 3.21 | 231.86 | 244.85 | 3.52 | 1.00x | 0.91x |
| `fib` | `2178309` | 6.24 | 6.58 | 3.21 | 6.90 | 7.28 | 3.52 | 0.90x | 0.91x |
| `field_stream` | `701245869` | 14.59 | 15.71 | 3.21 | 47.26 | 48.55 | 3.52 | 0.31x | 0.91x |
| `hash_probe` | `32751545752` | 92.53 | 101.06 | 10.78 | 94.55 | 102.23 | 11.47 | 0.98x | 0.94x |
| `json_scan` | `299812917645950` | 76.75 | 77.89 | 3.21 | 99.89 | 101.19 | 3.52 | 0.77x | 0.91x |
| `loop_sum` | `960000117` | 24.03 | 25.68 | 3.22 | 42.18 | 42.56 | 3.51 | 0.57x | 0.92x |
| `matmul` | `1572090` | 4.99 | 5.61 | 3.27 | 6.81 | 7.20 | 3.60 | 0.73x | 0.91x |
| `matmul_large` | `805300217` | 56.29 | 59.32 | 8.79 | 106.42 | 108.56 | 9.46 | 0.53x | 0.93x |
| `nbody` | `166292` | 6.20 | 6.99 | 3.20 | 7.84 | 8.13 | 3.52 | 0.79x | 0.91x |
| `parallel_reduce` | `5759998178` | 8.71 | 9.83 | 3.22 | 15.34 | 15.85 | 3.61 | 0.57x | 0.89x |
| `sieve` | `5133` | 6.40 | 6.82 | 3.42 | 6.12 | 6.56 | 3.58 | 1.05x | 0.96x |
| `sort` | `627399385` | 9.81 | 11.73 | 3.23 | 10.02 | 10.74 | 3.56 | 0.98x | 0.91x |
| `varint_decode` | `750005000000` | 7.55 | 9.07 | 5.64 | 11.39 | 12.06 | 6.32 | 0.66x | 0.89x |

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
- `matmul_large` multiplies two 512x512 flat `i64` matrices. An interleaved
  A/B run of the same compiler with MIR loop tiling ON and OFF (20 alternating
  rounds, identical checksum) measured tiling ON at 63.76 ms median versus
  58.94 ms OFF, so the current tiling pass makes this benchmark about 8% slower.
- The `sieve` Rust minimum (2.34 ms against a 6.21 ms median) is a single
  outlier; the ratio is reported as measured and is not representative.
- Earlier results in git history were produced with the removed Zig-era
  compiler and are not comparable with these numbers.
