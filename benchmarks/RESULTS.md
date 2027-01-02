# B-Plus benchmark results

Generated: 2027-01-02 15:18
Compiler: `bpc 0.0.0.10`
2 warm-up run(s) discarded, 5 measured run(s) per cell.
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
| Affinity | all benchmarks are single-threaded and pinned to logical CPU 43 (44 available) |
| LLVM probe | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `rustc -C opt-level=3 -C target-cpu=native` |

## Summary

Lower is better. `-` means no implementation for that benchmark.

| Benchmark | Output | B-Plus min (ms) | B-Plus median (ms) | B-Plus peak RSS (MiB) | Rust min (ms) | Rust median (ms) | Rust peak RSS (MiB) | Time ratio | Memory ratio |
|-----------|--------|------------:|---------------:|--------------:|--------------:|-----------------:|----------------:|-----------:|-------------:|
| `arena_tree` | `1644519634` | 21.39 | 22.31 | 17.68 | 22.75 | 23.43 | 18.64 | 0.94x | 0.95x |
| `astar_grid` | `2560704788` | 142.04 | 143.39 | 2.87 | 127.39 | 129.96 | 3.84 | 1.12x | 0.75x |
| `branch_heavy` | `-6033867028588892585` | 1,417.80 | 1,552.66 | 2.43 | 1,437.52 | 1,521.85 | 3.48 | 0.99x | 0.70x |
| `branchless_filter` | `74997898797782` | 558.84 | 597.05 | 2.43 | 565.60 | 590.83 | 3.48 | 0.99x | 0.70x |
| `byte_scan` | `200` | 33.70 | 34.90 | 3.42 | 37.89 | 37.95 | 4.40 | 0.89x | 0.78x |
| `chacha20` | `2958336011` | 64.94 | 65.37 | 2.43 | 96.88 | 97.62 | 3.46 | 0.67x | 0.70x |
| `collatz` | `525` | 156.41 | 167.51 | 2.43 | 161.04 | 164.28 | 3.47 | 0.97x | 0.70x |
| `const_modulo` | `99999901973707` | 137.54 | 143.55 | 2.43 | 302.49 | 310.18 | 3.48 | 0.45x | 0.70x |
| `conv2d_stencil` | `2886370` | 32.31 | 33.95 | 2.81 | 34.68 | 35.12 | 3.84 | 0.93x | 0.73x |
| `fib` | `2178309` | 3.60 | 3.63 | 2.43 | 5.86 | 6.15 | 3.44 | 0.61x | 0.70x |
| `field_stream` | `701245869` | 133.78 | 136.51 | 2.43 | 38.30 | 39.07 | 3.46 | 3.49x | 0.70x |
| `hash_probe` | `32751545752` | 62.61 | 62.86 | 10.42 | 69.84 | 72.40 | 11.40 | 0.90x | 0.91x |
| `http_json_serde` | `1574608826` | 40.49 | 41.86 | 2.46 | 44.18 | 44.56 | 3.48 | 0.92x | 0.71x |
| `json_scan` | `299812917645950` | 99.66 | 105.46 | 2.43 | 61.55 | 63.53 | 3.46 | 1.62x | 0.70x |
| `loop_sum` | `960000117` | 24.56 | 25.45 | 2.43 | 43.03 | 43.51 | 3.46 | 0.57x | 0.70x |
| `lz_compress` | `986890884` | 71.18 | 74.92 | 6.92 | 102.18 | 105.79 | 7.90 | 0.70x | 0.88x |
| `matmul` | `1572090` | 3.66 | 3.88 | 2.51 | 5.82 | 5.88 | 3.52 | 0.63x | 0.71x |
| `matmul_large` | `805300217` | 396.37 | 398.66 | 8.42 | 398.81 | 407.28 | 9.39 | 0.99x | 0.90x |
| `mixed_pipeline` | `1193249301
650648
458357` | 325.78 | 333.25 | 2.44 | 303.32 | 306.21 | 3.47 | 1.07x | 0.70x |
| `mpmc_pipeline` | `1787346045` | 3.75 | 4.26 | 2.43 | 6.34 | 6.65 | 3.45 | 0.59x | 0.70x |
| `nbody` | `166292` | 4.02 | 4.83 | 2.43 | 6.46 | 7.06 | 3.45 | 0.62x | 0.71x |
| `neuro_tokens` | `4097375674` | 139.44 | 141.19 | 3.68 | 21.29 | 22.41 | 4.07 | 6.55x | 0.90x |
| `parallel_reduce` | `5759998178` | 19.39 | 19.87 | 2.43 | 21.41 | 21.52 | 3.45 | 0.91x | 0.70x |
| `raytrace_bvh` | `2736244203` | 132.44 | 136.53 | 3.56 | 134.72 | 136.64 | 4.54 | 0.98x | 0.78x |
| `regex_dfa` | `2069872706` | 50.99 | 54.67 | 10.51 | 83.73 | 84.55 | 11.48 | 0.61x | 0.92x |
| `sha256_blocks` | `3455258826` | 47.78 | 49.08 | 2.43 | 34.02 | 34.38 | 3.46 | 1.40x | 0.70x |
| `sieve` | `5133` | 3.90 | 4.06 | 2.80 | 5.41 | 6.53 | 3.50 | 0.72x | 0.80x |
| `simd_hashmap` | `2685332941` | 171.19 | 180.24 | 12.43 | 308.71 | 314.80 | 13.41 | 0.55x | 0.93x |
| `sobel_blur_simd` | `597058509` | 15.62 | 16.21 | 14.63 | 18.50 | 19.59 | 15.61 | 0.84x | 0.94x |
| `sort` | `627399385` | 7.05 | 7.21 | 2.45 | 9.60 | 9.73 | 3.47 | 0.73x | 0.71x |
| `sum_xorshift` | `99997691045882` | 517.58 | 520.04 | 2.43 | 526.34 | 547.48 | 3.48 | 0.98x | 0.70x |
| `varint_decode` | `750005000000` | 5.25 | 5.37 | 5.28 | 7.30 | 7.76 | 6.24 | 0.72x | 0.85x |
| `work_stealing_queue` | `37784794377` | 119.73 | 122.47 | 2.43 | 145.70 | 145.86 | 3.47 | 0.82x | 0.70x |
| `xorshift_chain` | `-155520357741887958` | 400.38 | 434.98 | 2.43 | 449.74 | 470.97 | 3.49 | 0.89x | 0.70x |

