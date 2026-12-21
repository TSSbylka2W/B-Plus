# B-Plus benchmark results

Generated: 2026-12-21 15:23  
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
| `arena_tree` | `1644519634` | 38.81 | 41.79 | 21.65 | 29.22 | 30.90 | 18.45 | 1.33x | 1.17x |
| `chacha20` | `2958336011` | 78.66 | 80.29 | 3.04 | 111.73 | 116.69 | 3.34 | 0.70x | 0.91x |
| `collatz` | `525` | 231.21 | 234.75 | 3.04 | 239.28 | 248.00 | 3.34 | 0.97x | 0.91x |
| `conv2d_stencil` | `2886370` | 32.66 | 33.02 | 3.43 | 47.00 | 48.82 | 3.69 | 0.69x | 0.93x |
| `fib` | `2178309` | 5.60 | 6.18 | 3.02 | 6.20 | 6.61 | 3.34 | 0.90x | 0.90x |
| `field_stream` | `701245869` | 13.85 | 14.64 | 3.03 | 47.58 | 48.19 | 3.34 | 0.29x | 0.91x |
| `hash_probe` | `32751545752` | 84.87 | 93.96 | 10.60 | 90.79 | 93.18 | 11.30 | 0.93x | 0.94x |
| `http_json_serde` | `1574608826` | 227.07 | 237.59 | 57.34 | 158.84 | 165.81 | 3.38 | 1.43x | 16.96x |
| `json_scan` | `299812917645950` | 75.67 | 77.66 | 3.04 | 97.67 | 100.84 | 3.35 | 0.77x | 0.91x |
| `loop_sum` | `960000117` | 24.42 | 24.78 | 3.04 | 39.12 | 42.95 | 3.34 | 0.62x | 0.91x |
| `lz_compress` | `986890884` | 57.34 | 58.52 | 7.11 | 57.60 | 64.13 | 7.79 | 1.00x | 0.91x |
| `matmul` | `1572090` | 4.89 | 5.55 | 3.06 | 6.44 | 6.97 | 3.43 | 0.76x | 0.89x |
| `matmul_large` | `805300217` | 54.58 | 56.74 | 8.61 | 108.03 | 111.01 | 9.28 | 0.51x | 0.93x |
| `nbody` | `166292` | 5.87 | 6.00 | 3.03 | 7.32 | 8.40 | 3.34 | 0.80x | 0.91x |
| `parallel_reduce` | `5759998178` | 4.83 | 5.02 | 3.04 | 11.09 | 13.01 | 3.43 | 0.44x | 0.89x |
| `sieve` | `5133` | 2.99 | 3.19 | 3.23 | 3.33 | 3.51 | 3.40 | 0.90x | 0.95x |
| `simd_hashmap` | `2685332941` | 118.92 | 122.30 | 20.61 | 142.40 | 146.20 | 21.28 | 0.84x | 0.97x |
| `sort` | `627399385` | 5.26 | 6.51 | 3.06 | 5.19 | 5.45 | 3.37 | 1.01x | 0.91x |
| `varint_decode` | `750005000000` | 4.25 | 4.42 | 5.46 | 5.91 | 7.30 | 6.14 | 0.72x | 0.89x |
| `work_stealing_queue` | `37784794377` | 23.44 | 32.60 | 3.06 | 30.93 | 33.98 | 3.43 | 0.76x | 0.89x |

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
- `conv2d_stencil` runs a 3x3 Gaussian stencil over a 160x160 flat `i64`
  grid for 1024 iterations with ping-pong buffers; `lz_compress` is an LZ77
  hash-chain encoder (32K buckets, chain depth 12, max match 32) over a
  256 KiB buffer; `simd_hashmap` is a SwissTable-style map using 16-byte
  groups and `scan_eq` for control-byte and empty-slot probing.
- `arena_tree` builds, traverses, prunes (every 7th node) and refills a
  500k-node binary tree four times on `std/arena.bplus` (O(1) free-list,
  generational handles). Its Rust side uses the same free-list arena over
  `Vec`. `work_stealing_queue` submits 512 uneven tasks to
  `std/sync.bplus`'s 8-worker pool (shared atomic add pulls tasks); its
  Rust side uses 8 threads with one shared atomic counter.
- `http_json_serde` builds a small JSON object, validates/parses it via
  `std/json.bplus`, wraps it in an HTTP response and inspects status,
  header and body. B-Plus strings are concatenated by allocating a new
  buffer per `str_concat` and the LLVM runtime does not free those
  temporaries, so its peak working set (~57 MiB) is much higher than Rust's;
  this is a runtime string-allocation limitation, not a hidden optimization.
- Peak working set is read from the process handle after exit via
  `GetProcessMemoryInfo`; it includes runtime startup overhead and is rounded
  only for display.
- Process startup (a few ms) is inside every timing and is significant for
  the fastest cells (`fib`).
- `matmul_large` multiplies two 512x512 flat `i64` matrices. An interleaved
  A/B run of the same compiler with MIR loop tiling ON and OFF (20 alternating
  rounds, identical checksum) measured tiling ON at 63.76 ms median versus
  58.94 ms OFF, so the current tiling pass makes this benchmark about 8% slower.
- `collatz` is close to Rust and its ratio fluctuates around 1.0x
  (0.97-1.13x) between runs; the table reports the measured values for this run.
- Earlier results in git history were produced with the removed Zig-era
  compiler and are not comparable with these numbers.
