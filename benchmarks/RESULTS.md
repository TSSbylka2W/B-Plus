# B-Plus benchmark results

Generated: 2026-12-21 17:13  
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
| B-Plus compiler | `bpc 1.0.0-dev`, `bpc run --release` |
| B-Plus backend | LLVM `bpc-llvm` (`clang -O3 -march=native`), auto-selected by `--release` |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -O` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak (MiB) | Rust min (ms) | Rust median (ms) | Rust peak (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 37.59 | 41.85 | 21.79 | 29.80 | 35.05 | 18.59 | 1.26x | 1.17x |
| `chacha20` | `2958336011` | 56.40 | 58.53 | 3.18 | 82.48 | 82.98 | 3.48 | 0.68x | 0.91x |
| `collatz` | `525` | 140.82 | 145.96 | 3.18 | 143.50 | 147.23 | 3.48 | 0.98x | 0.91x |
| `conv2d_stencil` | `2886370` | 30.55 | 31.19 | 3.57 | 38.94 | 39.38 | 3.83 | 0.78x | 0.93x |
| `fib` | `2178309` | 4.73 | 4.86 | 3.18 | 5.52 | 6.01 | 3.48 | 0.86x | 0.91x |
| `field_stream` | `701245869` | 9.71 | 10.95 | 3.18 | 39.91 | 42.01 | 3.48 | 0.24x | 0.91x |
| `hash_probe` | `32751545752` | 70.64 | 72.97 | 10.74 | 68.24 | 69.54 | 11.43 | 1.04x | 0.94x |
| `http_json_serde` | `1574608826` | 136.64 | 141.23 | 3.21 | 134.33 | 146.66 | 3.52 | 1.02x | 0.91x |
| `json_scan` | `299812917645950` | 31.08 | 31.75 | 3.18 | 56.82 | 59.99 | 3.49 | 0.55x | 0.91x |
| `loop_sum` | `960000117` | 23.86 | 24.51 | 3.18 | 24.58 | 25.44 | 3.48 | 0.97x | 0.91x |
| `lz_compress` | `986890884` | 49.21 | 50.03 | 7.25 | 46.33 | 47.08 | 7.93 | 1.06x | 0.91x |
| `matmul` | `1572090` | 4.81 | 5.01 | 3.27 | 4.61 | 6.12 | 3.57 | 1.04x | 0.92x |
| `matmul_large` | `805300217` | 69.13 | 72.18 | 8.75 | 131.34 | 137.01 | 9.42 | 0.53x | 0.93x |
| `nbody` | `166292` | 5.43 | 5.78 | 3.17 | 6.00 | 7.17 | 3.48 | 0.91x | 0.91x |
| `parallel_reduce` | `5759998178` | 9.26 | 9.77 | 3.19 | 9.70 | 11.89 | 3.57 | 0.96x | 0.89x |
| `sieve` | `5133` | 4.52 | 5.19 | 3.37 | 5.82 | 6.09 | 3.54 | 0.78x | 0.95x |
| `simd_hashmap` | `2685332941` | 111.52 | 117.96 | 20.74 | 135.77 | 152.70 | 21.42 | 0.82x | 0.97x |
| `sort` | `627399385` | 6.81 | 7.02 | 3.21 | 6.21 | 7.06 | 3.52 | 1.10x | 0.91x |
| `varint_decode` | `750005000000` | 6.05 | 6.63 | 5.60 | 7.52 | 8.34 | 6.28 | 0.80x | 0.89x |
| `work_stealing_queue` | `37784794377` | 20.20 | 20.32 | 3.20 | 20.01 | 20.72 | 3.57 | 1.01x | 0.90x |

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
  buffer per `str_concat`; the MIR `free_strings` pass inserts
  `mem_free` calls at the last use of each non-escaping temporary, so peak
  working set stays close to Rust's.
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