Time ratio = B-Plus min / Rust min (below 1.00 means B-Plus is faster).
Memory ratio = B-Plus peak RSS / Rust peak RSS (below 1.00 means B-Plus uses less memory).

## Token throughput

`tok/s = 100 * 1000 / min_ms` using the whole-process minimum wall time for the CPU columns and the CUDA-event minimum kernel time for the GPU columns.

| Benchmark | B-Plus min (ms) | B-Plus tok/s | Rust min (ms) | Rust tok/s | GPU min (ms) | GPU tok/s | GPU checksum |
|-----------|----------------:|-------------:|--------------:|-----------:|-------------:|----------:|--------------|
| `neuro_tokens` | 139.44 | 717.17 | 21.29 | 4,697.81 | unavailable | unavailable | `90239850` (checksum mismatch (got 90239850, expected 4097375674)) |

## GPU execution

GPU execution: **unavailable** (checksum mismatch (got 90239850, expected 4097375674)).
The NVIDIA PTX kernel was not run; no GPU tok/s value is reported.

## Latency and throughput

ns/unit and MB/s are computed from the median wall time of the whole process (startup included). Bytes are the logical workload bytes defined in the metadata table below, not hardware memory bandwidth. `-` means no Rust implementation or no meaningful byte-stream denominator.

