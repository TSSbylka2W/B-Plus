# B-Plus benchmark results

Generated: 2026-12-22 11:53
Compiler: `bpc 1.0.0-dev`
1 warm-up run(s) discarded, 7 measured run(s) per cell.
Time is wall-clock of the whole process in milliseconds (startup and output included).
Peak RSS is the maximum peak working set of the process in MiB observed over the measured runs.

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

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 34.40 | 35.96 | 18.05 | 24.67 | 25.79 | 18.61 | 1.39x | 0.97x |
| `astar_grid` | `2560704788` | 72.54 | 76.11 | 3.20 | 73.29 | 74.33 | 4.89 | 0.99x | 0.65x |
| `chacha20` | `2958336011` | 83.51 | 84.68 | 3.20 | 81.06 | 82.28 | 3.50 | 1.03x | 0.91x |
| `collatz` | `525` | 165.19 | 166.15 | 3.20 | 131.85 | 165.90 | 3.50 | 1.25x | 0.91x |
| `conv2d_stencil` | `2886370` | 17.83 | 18.13 | 3.59 | 25.92 | 28.42 | 3.90 | 0.69x | 0.92x |
| `fib` | `2178309` | 3.04 | 3.41 | 3.18 | 3.64 | 3.97 | 3.50 | 0.84x | 0.91x |
| `field_stream` | `701245869` | 5.50 | 6.19 | 3.19 | 26.19 | 28.05 | 3.50 | 0.21x | 0.91x |
| `hash_probe` | `32751545752` | 51.87 | 63.33 | 10.76 | 49.30 | 50.61 | 11.46 | 1.05x | 0.94x |
| `http_json_serde` | `1574608826` | 85.22 | 89.00 | 3.21 | 85.41 | 87.88 | 3.54 | 1.00x | 0.91x |
| `json_scan` | `299812917645950` | 41.59 | 41.76 | 3.20 | 53.16 | 53.87 | 3.51 | 0.78x | 0.91x |
| `loop_sum` | `960000117` | 13.58 | 14.03 | 3.20 | 21.74 | 22.56 | 3.50 | 0.62x | 0.91x |
| `lz_compress` | `986890884` | 30.93 | 31.78 | 7.27 | 29.30 | 29.51 | 7.96 | 1.06x | 0.91x |
| `matmul` | `1572090` | 2.82 | 3.29 | 3.22 | 3.34 | 3.67 | 3.59 | 0.84x | 0.90x |
| `matmul_large` | `805300217` | 30.35 | 30.94 | 8.77 | 59.16 | 59.97 | 9.44 | 0.51x | 0.93x |
| `mpmc_pipeline` | `1787346045` | 52.95 | 56.54 | 3.23 | 63.43 | 81.08 | 3.63 | 0.83x | 0.89x |
| `nbody` | `166292` | 3.62 | 4.25 | 3.20 | 4.85 | 5.06 | 3.50 | 0.75x | 0.91x |
| `parallel_reduce` | `5759998178` | 6.22 | 6.83 | 3.22 | 8.99 | 9.38 | 3.59 | 0.69x | 0.90x |
| `raytrace_bvh` | `2736244203` | 76.74 | 81.14 | 3.97 | 162.33 | 165.07 | 4.88 | 0.47x | 0.81x |
| `regex_dfa` | `2069872706` | 75.83 | 77.34 | 10.83 | 77.01 | 79.67 | 11.52 | 0.98x | 0.94x |
| `sha256_blocks` | `3455258826` | 44.82 | 47.58 | 3.20 | 47.81 | 50.83 | 3.50 | 0.94x | 0.91x |
| `sieve` | `5133` | 5.22 | 6.11 | 3.39 | 6.09 | 6.94 | 3.56 | 0.86x | 0.95x |
| `simd_hashmap` | `2685332941` | 191.03 | 228.94 | 20.76 | 270.61 | 289.87 | 21.45 | 0.71x | 0.97x |
| `sobel_blur_simd` | `597058509` | 18.08 | 19.21 | 14.99 | 22.36 | 23.18 | 15.67 | 0.81x | 0.96x |
| `sort` | `627399385` | 10.20 | 10.73 | 3.23 | 9.35 | 10.09 | 3.55 | 1.09x | 0.91x |
| `varint_decode` | `750005000000` | 7.41 | 8.17 | 5.62 | 10.57 | 11.98 | 6.31 | 0.70x | 0.89x |
| `work_stealing_queue` | `37784794377` | 55.06 | 59.11 | 3.23 | 55.26 | 57.01 | 3.59 | 1.00x | 0.90x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 17.98 | 12.90 | 1,334.75 | 1,860.89 |
| `astar_grid` | queries | 200 | 131,072 | 380,527.00 | 371,665.50 | 1.72 | 1.76 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 211.69 | 205.71 | 302.32 | 311.13 |
| `collatz` | starts | 999,999 | 0 | 166.15 | 165.90 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 0.71 | 1.11 | 112,778.75 | 71,950.82 |
| `fib` | call | 1 | 0 | 3,412,300.00 | 3,972,600.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 2.06 | 9.35 | 15,496.62 | 3,422.72 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 253.33 | 202.43 | 631.59 | 790.39 |
| `http_json_serde` | requests | 50,000 | 0 | 1,780.06 | 1,757.59 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 16.70 | 21.55 | 2,873.49 | 2,227.45 |
| `loop_sum` | iterations | 20,000,000 | 0 | 0.70 | 1.13 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 30.31 | 28.14 | 32.99 | 35.54 |
| `matmul` | FMAs | 262,144 | 98,304 | 12.56 | 14.01 | 29.85 | 26.77 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.23 | 0.45 | 203.34 | 104.90 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 282.72 | 405.42 | 28.30 | 19.73 |
| `nbody` | pairs | 48,000 | 640,000 | 88.56 | 105.43 | 150.56 | 126.47 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.43 | 0.59 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 1,352.35 | 2,751.12 | 27.11 | 13.33 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 9.22 | 9.50 | 108.47 | 105.29 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 725.95 | 775.61 | 88.16 | 82.52 |
| `sieve` | integers | 50,000 | 400,008 | 122.27 | 138.81 | 65.43 | 57.63 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 61.32 | 77.64 | 82.44 | 65.11 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 18.32 | 22.10 | 655.19 | 542.90 |
| `sort` | elements | 4,000 | 32,000 | 2,682.50 | 2,523.10 | 2.98 | 3.17 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 8.17 | 11.98 | 367.04 | 250.45 |
| `work_stealing_queue` | tasks | 512 | 0 | 115,445.90 | 111,355.66 | - | - |

