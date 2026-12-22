# B-Plus benchmark results

Generated: 2026-12-22 09:12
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
| `arena_tree` | `1644519634` | 32.15 | 32.86 | 18.05 | 31.34 | 32.89 | 18.61 | 1.03x | 0.97x |
| `astar_grid` | `2560704788` | 137.95 | 141.21 | 3.20 | 102.61 | 106.22 | 4.87 | 1.34x | 0.66x |
| `chacha20` | `2958336011` | 119.10 | 124.29 | 3.20 | 110.55 | 113.35 | 3.50 | 1.08x | 0.91x |
| `collatz` | `525` | 236.53 | 237.89 | 3.20 | 183.73 | 248.84 | 3.50 | 1.29x | 0.91x |
| `conv2d_stencil` | `2886370` | 32.42 | 34.06 | 3.59 | 47.05 | 49.21 | 3.90 | 0.69x | 0.92x |
| `fib` | `2178309` | 5.20 | 5.39 | 3.18 | 5.59 | 5.80 | 3.50 | 0.93x | 0.91x |
| `field_stream` | `701245869` | 10.67 | 11.17 | 3.20 | 47.83 | 49.78 | 3.52 | 0.22x | 0.91x |
| `hash_probe` | `32751545752` | 95.33 | 97.45 | 10.76 | 96.06 | 117.86 | 11.46 | 0.99x | 0.94x |
| `http_json_serde` | `1574608826` | 149.46 | 158.99 | 3.21 | 160.57 | 167.88 | 3.55 | 0.93x | 0.91x |
| `json_scan` | `299812917645950` | 76.44 | 78.11 | 3.20 | 97.26 | 99.26 | 3.51 | 0.79x | 0.91x |
| `loop_sum` | `960000117` | 24.74 | 25.44 | 3.20 | 39.99 | 41.62 | 3.50 | 0.62x | 0.91x |
| `lz_compress` | `986890884` | 60.04 | 63.99 | 7.27 | 52.69 | 55.70 | 7.96 | 1.14x | 0.91x |
| `matmul` | `1572090` | 5.66 | 6.26 | 3.22 | 6.29 | 6.49 | 3.59 | 0.90x | 0.90x |
| `matmul_large` | `805300217` | 56.64 | 58.68 | 8.77 | 109.95 | 114.14 | 9.45 | 0.52x | 0.93x |
| `mpmc_pipeline` | `1787346045` | 81.93 | 87.17 | 3.23 | 104.67 | 112.33 | 3.61 | 0.78x | 0.90x |
| `nbody` | `166292` | 6.20 | 7.20 | 3.19 | 7.90 | 8.30 | 3.50 | 0.78x | 0.91x |
| `parallel_reduce` | `5759998178` | 9.78 | 11.93 | 3.21 | 15.79 | 18.56 | 3.60 | 0.62x | 0.89x |
| `raytrace_bvh` | `2736244203` | 156.15 | 161.61 | 3.98 | 157.30 | 167.82 | 4.88 | 0.99x | 0.82x |
| `regex_dfa` | `2069872706` | 75.55 | 76.83 | 10.83 | 77.18 | 77.76 | 11.51 | 0.98x | 0.94x |
| `sha256_blocks` | `3455258826` | 43.75 | 45.67 | 3.20 | 47.51 | 48.63 | 3.51 | 0.92x | 0.91x |
| `sieve` | `5133` | 5.69 | 6.37 | 3.39 | 6.46 | 6.75 | 3.56 | 0.88x | 0.95x |
| `simd_hashmap` | `2685332941` | 184.07 | 187.11 | 20.76 | 234.20 | 240.21 | 21.44 | 0.79x | 0.97x |
| `sobel_blur_simd` | `597058509` | 17.89 | 18.33 | 14.99 | 22.25 | 22.86 | 15.68 | 0.80x | 0.96x |
| `sort` | `627399385` | 9.95 | 10.98 | 3.22 | 9.43 | 10.34 | 3.54 | 1.06x | 0.91x |
| `varint_decode` | `750005000000` | 7.46 | 7.93 | 5.62 | 11.08 | 11.68 | 6.31 | 0.67x | 0.89x |
| `work_stealing_queue` | `37784794377` | 44.64 | 47.82 | 3.23 | 53.62 | 55.33 | 3.60 | 0.83x | 0.90x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 16.43 | 16.45 | 1,460.93 | 1,459.33 |
| `astar_grid` | queries | 200 | 131,072 | 706,060.50 | 531,082.00 | 0.93 | 1.23 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 310.74 | 283.37 | 205.96 | 225.86 |
| `collatz` | starts | 999,999 | 0 | 237.89 | 248.84 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.33 | 1.93 | 60,045.77 | 41,556.70 |
| `fib` | call | 1 | 0 | 5,392,800.00 | 5,796,600.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3.72 | 16.59 | 8,596.84 | 1,928.65 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 389.81 | 471.45 | 410.46 | 339.38 |
| `http_json_serde` | requests | 50,000 | 0 | 3,179.87 | 3,357.60 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 31.24 | 39.71 | 1,536.28 | 1,208.91 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.27 | 2.08 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 61.02 | 53.12 | 16.39 | 18.82 |
| `matmul` | FMAs | 262,144 | 98,304 | 23.88 | 24.75 | 15.70 | 15.15 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.44 | 0.85 | 107.22 | 55.12 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 435.85 | 561.64 | 18.35 | 14.24 |
| `nbody` | pairs | 48,000 | 640,000 | 150.02 | 172.99 | 88.88 | 77.08 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.75 | 1.16 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 2,693.44 | 2,796.98 | 13.61 | 13.11 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 9.16 | 9.27 | 109.19 | 107.88 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 696.85 | 742.03 | 91.84 | 86.25 |
| `sieve` | integers | 50,000 | 400,008 | 127.34 | 134.93 | 62.82 | 59.29 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 50.12 | 64.34 | 100.87 | 78.58 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 17.48 | 21.80 | 686.34 | 550.36 |
| `sort` | elements | 4,000 | 32,000 | 2,744.78 | 2,584.38 | 2.91 | 3.10 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 7.93 | 11.68 | 378.40 | 256.90 |
| `work_stealing_queue` | tasks | 512 | 0 | 93,407.23 | 108,058.40 | - | - |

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