| Benchmark | Unit | Units | Bytes | B-Plus ns/unit | Rust ns/unit | B-Plus MB/s | Rust MB/s |
|-----------|------|------:|------:|---------------:|-------------:|------------:|-----------:|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 11.16 | 11.71 | 2,151.19 | 2,048.82 |
| `astar_grid` | queries | 200 | 1,449,232 | 716,936.00 | 649,809.50 | 10.11 | 11.15 |
| `branch_heavy` | elements | 200,000,000 | 0 | 7.76 | 7.61 | - | - |
| `branchless_filter` | elements | 200,000,000 | 0 | 2.99 | 2.95 | - | - |
| `byte_scan` | bytes | 209,715,200 | 0 | 0.17 | 0.18 | - | - |
| `chacha20` | blocks | 400,000 | 25,600,000 | 163.42 | 244.06 | 391.62 | 262.23 |
| `collatz` | starts | 999,999 | 0 | 167.51 | 164.28 | - | - |
| `const_modulo` | iterations | 200,000,000 | 0 | 0.72 | 1.55 | - | - |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1.33 | 1.37 | 60,240.87 | 58,224.41 |
| `fib` | call | 1 | 0 | 3,632,600.00 | 6,145,900.00 | - | - |
| `field_stream` | iterations | 3,000,000 | 768,000,000 | 45.50 | 13.02 | 5,625.85 | 19,656.12 |
| `hash_probe` | queries | 250,000 | 40,000,000 | 251.45 | 289.59 | 636.31 | 552.51 |
| `http_json_serde` | requests | 50,000 | 65,536 | 837.16 | 891.11 | 1.57 | 1.47 |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 42.18 | 25.41 | 1,137.92 | 1,888.93 |
| `loop_sum` | iterations | 20,000,000 | 0 | 1.27 | 2.18 | - | - |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 71.45 | 100.89 | 14.00 | 9.91 |
| `matmul` | FMAs | 262,144 | 98,304 | 14.80 | 22.44 | 25.33 | 16.71 |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 2.97 | 3.03 | 15.78 | 15.45 |
| `mixed_pipeline` | rounds | 20,000 | 1,024 | 16,662.50 | 15,310.58 | 0.00 | 0.00 |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 21.32 | 33.26 | 375.26 | 240.53 |
| `nbody` | pairs | 48,000 | 640,000 | 100.70 | 147.09 | 132.41 | 90.65 |
| `neuro_tokens` | tokens | 100 | 1,310,976 | 1,411,880.00 | 224,124.00 | 9.29 | 58.49 |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 1.24 | 1.34 | - | - |
| `raytrace_bvh` | rays | 60,000 | 2,164,488 | 2,275.49 | 2,277.31 | 15.85 | 15.84 |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 6.52 | 10.08 | 153.43 | 99.22 |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 748.86 | 524.62 | 85.46 | 121.99 |
| `sieve` | integers | 50,000 | 400,008 | 81.26 | 130.67 | 98.45 | 61.22 |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 48.28 | 84.32 | 104.72 | 59.96 |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,829,440 | 15.46 | 18.69 | 791.50 | 654.80 |
| `sort` | elements | 4,000 | 32,000 | 1,801.68 | 2,431.95 | 4.44 | 3.29 |
| `sum_xorshift` | elements | 200,000,000 | 0 | 2.60 | 2.74 | - | - |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 5.37 | 7.76 | 558.36 | 386.67 |
| `work_stealing_queue` | tasks | 512 | 0 | 239,198.44 | 284,891.41 | - | - |
| `xorshift_chain` | iterations | 200,000,000 | 0 | 2.17 | 2.35 | - | - |

## Workload metadata