## Workload metadata

| Benchmark | Unit | Units | Bytes | Workload definition |
|-----------|------|------:|------:|---------------------|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 4 rounds x 500000 node allocations x 24-byte Node |
| `astar_grid` | queries | 200 | 131,072 | 200 A* queries on a 128x128 i64 weight grid (16384 weights x 8 B) |
| `chacha20` | blocks | 400,000 | 25,600,000 | 400000 ChaCha20 blocks x 64-byte state |
| `collatz` | starts | 999,999 | 0 | Collatz chains for n = 1..999999 (compute only) |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1024 iterations x 158 x 158 stencil cells x (9 reads + 1 write) x 8 B |
| `fib` | call | 1 | 0 | one iterative fib(32) call |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3000000 iterations x 32-byte packet/bitplane |
| `hash_probe` | queries | 250,000 | 40,000,000 | 250000 binary searches x 20 probes x 8-byte read |
| `http_json_serde` | requests | 50,000 | 0 | 50000 JSON build/parse/HTTP-response cycles with variable-size strings |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 2500000 iterations x (32-byte scan_eq + 16-byte shuffle_lut) |
| `loop_sum` | iterations | 20,000,000 | 0 | 20000000 iterations of sum += (i*i) % 97 (compute only) |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 4 rounds x 262144-byte input buffer |
| `matmul` | FMAs | 262,144 | 98,304 | 64^3 multiply-adds; dataset = 3 matrices x 64^2 x 8 B |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 512^3 multiply-adds; dataset = 3 matrices x 512^2 x 8 B |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 200000 i64 values produced and transformed by 4 producer and 4 consumer threads over a bounded 1024-slot MPMC channel |
| `nbody` | pairs | 48,000 | 640,000 | 4000 steps x 12 ordered pairs; state = 5 f64 arrays x 4 particles x 8 B per step |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 8 workers x 2000000 reduction iterations (compute only) |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 60000 rays against an 8192-triangle BVH; workload bytes = 2200000-byte scene/BVH workspace |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 8388608 input bytes scanned by a parsed regex DFA |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 65536 SHA-256 compression calls on 64-byte blocks |
| `sieve` | integers | 50,000 | 400,008 | sieve up to 50000 over a 50001-entry i64 array |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 1M inserts, 2M lookups, 333334 removals and 200k insert/lookup pairs over 16-byte-group ctrl and table buffers (2 MiB + 16 MiB) |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | Sobel over 1024x1024 pixels after horizontal/vertical blur; dataset = three 2048x1024 i16 buffers |
| `sort` | elements | 4,000 | 32,000 | insertion sort of 4000 i64 values |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 1000000 3-byte varints decoded from a 3000000-byte payload |
| `work_stealing_queue` | tasks | 512 | 0 | 512 uneven compute tasks submitted to an 8-worker pool |

