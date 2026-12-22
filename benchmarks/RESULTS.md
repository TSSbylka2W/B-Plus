# B-Plus benchmark results

Generated: 2026-12-22 18:35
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
| `arena_tree` | `1644519634` | 37.14 | 37.79 | 18.02 | 31.58 | 33.53 | 18.50 | 1.18x | 0.97x |
| `astar_grid` | `2560704788` | 102.35 | 107.47 | 3.23 | 105.27 | 107.83 | 4.89 | 0.97x | 0.66x |
| `chacha20` | `2958336011` | 82.23 | 82.76 | 3.23 | 110.17 | 115.84 | 3.65 | 0.75x | 0.89x |
| `collatz` | `525` | 234.51 | 242.33 | 3.23 | 234.92 | 238.38 | 3.65 | 1.00x | 0.89x |
| `conv2d_stencil` | `2886370` | 33.79 | 34.48 | 3.45 | 49.95 | 52.99 | 3.88 | 0.68x | 0.89x |
| `fib` | `2178309` | 5.22 | 6.55 | 3.22 | 6.46 | 6.62 | 3.64 | 0.81x | 0.88x |
| `field_stream` | `701245869` | 9.69 | 10.56 | 3.23 | 47.73 | 49.20 | 3.64 | 0.20x | 0.89x |
| `hash_probe` | `32751545752` | 90.20 | 107.12 | 10.79 | 108.81 | 118.93 | 11.32 | 0.83x | 0.95x |
| `http_json_serde` | `1574608826` | 163.59 | 174.07 | 3.24 | 163.23 | 176.33 | 3.68 | 1.00x | 0.88x |
| `json_scan` | `299812917645950` | 76.12 | 77.84 | 3.24 | 97.91 | 101.11 | 3.66 | 0.78x | 0.88x |
| `loop_sum` | `960000117` | 25.27 | 26.30 | 3.23 | 44.15 | 46.85 | 3.64 | 0.57x | 0.89x |
| `lz_compress` | `986890884` | 59.93 | 60.59 | 7.30 | 54.79 | 55.31 | 7.83 | 1.09x | 0.93x |
| `matmul` | `1572090` | 6.28 | 8.60 | 3.32 | 6.68 | 7.27 | 3.74 | 0.94x | 0.89x |
| `matmul_large` | `805300217` | 56.13 | 58.92 | 8.80 | 110.28 | 114.51 | 9.32 | 0.51x | 0.94x |
| `mpmc_pipeline` | `1787346045` | 85.30 | 88.98 | 3.26 | 142.66 | 147.92 | 3.74 | 0.60x | 0.87x |
| `nbody` | `166292` | 6.00 | 6.28 | 3.23 | 8.01 | 8.41 | 3.66 | 0.75x | 0.88x |
| `parallel_reduce` | `5759998178` | 8.74 | 9.85 | 3.25 | 15.60 | 16.81 | 3.74 | 0.56x | 0.87x |
| `raytrace_bvh` | `2736244203` | 146.68 | 150.96 | 4.00 | 165.73 | 172.07 | 4.77 | 0.89x | 0.84x |
| `regex_dfa` | `2069872706` | 76.08 | 77.69 | 10.86 | 76.98 | 78.32 | 11.40 | 0.99x | 0.95x |
| `sha256_blocks` | `3455258826` | 43.44 | 44.47 | 3.23 | 48.93 | 51.40 | 3.66 | 0.89x | 0.88x |
| `sieve` | `5133` | 5.20 | 5.30 | 3.43 | 6.42 | 7.23 | 3.70 | 0.81x | 0.93x |
| `simd_hashmap` | `2685332941` | 188.26 | 195.93 | 20.80 | 239.85 | 244.78 | 21.32 | 0.78x | 0.98x |
| `sobel_blur_simd` | `597058509` | 17.91 | 18.49 | 15.02 | 22.54 | 23.67 | 15.55 | 0.79x | 0.97x |
| `sort` | `627399385` | 9.53 | 10.09 | 3.25 | 9.94 | 10.32 | 3.68 | 0.96x | 0.89x |
| `varint_decode` | `750005000000` | 7.26 | 7.66 | 5.65 | 10.48 | 11.23 | 6.18 | 0.69x | 0.91x |
| `work_stealing_queue` | `37784794377` | 54.68 | 62.82 | 3.26 | 53.66 | 58.29 | 3.73 | 1.02x | 0.87x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 18.89 | 16.77 | 1,270.25 | 1,431.50 |
| `astar_grid` | queries | 200 | 131,072 | 537,356.50 | 539,157.50 | 1.22 | 1.22 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 206.90 | 289.60 | 309.32 | 220.99 |
| `collatz` | starts | 999,999 | 0 | 242.33 | 238.38 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.35 | 2.07 | 59,304.51 | 38,592.49 |
| `fib` | call | 1 | 0 | 6,547,500.00 | 6,622,500.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3.52 | 16.40 | 9,092.72 | 1,951.37 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 428.46 | 475.73 | 373.43 | 336.32 |
| `http_json_serde` | requests | 50,000 | 0 | 3,481.43 | 3,526.53 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 31.13 | 40.44 | 1,541.70 | 1,186.88 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.32 | 2.34 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 57.78 | 52.75 | 17.31 | 18.96 |
| `matmul` | FMAs | 262,144 | 98,304 | 32.81 | 27.74 | 11.43 | 13.52 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.44 | 0.85 | 106.78 | 54.94 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 444.89 | 739.59 | 17.98 | 10.82 |
| `nbody` | pairs | 48,000 | 640,000 | 130.78 | 175.28 | 101.96 | 76.07 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.62 | 1.05 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 2,515.93 | 2,867.90 | 14.57 | 12.79 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 9.26 | 9.34 | 107.98 | 107.11 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 678.53 | 784.23 | 94.32 | 81.61 |
| `sieve` | integers | 50,000 | 400,008 | 106.01 | 144.51 | 75.47 | 55.36 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 52.48 | 65.57 | 96.33 | 77.11 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 17.63 | 22.57 | 680.57 | 531.59 |
| `sort` | elements | 4,000 | 32,000 | 2,523.33 | 2,579.00 | 3.17 | 3.10 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 7.66 | 11.23 | 391.55 | 267.06 |
| `work_stealing_queue` | tasks | 512 | 0 | 122,689.84 | 113,838.67 | - | - |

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