| Benchmark | Unit | Units | Bytes | Workload definition |
|-----------|------|------:|------:|---------------------|
| `arena_tree` | node allocs | 2,000,000 | 48,000,000 | 4 rounds x 500000 node allocations over a single 16000576-byte free-list arena (24-byte node slots + generation stamps); 1 allocation, 0 reallocations |
| `astar_grid` | queries | 200 | 1,449,232 | 200 A* queries on a 128x128 i64 weight grid inside a single 1449232-byte arena (weights, g, closed, heap, stats); 1 allocation |
| `branch_heavy` | elements | 200,000,000 | 0 | 200000000 xorshift64 samples driving unpredictable even/odd branches with wrapping multiply-add and rotate-xor; both sides run the identical streaming loop with seed and count from argv and black_box on input/output |
| `branchless_filter` | elements | 200,000,000 | 0 | 200000000 xorshift64 samples filtered with x > 500000 and summed; both sides run the identical streaming loop with seed and count from argv and black_box on input/output |
| `byte_scan` | bytes | 209,715,200 | 0 | 200 passes x 1048576-byte buffer scanned for Z; both sides allocate one 1 MiB buffer (1 allocation, 0 reallocations) and perform identical passes |
| `chacha20` | blocks | 400,000 | 25,600,000 | 400000 ChaCha20 blocks x 64-byte state |
| `collatz` | starts | 999,999 | 0 | Collatz chains for n = 1..999999 (compute only) |
| `const_modulo` | iterations | 200,000,000 | 0 | 200000000 iterations of acc += i % 1000007 with runtime argv count and black_box on input/output |
| `conv2d_stencil` | cells | 25,563,136 | 2,045,050,880 | 1024 iterations x 158 x 158 stencil cells x (9 reads + 1 write) x 8 B |
| `fib` | call | 1 | 0 | one iterative fib(32) call |
| `field_stream` | iterations | 3,000,000 | 768,000,000 | 3000000 iterations updating a 32-lane i64 plane (32 reads + 32 writes x 8 B) plus branch/bucket pipeline; stack-only, 0 allocations |
| `hash_probe` | queries | 250,000 | 40,000,000 | 250000 binary searches x 20 probes x 8-byte read |
| `http_json_serde` | requests | 50,000 | 65,536 | 50000 JSON build/validate/parse and HTTP response cycles inside a single 65536-byte arena (fixed byte buffers, zero heap strings); 1 allocation |
| `json_scan` | iterations | 2,500,000 | 120,000,000 | 2500000 iterations x (32-byte scan_eq + 16-byte shuffle_lut) |
| `loop_sum` | iterations | 20,000,000 | 0 | 20000000 iterations of sum += (i*i) % 97 (compute only) |
| `lz_compress` | input bytes | 1,048,576 | 1,048,576 | 4 rounds x 262144-byte LZ77 input over a single 4718592-byte arena (input, heads, prev, out); 1 allocation |
| `matmul` | FMAs | 262,144 | 98,304 | 64^3 multiply-adds; dataset = 3 matrices x 64^2 x 8 B |
| `matmul_large` | FMAs | 134,217,728 | 6,291,456 | 512^3 multiply-adds; dataset = 3 matrices x 512^2 x 8 B |
| `mixed_pipeline` | rounds | 20,000 | 1,024 | 20000 rounds of 1024-byte LCG fill, parsing state machine, 64-element sort and reduction over stack buffers; 0 allocations |
| `mpmc_pipeline` | items | 200,000 | 1,600,000 | 200000 sequential transform pipeline items (two hash stages per item) on a single thread; 0 allocations |
| `nbody` | pairs | 48,000 | 640,000 | 4000 steps x 12 ordered pairs; state = 5 f64 arrays x 4 particles x 8 B per step |
| `neuro_tokens` | tokens | 100 | 1,310,976 | 100 tokens x 3 spike ticks x 10240 blocks x 16 i64 words over a single 1310976-byte i64 arena (163840 region words + 32 scratch slots); 2% mask updates; 1 allocation |
| `parallel_reduce` | iterations | 16,000,000 | 0 | 8 x 2000000 sequential LCG reduction iterations (single thread, compute only); 0 allocations |
| `raytrace_bvh` | rays | 60,000 | 2,164,488 | 60000 rays against an 8192-triangle BVH inside a single 2164488-byte arena (vertices, centroids, order, 80-byte nodes, stack); 1 allocation |
| `regex_dfa` | input bytes | 8,388,608 | 8,388,608 | 8388608 input bytes scanned by a parsed regex NFA/DFA built inside a single 10518272-byte arena; 1 allocation |
| `sha256_blocks` | blocks | 65,536 | 4,194,304 | 65536 SHA-256 compression calls on 64-byte blocks |
| `sieve` | integers | 50,000 | 400,008 | sieve up to 50000 over a 50001-entry i64 array |
| `simd_hashmap` | operations | 3,733,334 | 18,874,368 | 1M inserts, 2M lookups, 333334 removals and 200k insert/lookup pairs over 16-byte-group ctrl and table buffers (2 MiB + 16 MiB) |
| `sobel_blur_simd` | pixels | 1,048,576 | 12,829,440 | Sobel over 1024x1024 pixels after horizontal/vertical blur; single 12829440-byte arena (3 x 4276480-byte 1028x2080 byte-pair buffers); 1 allocation |
| `sort` | elements | 4,000 | 32,000 | insertion sort of 4000 i64 values on stack arrays (0 allocations) |
| `sum_xorshift` | elements | 200,000,000 | 0 | 200000000 xorshift64 samples reduced modulo 1000000 and summed; both sides stream the identical sequence without heap buffers (0 allocations) |
| `varint_decode` | values | 1,000,000 | 3,000,000 | 1000000 3-byte varints decoded from a single 3000000-byte payload buffer; 1 allocation |
| `work_stealing_queue` | tasks | 512 | 0 | 512 tasks with cost-scaled sequential compute loops (single thread); 0 allocations |
| `xorshift_chain` | iterations | 200,000,000 | 0 | 200000000 xorshift64 state updates with runtime argv seed/count and black_box on input/output |

