# B-Plus benchmark results

Generated: 2026-12-21 23:32
Compiler: `bpc 1.0.0-dev`
1 warm-up run(s) discarded, 7 measured run(s) per cell.
Time is wall-clock of the whole process in milliseconds (startup and output included).
Peak RSS is the maximum peak working set of the process in MiB observed over the measured runs.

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

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 30.18 | 32.30 | 18.04 | 29.42 | 33.70 | 18.61 | 1.03x | 0.97x |
| `astar_grid` | `2560704788` | 86.87 | 87.25 | 3.19 | 64.67 | 67.82 | 4.89 | 1.34x | 0.65x |
| `chacha20` | `2958336011` | 52.29 | 53.87 | 3.20 | 75.34 | 78.35 | 3.49 | 0.69x | 0.91x |
| `collatz` | `525` | 132.55 | 134.55 | 3.19 | 132.95 | 139.35 | 3.49 | 1.00x | 0.91x |
| `conv2d_stencil` | `2886370` | 28.33 | 29.84 | 3.58 | 37.36 | 38.02 | 3.89 | 0.76x | 0.92x |
| `fib` | `2178309` | 4.32 | 4.82 | 3.19 | 5.47 | 6.13 | 3.49 | 0.79x | 0.91x |
| `field_stream` | `701245869` | 8.77 | 9.08 | 3.19 | 37.76 | 40.17 | 3.50 | 0.23x | 0.91x |
| `hash_probe` | `32751545752` | 73.23 | 74.98 | 10.75 | 65.01 | 68.68 | 11.44 | 1.13x | 0.94x |
| `http_json_serde` | `1574608826` | 118.73 | 121.28 | 3.21 | 124.06 | 126.53 | 3.54 | 0.96x | 0.91x |
| `json_scan` | `299812917645950` | 29.75 | 30.59 | 3.19 | 53.60 | 54.97 | 3.50 | 0.56x | 0.91x |
| `loop_sum` | `960000117` | 22.86 | 23.90 | 3.20 | 23.92 | 24.81 | 3.50 | 0.96x | 0.91x |
| `lz_compress` | `986890884` | 48.25 | 49.15 | 7.25 | 41.87 | 42.56 | 7.95 | 1.15x | 0.91x |
| `matmul` | `1572090` | 4.83 | 5.09 | 3.29 | 5.68 | 6.15 | 3.58 | 0.85x | 0.92x |
| `matmul_large` | `805300217` | 66.88 | 67.56 | 8.75 | 112.28 | 120.57 | 9.43 | 0.60x | 0.93x |
| `mpmc_pipeline` | `1787346045` | 196.90 | 213.66 | 3.21 | 149.03 | 162.82 | 3.60 | 1.32x | 0.89x |
| `nbody` | `166292` | 5.40 | 5.56 | 3.19 | 6.48 | 6.88 | 3.49 | 0.83x | 0.91x |
| `parallel_reduce` | `5759998178` | 7.64 | 8.07 | 3.21 | 9.20 | 9.80 | 3.60 | 0.83x | 0.89x |
| `raytrace_bvh` | `2736244203` | 107.65 | 109.36 | 3.96 | 104.40 | 106.11 | 4.86 | 1.03x | 0.82x |
| `regex_dfa` | `2069872706` | 43.02 | 43.58 | 10.82 | 43.96 | 45.47 | 11.50 | 0.98x | 0.94x |
| `sha256_blocks` | `3455258826` | 40.81 | 41.69 | 3.19 | 30.90 | 32.38 | 3.50 | 1.32x | 0.91x |
| `sieve` | `5133` | 5.18 | 5.29 | 3.39 | 5.14 | 5.73 | 3.55 | 1.01x | 0.96x |
| `simd_hashmap` | `2685332941` | 106.60 | 115.98 | 20.75 | 133.20 | 134.20 | 21.43 | 0.80x | 0.97x |
| `sobel_blur_simd` | `597058509` | 13.84 | 14.21 | 14.98 | 17.43 | 18.76 | 15.66 | 0.79x | 0.96x |
| `sort` | `627399385` | 6.92 | 7.27 | 3.21 | 7.38 | 7.94 | 3.54 | 0.94x | 0.91x |
| `varint_decode` | `750005000000` | 6.40 | 6.74 | 5.61 | 8.00 | 8.85 | 6.30 | 0.80x | 0.89x |
| `work_stealing_queue` | `37784794377` | 19.61 | 20.36 | 3.23 | 21.46 | 22.37 | 3.59 | 0.91x | 0.90x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 16.15 | 16.85 | 1,486.18 | 1,424.45 |
| `astar_grid` | queries | 200 | 131,072 | 436,239.50 | 339,086.50 | 1.50 | 1.93 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 134.68 | 195.88 | 475.19 | 326.73 |
| `collatz` | starts | 999,999 | 0 | 134.55 | 139.35 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.17 | 1.49 | 68,524.23 | 53,791.37 |
| `fib` | call | 1 | 0 | 4,815,800.00 | 6,126,000.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3.03 | 13.39 | 10,577.11 | 2,389.82 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 299.91 | 274.71 | 533.49 | 582.43 |
| `http_json_serde` | requests | 50,000 | 0 | 2,425.62 | 2,530.54 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 12.24 | 21.99 | 3,922.25 | 2,182.96 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.19 | 1.24 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 46.87 | 40.58 | 21.33 | 24.64 |
| `matmul` | FMAs | 262,144 | 98,304 | 19.43 | 23.45 | 19.30 | 15.99 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.50 | 0.90 | 93.13 | 52.18 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 1,068.32 | 814.08 | 7.49 | 9.83 |
| `nbody` | pairs | 48,000 | 640,000 | 115.76 | 143.43 | 115.18 | 92.96 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.50 | 0.61 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 1,822.66 | 1,768.44 | 20.12 | 20.73 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 5.20 | 5.42 | 192.47 | 184.49 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 636.19 | 494.08 | 100.60 | 129.53 |
| `sieve` | integers | 50,000 | 400,008 | 105.77 | 114.66 | 75.64 | 69.77 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 31.07 | 35.95 | 162.73 | 140.65 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 13.55 | 17.89 | 885.58 | 670.70 |
| `sort` | elements | 4,000 | 32,000 | 1,817.13 | 1,985.50 | 4.40 | 4.03 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 6.74 | 8.85 | 445.06 | 339.06 |
| `work_stealing_queue` | tasks | 512 | 0 | 39,764.84 | 43,696.68 | - | - |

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
