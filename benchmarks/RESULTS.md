# B-Plus benchmark results

Generated: 2026-12-22 13:01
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
| `arena_tree` | `1644519634` | 37.49 | 40.52 | 18.06 | 32.61 | 36.85 | 18.48 | 1.15x | 0.98x |
| `astar_grid` | `2560704788` | 103.21 | 112.24 | 3.21 | 103.52 | 107.09 | 4.88 | 1.00x | 0.66x |
| `chacha20` | `2958336011` | 84.64 | 88.33 | 3.21 | 112.18 | 118.06 | 3.63 | 0.75x | 0.88x |
| `collatz` | `525` | 235.25 | 246.66 | 3.21 | 238.87 | 247.74 | 3.62 | 0.98x | 0.89x |
| `conv2d_stencil` | `2886370` | 31.64 | 35.40 | 3.59 | 50.20 | 53.38 | 3.86 | 0.63x | 0.93x |
| `fib` | `2178309` | 5.24 | 5.52 | 3.20 | 6.24 | 7.09 | 3.62 | 0.84x | 0.88x |
| `field_stream` | `701245869` | 9.50 | 10.73 | 3.21 | 48.21 | 48.98 | 3.63 | 0.20x | 0.88x |
| `hash_probe` | `32751545752` | 90.33 | 94.79 | 10.77 | 93.94 | 98.46 | 11.30 | 0.96x | 0.95x |
| `http_json_serde` | `1574608826` | 159.04 | 163.54 | 3.22 | 166.45 | 178.29 | 3.66 | 0.96x | 0.88x |
| `json_scan` | `299812917645950` | 75.85 | 76.99 | 3.21 | 98.06 | 99.52 | 3.64 | 0.77x | 0.88x |
| `loop_sum` | `960000117` | 24.11 | 24.94 | 3.21 | 39.76 | 40.32 | 3.63 | 0.61x | 0.89x |
| `lz_compress` | `986890884` | 59.46 | 61.10 | 7.28 | 52.93 | 56.86 | 7.81 | 1.12x | 0.93x |
| `matmul` | `1572090` | 5.81 | 6.26 | 3.29 | 6.49 | 7.16 | 3.72 | 0.89x | 0.89x |
| `matmul_large` | `805300217` | 58.41 | 60.81 | 8.78 | 111.72 | 120.77 | 9.30 | 0.52x | 0.94x |
| `mpmc_pipeline` | `1787346045` | 89.37 | 92.68 | 3.25 | 151.66 | 154.83 | 3.71 | 0.59x | 0.87x |
| `nbody` | `166292` | 6.40 | 7.18 | 3.20 | 8.79 | 9.07 | 3.64 | 0.73x | 0.88x |
| `parallel_reduce` | `5759998178` | 9.61 | 10.27 | 3.23 | 16.72 | 17.87 | 3.73 | 0.57x | 0.86x |
| `raytrace_bvh` | `2736244203` | 150.70 | 154.30 | 3.98 | 165.20 | 174.89 | 4.73 | 0.91x | 0.84x |
| `regex_dfa` | `2069872706` | 76.56 | 78.03 | 10.84 | 77.91 | 79.49 | 11.38 | 0.98x | 0.95x |
| `sha256_blocks` | `3455258826` | 45.36 | 45.79 | 3.21 | 48.94 | 51.16 | 3.64 | 0.93x | 0.88x |
| `sieve` | `5133` | 5.33 | 5.72 | 3.42 | 6.78 | 6.95 | 3.67 | 0.79x | 0.93x |
| `simd_hashmap` | `2685332941` | 193.00 | 203.92 | 20.77 | 241.30 | 247.27 | 21.30 | 0.80x | 0.97x |
| `sobel_blur_simd` | `597058509` | 18.06 | 18.68 | 15.00 | 23.04 | 26.29 | 15.53 | 0.78x | 0.97x |
| `sort` | `627399385` | 9.52 | 10.03 | 3.23 | 9.87 | 12.38 | 3.66 | 0.96x | 0.88x |
| `varint_decode` | `750005000000` | 7.85 | 8.62 | 5.63 | 12.30 | 13.94 | 6.16 | 0.64x | 0.91x |
| `work_stealing_queue` | `37784794377` | 53.49 | 56.53 | 3.24 | 52.09 | 57.19 | 3.72 | 1.03x | 0.87x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 20.26 | 18.42 | 1,184.68 | 1,302.74 |
| `astar_grid` | queries | 200 | 131,072 | 561,204.00 | 535,443.50 | 1.17 | 1.22 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 220.83 | 295.15 | 289.82 | 216.84 |
| `collatz` | starts | 999,999 | 0 | 246.66 | 247.74 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.38 | 2.09 | 57,763.44 | 38,309.67 |
| `fib` | call | 1 | 0 | 5,517,900.00 | 7,089,300.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3.58 | 16.33 | 8,948.21 | 1,960.14 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 379.14 | 393.85 | 422.00 | 406.25 |
| `http_json_serde` | requests | 50,000 | 0 | 3,270.74 | 3,565.89 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 30.80 | 39.81 | 1,558.64 | 1,205.74 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.25 | 2.02 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 58.27 | 54.22 | 17.16 | 18.44 |
| `matmul` | FMAs | 262,144 | 98,304 | 23.87 | 27.33 | 15.71 | 13.72 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.45 | 0.90 | 103.46 | 52.09 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 463.42 | 774.16 | 17.26 | 10.33 |
| `nbody` | pairs | 48,000 | 640,000 | 149.51 | 188.92 | 89.18 | 70.58 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.64 | 1.12 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 2,571.62 | 2,914.91 | 14.26 | 12.58 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 9.30 | 9.48 | 107.51 | 105.53 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 698.73 | 780.65 | 91.59 | 81.98 |
| `sieve` | integers | 50,000 | 400,008 | 114.44 | 139.03 | 69.91 | 57.54 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 54.62 | 66.23 | 92.56 | 76.33 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 17.82 | 25.08 | 673.47 | 478.54 |
| `sort` | elements | 4,000 | 32,000 | 2,506.28 | 3,094.73 | 3.19 | 2.59 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 8.62 | 13.94 | 348.18 | 215.26 |
| `work_stealing_queue` | tasks | 512 | 0 | 110,414.26 | 111,703.32 | - | - |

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
