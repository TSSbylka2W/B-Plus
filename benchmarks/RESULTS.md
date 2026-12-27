# B-Plus benchmark results

Generated: 2026-12-28 00:49
Compiler: `bpc 0.0.0.10`
100 warm-up run(s) discarded, 15 measured run(s) per cell.
Time is wall-clock of the whole process in milliseconds (startup and output included).
Peak RSS is the maximum peak working set of the process in MiB observed over the measured runs.

## Environment

| Item | Value |
|------|-------|
| CPU | AMD Ryzen 7 7730U with Radeon Graphics |
| Cores / threads | 8 / 16 |
| RAM | 15.4 GB |
| OS | Майкрософт Windows 10 Домашняя 10.0.19045 |
| B-Plus compiler | `bpc 0.0.0.10`, `bpc run --release` |
| B-Plus backend | LLVM `bpc-llvm` (`clang -O3 -march=native`), auto-selected by `--release` |
| Affinity | single-threaded benchmarks pinned to logical CPU 15 (16 available); multi-threaded benchmarks run unpinned |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -O` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 22.94 | 23.54 | 17.57 | 30.95 | 31.93 | 18.30 | 0.74x | 0.96x |
| `astar_grid` | `2560704788` | 174.44 | 178.15 | 2.76 | 103.11 | 105.04 | 4.73 | 1.69x | 0.58x |
| `chacha20` | `2958336011` | 85.00 | 85.35 | 2.33 | 112.06 | 113.39 | 3.48 | 0.76x | 0.67x |
| `collatz` | `525` | 230.20 | 231.75 | 2.32 | 126.41 | 127.10 | 3.46 | 1.82x | 0.67x |
| `conv2d_stencil` | `2886370` | 16.30 | 17.06 | 2.70 | 26.89 | 28.03 | 3.69 | 0.61x | 0.73x |
| `fib` | `2178309` | 1.85 | 2.02 | 2.32 | 3.44 | 3.75 | 3.46 | 0.54x | 0.67x |
| `field_stream` | `701245869` | 15.63 | 15.95 | 2.32 | 26.69 | 27.39 | 3.45 | 0.59x | 0.67x |
| `hash_probe` | `32751545752` | 54.73 | 56.31 | 10.32 | 97.18 | 99.73 | 11.14 | 0.56x | 0.93x |
| `http_json_serde` | `1574608826` | 37.64 | 38.09 | 2.35 | 158.17 | 162.09 | 3.50 | 0.24x | 0.67x |
| `json_scan` | `299812917645950` | 107.88 | 108.86 | 2.33 | 98.39 | 98.73 | 3.48 | 1.10x | 0.67x |
| `loop_sum` | `960000117` | 35.30 | 35.82 | 2.33 | 40.20 | 40.77 | 3.46 | 0.88x | 0.67x |
| `lz_compress` | `986890884` | 59.85 | 61.16 | 6.82 | 52.90 | 54.03 | 7.65 | 1.13x | 0.89x |
| `matmul` | `1572090` | 3.65 | 3.75 | 2.41 | 6.16 | 6.51 | 3.54 | 0.59x | 0.68x |
| `matmul_large` | `805300217` | 793.72 | 810.23 | 8.32 | 109.68 | 112.18 | 9.14 | 7.24x | 0.91x |
| `mpmc_pipeline` | `1787346045` | 4.16 | 4.70 | 2.35 | 71.22 | 73.07 | 3.59 | 0.06x | 0.66x |
| `nbody` | `166292` | 2.62 | 2.68 | 2.32 | 4.51 | 4.62 | 3.46 | 0.58x | 0.67x |
| `neuro_tokens` | `4097375674` | 41.94 | 43.66 | 3.57 | 34.56 | 35.31 | 65.64 | 1.21x | 0.05x |
| `parallel_reduce` | `5759998178` | 28.93 | 29.36 | 2.34 | 15.23 | 16.12 | 3.60 | 1.90x | 0.65x |
| `raytrace_bvh` | `2736244203` | 149.09 | 151.70 | 3.46 | 88.02 | 168.09 | 4.58 | 1.69x | 0.76x |
| `regex_dfa` | `2069872706` | 40.14 | 41.16 | 10.40 | 42.14 | 42.85 | 11.22 | 0.95x | 0.93x |
| `sha256_blocks` | `3455258826` | 23.00 | 23.22 | 2.32 | 26.92 | 27.66 | 3.47 | 0.85x | 0.67x |
| `sieve` | `5133` | 2.51 | 2.74 | 2.70 | 3.52 | 3.67 | 3.50 | 0.71x | 0.77x |
| `simd_hashmap` | `2685332941` | 78.62 | 81.33 | 12.32 | 145.48 | 147.03 | 21.14 | 0.54x | 0.58x |
| `sobel_blur_simd` | `597058509` | 11.16 | 11.62 | 14.53 | 13.59 | 13.84 | 15.36 | 0.82x | 0.95x |
| `sort` | `627399385` | 4.42 | 4.48 | 2.35 | 5.22 | 5.66 | 3.48 | 0.85x | 0.67x |
| `varint_decode` | `750005000000` | 3.21 | 3.82 | 5.18 | 5.84 | 6.43 | 5.98 | 0.55x | 0.87x |
| `work_stealing_queue` | `37784794377` | 150.90 | 152.74 | 2.35 | 21.79 | 25.20 | 3.59 | 6.93x | 0.66x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Token throughput

`tok/s = 100 * 1000 / min_ms` using the whole-process minimum wall time for the CPU columns and the CUDA-event minimum kernel time for the GPU columns.

| Benchmark | B-Plus min (ms) | B-Plus tok/s | Rust min (ms) | Rust tok/s | GPU min (ms) | GPU tok/s | GPU checksum |
|-----------|----------------:|-------------:|--------------:|-----------:|-------------:|----------:|--------------|
| `neuro_tokens` | 41.94 | 2,384.41 | 34.56 | 2,893.18 | unavailable | unavailable | `-` (cannot load nvcuda driver library: nvcuda_load failed with error 2) |

## GPU execution

GPU execution: **unavailable** (cannot load nvcuda driver library: nvcuda_load failed with error 2).
The NVIDIA PTX kernel was not run; no GPU tok/s value is reported.

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 11.77 | 15.97 | 2,039.25 | 1,503.21 |
| `astar_grid` | queries | 200 | 131,072 | 890,734.50 | 525,195.00 | 0.74 | 1.25 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 213.38 | 283.47 | 299.94 | 225.78 |
| `collatz` | starts | 999,999 | 0 | 231.75 | 127.10 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 0.67 | 1.10 | 119,890.89 | 72,971.08 |
| `fib` | call | 1 | 0 | 2,017,200.00 | 3,751,800.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 5.32 | 9.13 | 6,018.36 | 3,505.11 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 225.23 | 398.92 | 710.39 | 401.09 |
| `http_json_serde` | requests | 50,000 | 0 | 761.70 | 3,241.79 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 43.55 | 39.49 | 1,102.31 | 1,215.44 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.79 | 2.04 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 58.33 | 51.53 | 17.15 | 19.41 |
| `matmul` | FMAs | 262,144 | 98,304 | 14.30 | 24.84 | 26.22 | 15.10 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 6.04 | 0.84 | 7.77 | 56.08 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 23.48 | 365.36 | 340.70 | 21.90 |
| `nbody` | pairs | 48,000 | 640,000 | 55.89 | 96.19 | 238.55 | 138.62 |
| `neuro_tokens` | tokens | 100 | 65,536,000 | 436,560.00 | 353,071.00 | 1,501.19 | 1,856.17 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 1.84 | 1.01 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 2,528.31 | 2,801.44 | 14.50 | 13.09 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 4.91 | 5.11 | 203.79 | 195.78 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 354.35 | 422.01 | 180.61 | 151.65 |
| `sieve` | integers | 50,000 | 400,008 | 54.71 | 73.48 | 146.22 | 108.88 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 21.79 | 39.38 | 232.06 | 128.37 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 11.09 | 13.20 | 1,082.48 | 908.95 |
| `sort` | elements | 4,000 | 32,000 | 1,120.40 | 1,415.48 | 7.14 | 5.65 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 3.82 | 6.43 | 785.36 | 466.58 |
| `work_stealing_queue` | tasks | 512 | 0 | 298,310.55 | 49,227.93 | - | - |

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
- Single-threaded cells are pinned to logical CPU 15 to reduce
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
