# B-Plus benchmark results

Generated: 2026-12-27 17:48
Compiler: `bpc 0.0.0.10`
100 warm-up run(s) discarded, 15 measured run(s) per cell.
Time is wall-clock of the whole process in milliseconds (startup and output included).
Peak RSS is the maximum peak working set of the process in MiB observed over the measured runs.

## Environment

| Item | Value |
|------|-------|
| CPU | Intel(R) Xeon(R) CPU E5-2696 v4 @ 2.20GHz |
| Cores / threads | 22 / 44 |
| RAM | 31.9 GB |
| OS | Майкрософт Windows 10 Домашняя 10.0.19045 |
| B-Plus compiler | `bpc 0.0.0.10`, `bpc run --release` |
| B-Plus backend | LLVM `bpc-llvm` (`clang -O3 -march=native`), auto-selected by `--release` |
| Affinity | single-threaded benchmarks pinned to logical CPU 43 (44 available); multi-threaded benchmarks run unpinned |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -O` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 30.91 | 36.03 | 17.67 | 26.39 | 31.42 | 18.55 | 1.17x | 0.95x |
| `astar_grid` | `2560704788` | 84.43 | 85.21 | 2.87 | 62.60 | 63.76 | 4.82 | 1.35x | 0.59x |
| `chacha20` | `2958336011` | 48.50 | 49.37 | 2.43 | 72.74 | 75.28 | 3.46 | 0.67x | 0.70x |
| `collatz` | `525` | 261.94 | 265.45 | 2.43 | 128.76 | 130.06 | 3.46 | 2.03x | 0.70x |
| `conv2d_stencil` | `2886370` | 26.45 | 27.23 | 2.81 | 35.11 | 35.70 | 3.82 | 0.75x | 0.74x |
| `fib` | `2178309` | 3.01 | 3.28 | 2.43 | 4.89 | 5.07 | 3.44 | 0.62x | 0.71x |
| `field_stream` | `701245869` | 16.76 | 17.04 | 2.43 | 35.57 | 36.75 | 3.45 | 0.47x | 0.70x |
| `hash_probe` | `32751545752` | 58.85 | 59.87 | 10.42 | 62.94 | 65.52 | 11.40 | 0.94x | 0.91x |
| `http_json_serde` | `1574608826` | 128.81 | 130.80 | 2.48 | 137.54 | 155.93 | 3.50 | 0.94x | 0.71x |
| `json_scan` | `299812917645950` | 26.23 | 26.63 | 2.43 | 51.80 | 53.30 | 3.46 | 0.51x | 0.70x |
| `loop_sum` | `960000117` | 39.29 | 39.97 | 2.43 | 21.75 | 22.14 | 3.44 | 1.81x | 0.71x |
| `lz_compress` | `986890884` | 38.87 | 39.62 | 6.93 | 39.71 | 40.34 | 7.91 | 0.98x | 0.88x |
| `matmul` | `1572090` | 2.71 | 3.44 | 2.52 | 5.08 | 5.37 | 3.53 | 0.53x | 0.72x |
| `matmul_large` | `805300217` | 62.46 | 62.90 | 8.43 | 105.44 | 107.69 | 9.40 | 0.59x | 0.90x |
| `mpmc_pipeline` | `1787346045` | 70.52 | 82.43 | 2.57 | 187.41 | 200.94 | 3.59 | 0.38x | 0.72x |
| `nbody` | `166292` | 3.77 | 3.97 | 2.43 | 5.87 | 6.22 | 3.44 | 0.64x | 0.71x |
| `neuro_tokens` | `4097375674` | 33.23 | 37.79 | 64.96 | 37.31 | 41.76 | 65.89 | 0.89x | 0.99x |
| `parallel_reduce` | `5759998178` | 7.05 | 7.50 | 2.57 | 7.93 | 8.32 | 3.59 | 0.89x | 0.72x |
| `raytrace_bvh` | `2736244203` | 104.00 | 107.09 | 3.60 | 99.56 | 101.79 | 4.83 | 1.04x | 0.75x |
| `regex_dfa` | `2069872706` | 40.54 | 41.30 | 10.50 | 41.31 | 42.32 | 11.46 | 0.98x | 0.92x |
| `sha256_blocks` | `3455258826` | 27.26 | 27.82 | 2.45 | 29.69 | 30.53 | 3.45 | 0.92x | 0.71x |
| `sieve` | `5133` | 3.39 | 3.73 | 2.80 | 4.86 | 5.07 | 3.50 | 0.70x | 0.80x |
| `simd_hashmap` | `2685332941` | 76.88 | 78.46 | 20.42 | 125.10 | 129.97 | 21.40 | 0.61x | 0.95x |
| `sobel_blur_simd` | `597058509` | 12.21 | 12.61 | 14.65 | 15.74 | 16.08 | 15.61 | 0.78x | 0.94x |
| `sort` | `627399385` | 5.58 | 5.92 | 2.45 | 5.95 | 6.65 | 3.48 | 0.94x | 0.70x |
| `varint_decode` | `750005000000` | 4.53 | 4.83 | 5.28 | 7.39 | 8.58 | 6.24 | 0.61x | 0.85x |
| `work_stealing_queue` | `37784794377` | 37.53 | 38.99 | 2.57 | 20.06 | 20.63 | 3.59 | 1.87x | 0.72x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Token throughput

`tok/s = 100 * 1000 / min_ms` using the whole-process minimum wall time for the 100-token workload.

| Benchmark | B-Plus min (ms) | B-Plus tok/s | Rust min (ms) | Rust tok/s |
|-----------|----------------:|-------------:|--------------:|-----------:|
| `neuro_tokens` | 33.23 | 3,009.15 | 37.31 | 2,680.53 |

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 18.01 | 15.71 | 1,332.32 | 1,527.78 |
| `astar_grid` | queries | 200 | 131,072 | 426,048.50 | 318,776.50 | 1.54 | 2.06 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 123.42 | 188.20 | 518.57 | 340.06 |
| `collatz` | starts | 999,999 | 0 | 265.45 | 130.06 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.07 | 1.40 | 75,113.07 | 57,285.78 |
| `fib` | call | 1 | 0 | 3,280,000.00 | 5,072,100.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 5.68 | 12.25 | 5,634.96 | 2,612.39 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 239.48 | 262.08 | 668.12 | 610.51 |
| `http_json_serde` | requests | 50,000 | 0 | 2,615.91 | 3,118.57 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 10.65 | 21.32 | 4,506.04 | 2,251.61 |
| `loop_sum` | iterations | 20,000,000 | 0 | 2.00 | 1.11 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 37.78 | 38.47 | 26.47 | 26.00 |
| `matmul` | FMAs | 262,144 | 98,304 | 13.13 | 20.49 | 28.55 | 18.30 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.47 | 0.80 | 100.03 | 58.42 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 412.14 | 1,004.72 | 19.41 | 7.96 |
| `nbody` | pairs | 48,000 | 640,000 | 82.74 | 129.68 | 161.15 | 102.82 |
| `neuro_tokens` | tokens | 100 | 65,536,000 | 377,871.00 | 417,564.00 | 1,734.35 | 1,569.48 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.47 | 0.52 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 1,784.91 | 1,696.47 | 20.54 | 21.61 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 4.92 | 5.05 | 203.10 | 198.20 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 424.54 | 465.89 | 150.75 | 137.37 |
| `sieve` | integers | 50,000 | 400,008 | 74.57 | 101.33 | 107.28 | 78.95 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 21.02 | 34.81 | 240.55 | 145.22 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 12.02 | 15.33 | 997.96 | 782.74 |
| `sort` | elements | 4,000 | 32,000 | 1,478.85 | 1,663.40 | 5.41 | 4.81 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 4.83 | 8.58 | 620.57 | 349.60 |
| `work_stealing_queue` | tasks | 512 | 0 | 76,157.42 | 40,285.55 | - | - |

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
| `neuro_tokens` | tokens | 100 | 65,536,000 | 100 tokens x 3 spike ticks x 10240 64-byte blocks; 4 x 16384000-byte fully touched buffers (>55 MB L3); 2% active BitPlane<256> masks with saturating plastic updates and 32-bit tropical/Galois SIMD reductions |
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
- `neuro_tokens` runs 100 tokens through 3 spike ticks (300 ticks) of
  10,240 pseudo-randomly mixed 64-byte blocks. Four 16,384,000-byte buffers
  (65,536,000 bytes total, fully initialized before timing) keep the working
  set above the 55 MB L3 target; the strict checker caps each individual
  allocation at 16 MiB. About 2% of blocks are active spikes that apply
  saturating `#[plastic]` `BitPlane<256>` add/subtract updates; every
  block feeds 32-bit `#[algebra(tropical)]` max and `#[algebra(galois)]`
  sum reductions lowered to AVX2 intrinsics, with `opt_prefetch` inserting
  4-iteration-ahead `PREFETCHT0` hints.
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
- Single-threaded cells are pinned to logical CPU 43 to reduce
  scheduler noise. `mpmc_pipeline`, `parallel_reduce` and
  `work_stealing_queue` run unpinned on both sides so their 8-thread
  workloads can use multiple CPUs and main-thread spin waits cannot starve
  worker pools.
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
