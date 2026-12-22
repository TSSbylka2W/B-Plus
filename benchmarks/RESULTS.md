# B-Plus benchmark results

Generated: 2026-12-22 10:57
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
| `arena_tree` | `1644519634` | 34.08 | 35.76 | 18.05 | 31.33 | 32.81 | 18.61 | 1.09x | 0.97x |
| `astar_grid` | `2560704788` | 101.88 | 103.60 | 3.20 | 101.15 | 103.96 | 4.87 | 1.01x | 0.66x |
| `chacha20` | `2958336011` | 117.72 | 123.64 | 3.20 | 111.11 | 113.92 | 3.50 | 1.06x | 0.91x |
| `collatz` | `525` | 232.66 | 234.43 | 3.20 | 238.89 | 244.30 | 3.50 | 0.97x | 0.91x |
| `conv2d_stencil` | `2886370` | 32.25 | 33.86 | 3.59 | 47.29 | 48.97 | 3.88 | 0.68x | 0.93x |
| `fib` | `2178309` | 5.45 | 5.82 | 3.18 | 5.67 | 6.43 | 3.50 | 0.96x | 0.91x |
| `field_stream` | `701245869` | 9.00 | 10.02 | 3.20 | 47.38 | 47.87 | 3.50 | 0.19x | 0.91x |
| `hash_probe` | `32751545752` | 89.30 | 96.85 | 10.76 | 90.63 | 93.26 | 11.45 | 0.99x | 0.94x |
| `http_json_serde` | `1574608826` | 147.39 | 158.51 | 3.21 | 155.68 | 167.19 | 3.54 | 0.95x | 0.91x |
| `json_scan` | `299812917645950` | 76.33 | 77.49 | 3.20 | 97.73 | 100.06 | 3.51 | 0.78x | 0.91x |
| `loop_sum` | `960000117` | 24.52 | 24.95 | 3.20 | 39.05 | 41.84 | 3.50 | 0.63x | 0.91x |
| `lz_compress` | `986890884` | 60.33 | 63.25 | 7.27 | 52.57 | 53.12 | 7.96 | 1.15x | 0.91x |
| `matmul` | `1572090` | 4.98 | 5.32 | 3.22 | 6.18 | 6.39 | 3.59 | 0.81x | 0.90x |
| `matmul_large` | `805300217` | 57.02 | 57.27 | 8.77 | 106.75 | 109.94 | 9.45 | 0.53x | 0.93x |
| `mpmc_pipeline` | `1787346045` | 80.39 | 86.40 | 3.23 | 104.49 | 109.74 | 3.61 | 0.77x | 0.89x |
| `nbody` | `166292` | 6.72 | 7.06 | 3.20 | 7.72 | 8.09 | 3.51 | 0.87x | 0.91x |
| `parallel_reduce` | `5759998178` | 9.63 | 12.26 | 3.21 | 15.93 | 16.29 | 3.59 | 0.60x | 0.89x |
| `raytrace_bvh` | `2736244203` | 146.02 | 153.51 | 3.95 | 159.51 | 165.52 | 4.88 | 0.92x | 0.81x |
| `regex_dfa` | `2069872706` | 76.91 | 79.47 | 10.83 | 77.00 | 77.65 | 11.51 | 1.00x | 0.94x |
| `sha256_blocks` | `3455258826` | 44.13 | 45.08 | 3.20 | 47.72 | 50.85 | 3.51 | 0.92x | 0.91x |
| `sieve` | `5133` | 5.57 | 6.11 | 3.40 | 6.03 | 6.35 | 3.56 | 0.92x | 0.96x |
| `simd_hashmap` | `2685332941` | 186.24 | 188.13 | 20.76 | 234.35 | 237.62 | 21.45 | 0.79x | 0.97x |
| `sobel_blur_simd` | `597058509` | 17.92 | 18.44 | 14.99 | 21.82 | 22.58 | 15.67 | 0.82x | 0.96x |
| `sort` | `627399385` | 10.18 | 11.00 | 3.21 | 9.80 | 10.12 | 3.54 | 1.04x | 0.91x |
| `varint_decode` | `750005000000` | 7.61 | 8.00 | 5.62 | 11.27 | 11.88 | 6.31 | 0.67x | 0.89x |
| `work_stealing_queue` | `37784794377` | 55.73 | 59.52 | 3.23 | 54.34 | 59.53 | 3.59 | 1.03x | 0.90x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 17.88 | 16.40 | 1,342.12 | 1,463.17 |
| `astar_grid` | queries | 200 | 131,072 | 517,993.00 | 519,800.00 | 1.27 | 1.26 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 309.10 | 284.80 | 207.05 | 224.72 |
| `collatz` | starts | 999,999 | 0 | 234.43 | 244.30 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.32 | 1.92 | 60,389.94 | 41,761.47 |
| `fib` | call | 1 | 0 | 5,820,300.00 | 6,430,900.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3.34 | 15.96 | 9,581.89 | 2,005.50 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 387.40 | 373.05 | 413.01 | 428.89 |
| `http_json_serde` | requests | 50,000 | 0 | 3,170.30 | 3,343.88 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 31.00 | 40.03 | 1,548.60 | 1,199.25 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.25 | 2.09 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 60.32 | 50.66 | 16.58 | 19.74 |
| `matmul` | FMAs | 262,144 | 98,304 | 20.28 | 24.37 | 18.49 | 15.39 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.43 | 0.82 | 109.86 | 57.23 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 432.00 | 548.70 | 18.52 | 14.58 |
| `nbody` | pairs | 48,000 | 640,000 | 147.03 | 168.51 | 90.69 | 79.12 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.77 | 1.02 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 2,558.49 | 2,758.64 | 14.33 | 13.29 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 9.47 | 9.26 | 105.56 | 108.03 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 687.88 | 775.96 | 93.04 | 82.48 |
| `sieve` | integers | 50,000 | 400,008 | 122.11 | 126.98 | 65.52 | 63.01 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 50.39 | 63.65 | 100.32 | 79.43 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 17.58 | 21.53 | 682.53 | 557.32 |
| `sort` | elements | 4,000 | 32,000 | 2,748.88 | 2,530.18 | 2.91 | 3.16 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 8.00 | 11.88 | 374.85 | 252.52 |
| `work_stealing_queue` | tasks | 512 | 0 | 116,242.38 | 116,264.06 | - | - |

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