## Notes and caveats

- Every benchmark prints a single integer checksum; the runner compares B-Plus and
  Rust output and marks a row with `(!)` on mismatch (the script exits 2).
- B-Plus programs are built with `bpc run --release`: the release pipeline runs
  the MIR optimizer, then `bpc-llvm` (`clang -O3 -march=native`) when clang
  is available, and otherwise falls back to the native x64 `bpc-backend`.
  The `B-Plus backend` and `LLVM probe` rows record which path was used; this
  run used: **LLVM backend (clang -O3 -march=native)**.
- Rust programs are built with `rustc -O`. Both sides implement the same
  workload and must print the same single-integer checksum.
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
- `regex_dfa` parses a regular expression with a recursive-descent
  parser, builds a Thompson NFA, converts it to a DFA by subset
  construction and scans an 8 MiB deterministic input; its Rust mirror
  performs the same parser/NFA/DFA construction and byte scan.
- `raytrace_bvh` traces 60000 rays against an 8192-triangle terrain
  BVH using exact integer fixed-point geometry (no floating point), so
  the B-Plus and Rust programs produce bit-identical checksums.
- `sobel_blur_simd` runs a separable 3x3 box blur and Sobel Gx/Gy on
  a padded 2048x1024 `i16` image; the B-Plus side uses `i16x16`
  vector operations, while the Rust mirror uses scalar loops that LLVM
  may auto-vectorize.
- `astar_grid` runs 200 A* queries with a binary min-heap, lazy
  deletion and a Manhattan heuristic on a 128x128 weighted grid with
  deterministic obstacles.
- `sha256_blocks` compresses 65536 deterministic 64-byte blocks with
  standard SHA-256; it is the explicit substitute for an AVX2 Base64
  benchmark, because B-Plus's current vector operations cannot express
  the Base64 `VPSHUFB` lookup honestly.
- `mpmc_pipeline` sends 200000 transformed values through a bounded
  1024-slot channel with 4 producer and 4 consumer threads. The B-Plus
  side uses `std/sync.bplus` channels (spin-then-`futex_wait`),
  while the Rust mirror uses `Mutex<VecDeque>` with `Condvar`.
- `simd_hashmap` performs 1M inserts, 2M lookups and 333334 removals
  on a 16-byte-group control array plus a 16 MiB table using `scan_eq`
  and bit-mask probing.
- Peak working set is read from the process handle after exit via
  `GetProcessMemoryInfo`; it includes runtime startup overhead and is rounded
  only for display.
- Process startup (a few ms) is inside every timing and is significant for
  the fastest cells (`fib`).
- The release MIR pipeline also runs product-lattice branch folding
  (intervals x congruences x KnownBits), closed-form polynomial loop
  reduction, 4-lane monoid loop splitting, and polyhedral loop
  fusion/tiling/interchange/skew where dependence analysis proves legality.
- `matmul_large` multiplies two 512x512 flat `i64` matrices through
  `mem_read_i64`/`mem_write_i64` calls. The older 1D loop tiler
  (`opt_tiling.rs`) remains test-only: an interleaved A/B run on the same
  compiler measured it about 8% slower on this benchmark (median 63.76 ms ON
  versus 58.94 ms OFF). The active polyhedral pass handles 2D/3D loops over
  direct array loads/stores and does not transform this call-based body.
- `collatz` is close to Rust and its ratio fluctuates around 1.0x
  (0.97-1.13x) between runs; the table reports the measured values for this run.
- Earlier results in git history were produced with the removed Zig-era
  compiler and are not comparable with these numbers.
