# B-Plus benchmark results

Generated: 2026-12-22 23:21
Compiler: `bpc 1.0.0-dev`
2 warm-up run(s) discarded, 15 measured run(s) per cell.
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
| Affinity | single-threaded benchmarks pinned to logical CPU 43 (44 available); multi-threaded benchmarks run unpinned |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -O` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 27.77 | 31.97 | 18.00 | 26.68 | 30.67 | 18.57 | 1.04x | 0.97x |
| `astar_grid` | `2560704788` | 60.00 | 61.03 | 3.21 | 63.90 | 66.82 | 4.85 | 0.94x | 0.66x |
| `chacha20` | `2958336011` | 50.93 | 53.27 | 3.20 | 74.72 | 77.97 | 3.48 | 0.68x | 0.92x |
| `collatz` | `525` | 131.41 | 140.04 | 3.20 | 145.62 | 152.75 | 3.48 | 0.90x | 0.92x |
| `conv2d_stencil` | `2886370` | 29.76 | 30.76 | 3.59 | 38.68 | 41.15 | 3.85 | 0.77x | 0.93x |
| `fib` | `2178309` | 4.36 | 4.64 | 3.18 | 5.26 | 5.64 | 3.46 | 0.83x | 0.92x |
| `field_stream` | `701245869` | 8.86 | 9.65 | 3.19 | 42.67 | 44.18 | 3.48 | 0.21x | 0.92x |
| `hash_probe` | `32751545752` | 75.56 | 78.76 | 10.77 | 69.54 | 74.14 | 11.43 | 1.09x | 0.94x |
| `http_json_serde` | `1574608826` | 130.57 | 141.72 | 3.21 | 123.70 | 145.01 | 3.52 | 1.06x | 0.91x |
| `json_scan` | `299812917645950` | 31.69 | 32.65 | 3.20 | 54.52 | 60.97 | 3.48 | 0.58x | 0.92x |
| `loop_sum` | `960000117` | 21.68 | 25.51 | 3.19 | 22.82 | 25.62 | 3.46 | 0.95x | 0.92x |
| `lz_compress` | `986890884` | 43.77 | 48.63 | 7.27 | 41.53 | 45.27 | 7.93 | 1.05x | 0.92x |
| `matmul` | `1572090` | 4.19 | 4.94 | 3.28 | 5.30 | 5.86 | 3.55 | 0.79x | 0.92x |
| `matmul_large` | `805300217` | 69.74 | 74.45 | 8.78 | 112.04 | 115.64 | 9.42 | 0.62x | 0.93x |
| `mpmc_pipeline` | `1787346045` | 72.55 | 85.06 | 3.25 | 127.95 | 196.06 | 3.62 | 0.57x | 0.90x |
| `nbody` | `166292` | 4.54 | 5.49 | 3.19 | 5.95 | 6.53 | 3.46 | 0.76x | 0.92x |
| `neuro_tokens` | `4097375674` | 35.49 | 41.35 | 65.31 | 38.94 | 42.24 | 65.92 | 0.91x | 0.99x |
| `parallel_reduce` | `5759998178` | 6.46 | 7.49 | 3.23 | 8.06 | 9.38 | 3.61 | 0.80x | 0.90x |
| `raytrace_bvh` | `2736244203` | 106.04 | 108.69 | 3.99 | 106.67 | 110.03 | 4.85 | 0.99x | 0.82x |
| `regex_dfa` | `2069872706` | 43.64 | 49.74 | 10.84 | 42.96 | 43.87 | 11.48 | 1.02x | 0.94x |
| `sha256_blocks` | `3455258826` | 31.48 | 33.04 | 3.20 | 32.37 | 34.59 | 3.48 | 0.97x | 0.92x |
| `sieve` | `5133` | 4.74 | 5.18 | 3.39 | 5.33 | 5.69 | 3.52 | 0.89x | 0.96x |
| `simd_hashmap` | `2685332941` | 115.11 | 122.07 | 20.77 | 143.16 | 155.30 | 21.42 | 0.80x | 0.97x |
| `sobel_blur_simd` | `597058509` | 13.37 | 15.45 | 14.99 | 16.84 | 17.39 | 15.64 | 0.79x | 0.96x |
| `sort` | `627399385` | 6.73 | 7.33 | 3.21 | 7.28 | 7.65 | 3.50 | 0.92x | 0.92x |
| `varint_decode` | `750005000000` | 6.21 | 6.95 | 5.62 | 8.15 | 8.81 | 6.27 | 0.76x | 0.90x |
| `work_stealing_queue` | `37784794377` | 19.78 | 20.02 | 3.25 | 20.92 | 22.11 | 3.62 | 0.95x | 0.90x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Token throughput

`tok/s = 100 * 1000 / min_ms` using the whole-process minimum wall time for the 100-token workload.

| Benchmark | B-Plus min (ms) | B-Plus tok/s | Rust min (ms) | Rust tok/s |
|-----------|----------------:|-------------:|--------------:|-----------:|
| `neuro_tokens` | 35.49 | 2,817.68 | 38.94 | 2,568.08 |

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 15.99 | 15.34 | 1,501.32 | 1,564.84 |
| `astar_grid` | queries | 200 | 131,072 | 305,169.50 | 334,122.00 | 2.15 | 1.96 |
| `chacha20` | blocks | 400,000 | 25,600,000 | 133.16 | 194.92 | 480.61 | 328.33 |
| `collatz` | starts | 999,999 | 0 | 140.04 | 152.75 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.20 | 1.61 | 66,480.42 | 49,698.56 |
| `fib` | call | 1 | 0 | 4,636,600.00 | 5,640,500.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 96,000,000 | 3.22 | 14.73 | 9,950.76 | 2,173.03 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 315.05 | 296.56 | 507.85 | 539.52 |
| `http_json_serde` | requests | 50,000 | 0 | 2,834.36 | 2,900.17 | - | - |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 13.06 | 24.39 | 3,675.51 | 1,968.22 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.28 | 1.28 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 46.37 | 43.18 | 21.56 | 23.16 |
| `matmul` | FMAs | 262,144 | 98,304 | 18.83 | 22.36 | 19.92 | 16.77 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 0.55 | 0.86 | 84.50 | 54.40 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 425.29 | 980.30 | 18.81 | 8.16 |
| `nbody` | pairs | 48,000 | 640,000 | 114.40 | 136.08 | 116.55 | 97.98 |
| `neuro_tokens` | tokens | 100 | 65,536,000 | 413,526.00 | 422,443.00 | 1,584.81 | 1,551.36 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 0.47 | 0.59 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,200,000 | 1,811.46 | 1,833.87 | 20.24 | 19.99 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 5.93 | 5.23 | 168.65 | 191.22 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 504.17 | 527.75 | 126.94 | 121.27 |
| `sieve` | integers | 50,000 | 400,008 | 103.64 | 113.86 | 77.19 | 70.27 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 32.70 | 41.60 | 154.63 | 121.53 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,582,912 | 14.74 | 16.59 | 814.29 | 723.37 |
| `sort` | elements | 4,000 | 32,000 | 1,831.25 | 1,913.15 | 4.37 | 4.18 |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 6.95 | 8.81 | 431.95 | 340.50 |
| `work_stealing_queue` | tasks | 512 | 0 | 39,104.10 | 43,175.39 | - | - |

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

## Agent5 tick (release, `--backend llvm`)

2026-12-23, Windows host. Workload: `agent5-bplus/bench/tick.bplus`
(`engine/32_neuro.bplus` prelude + 1,000,000-tick sparse retrieval loop),
compiled with `target/release/bpc.exe build ... --release --backend llvm`
against `rustc -O -C target-cpu=native`. Both engines produce the same
`413186777` result. Measured 7 runs each (first discarded):

| Engine | Min (ms) | Median (ms) | Output |
|---|---:|---:|---:|
| B-Plus release LLVM | 30.63 | 30.94 | 413186777 |
| Rust `-O -C target-cpu=native` | 32.35 | 34.07 | 413186777 |

Ratio by min: `30.63 / 32.35 = 0.95x`; by median: `30.94 / 34.07 = 0.91x`.
Four architecture mechanisms from `docs/FORMAL.md` §8.8.3 (whole-program
dataflow/specialization, SoA layout, heterogeneous cost planner, bounded
e-graph/SAT synthesis) are covered by the workspace tests; the release
compiler rebuild and this Agent5 run confirm the end-to-end pipeline.