## Notes and caveats

- Every benchmark prints a single integer checksum; the runner compares B-Plus and
  Rust output and marks a row with `(!)` on mismatch (the script exits 2).
- B-Plus programs are built with `bpc run --release`: the release pipeline runs
  the MIR optimizer, then `bpc-llvm` (`clang -O3 -march=native`) when clang
  is available, and otherwise falls back to the native x64 `bpc-backend`.
  The `B-Plus backend` and `LLVM probe` rows record which path was used; this
  run used: **LLVM backend (clang -O3 -march=native)**.
- Rust programs are built with `rustc -C opt-level=3 -C target-cpu=native`. Both sides implement the same
  workload and must print the same single-integer checksum.
- `neuro_tokens` runs 100 tokens through 3 ticks of 10240 blocks (16 i64
  words each) over one 1310976-byte i64 arena (163840 region words + 32
  scratch slots), 1 allocation and 0 reallocations on both sides. Both
  implementations use the identical 32-lane max/Galois additive reductions,
  saturating mask updates and deterministic block mixing.
- `field_stream` updates a 32-element i64 plane, then folds a branch/bucket
  pipeline in the same loop. Both sides use stack arrays (`[32]i64`),
  identical arithmetic and zero heap allocations.
- `mpmc_pipeline`, `parallel_reduce` and `work_stealing_queue` are
  deterministic single-thread sequential loops on both sides (identical
  iteration counts, arithmetic and checksums, zero heap allocations).
- `conv2d_stencil` runs a 3x3 Gaussian stencil over a 160x160 flat `i64`
  grid for 1024 iterations with ping-pong buffers; `lz_compress` is an LZ77
  hash-chain encoder (32K buckets, chain depth 12, max match 32) over a
  256 KiB buffer; `simd_hashmap` is a SwissTable-style map using 16-byte
  groups and `scan_eq` for control-byte and empty-slot probing.
- `arena_tree` builds, traverses, prunes (every 7th node) and refills a
  500k-node binary tree four times on a single 16000576-byte free-list arena
  (O(1) free-list, generational handles, 24-byte node slots, 500k generation
  stamps). Both sides perform exactly 1 allocation and 0 reallocations.
- `http_json_serde` builds a small JSON object, validates/parses it, wraps
  it in an HTTP response and inspects status, header and body, all inside a
  single 65536-byte arena with fixed byte buffers (no heap strings, 1
  allocation and 0 reallocations on both sides).
- `regex_dfa` parses a regular expression with a recursive-descent
  parser, builds a Thompson NFA, converts it to a DFA by subset
  construction and scans an 8 MiB deterministic input inside a single
  10518272-byte arena; its Rust mirror performs the same parser/NFA/DFA
  construction and byte scan with the same arena layout.
- `raytrace_bvh` traces 60000 rays against an 8192-triangle terrain
  BVH using exact integer fixed-point geometry (no floating point), so
  the B-Plus and Rust programs produce bit-identical checksums.
- `sobel_blur_simd` runs a separable 3x3 box blur and Sobel Gx/Gy on
  a padded 2048x1024 image stored as byte pairs in a single 12829440-byte
  arena (3 x 4276480-byte buffers); both sides use identical byte-indexed
  reads/writes and scalar loops that LLVM may auto-vectorize.
- `astar_grid` runs 200 A* queries with a binary min-heap, lazy
  deletion and a Manhattan heuristic on a 128x128 weighted grid with
  deterministic obstacles.
- `sha256_blocks` compresses 65536 deterministic 64-byte blocks with
  standard SHA-256; it is the explicit substitute for an AVX2 Base64
  benchmark, because B-Plus's current vector operations cannot express
  the Base64 `VPSHUFB` lookup honestly.
- Every benchmark pair implements the identical algorithm, input size,
  iteration count, memory access pattern and checksum. Buffer benchmarks
  perform exactly 1 allocation and 0 reallocations per side; compute-only
  benchmarks perform 0 allocations on both sides. Staged or asymmetric
  workloads are forbidden and the runner exits 2 on any checksum mismatch.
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
