# B-Plus benchmark results

Generated: 2026-12-21 08:43  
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
| `collatz` | `525` | 232.18 | 236.97 | 3.18 | 236.17 | 242.01 | 3.48 | 0.98x | 0.91x |
| `fib` | `2178309` | 5.71 | 6.16 | 3.17 | 5.84 | 6.47 | 3.49 | 0.98x | 0.91x |
| `field_stream` | `701245869` | 14.18 | 14.34 | 3.18 | 47.09 | 53.44 | 3.49 | 0.30x | 0.91x |
| `loop_sum` | `960000117` | 23.97 | 24.62 | 3.18 | 39.08 | 40.05 | 3.48 | 0.61x | 0.91x |
| `matmul` | `1572090` | 5.04 | 5.26 | 3.24 | 6.27 | 6.68 | 3.58 | 0.80x | 0.90x |
| `sieve` | `5133` | 6.82 | 7.62 | 3.39 | 5.96 | 6.83 | 3.54 | 1.14x | 0.96x |
| `sort` | `627399385` | 10.47 | 11.68 | 3.20 | 9.95 | 10.64 | 3.53 | 1.05x | 0.91x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak / Rust peak (below 1.00 means B-Plus uses less memory).

## `matmul_large` (separate run)

`matmul_large` multiplies two 512x512 flat `i64` matrices (checksum
`805300217`). It is not part of the table above because no Rust counterpart
was run in this pass. On 2026-12-21 with the default MIR optimizer (1D loop
tiling disabled) and `compare.ps1 -Filter matmul_large -NoRust -Runs 15`:
B-Plus min 55.91 ms, median 59.33 ms, peak working set 8.79 MiB.

The previous 1D strip-mining pass was measured in an interleaved A/B run of
the same compiler (20 alternating rounds, identical checksum) at 63.76 ms
median ON versus 58.94 ms OFF, about 8% slower. It is now disabled in the
default `optimize_program`; the pass remains test-only. The 2D/3D tile with
loop interchange is not implemented.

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