# 5 GB / 44-thread neuro stress harness

`neuro_tokens_5gb.bplus` is a standalone hard stress test, separate from the
27 official `benchmarks/*.bplus` cells. It requires roughly 5 GB of usable RAM
and 44 logical CPUs.

## Workload

- **5,000,000,000 bytes of heap payload** are allocated simultaneously. The
  strict checker caps a single `mem_alloc_zeroed` at 16 MiB, so the harness
  allocates 298 chunks of 16,777,216 bytes and one final chunk of 389,632 bytes:
  `298 * 16777216 + 389632 = 5000000000`. A separate 4 MiB allocation holds the
  chunk base pointers, per-worker contexts, and index tables.
- **All pages are touched before timing the ticks.** Forty-four workers
  initialize disjoint chunks with deterministic vector stores (full 64-byte
  blocks) and meet at an atomic barrier.
- **44 threads, 300 ticks, 150,004,800 pseudo-random 64-byte block jumps.**
  Each thread processes `11,364` blocks per tick (`300 * 44 * 11364`). Chunk
  assignments cycle across all 299 chunks; within the current chunk an
  xorshift32 state generates pseudo-random 64-byte block offsets. Offsets are
  staged in a per-thread index table and consumed as `blocks[table[k]]`, which
  lets `opt_prefetch` insert 4-iterations-ahead prefetches.
- **Vector and plastic algebra.** Every jump feeds an `i32x8` tropical max and
  a `u32x8` Galois sum. When `(mix & 255) < 4` (1.5625% of jumps, ~1.5%), the
  block also drives saturating `#[plastic]` `BitPlane<256>` add/subtract
  updates. The final per-thread accumulators depend on all lane and mask state,
  are returned through `thread_join`, summed in worker order, masked to 32 bits,
  and printed as the single integer checksum to prevent dead-code elimination.

## Run

```powershell
target\release\bpc.exe strict benchmarks\stress\neuro_tokens_5gb.bplus
target\release\bpc.exe run --release benchmarks\stress\neuro_tokens_5gb.bplus `
    -o benchmarks\build\neuro_tokens_5gb.exe
$sw = [Diagnostics.Stopwatch]::StartNew()
& benchmarks\build\neuro_tokens_5gb.exe
$sw.Stop()
```

Run it without CPU affinity pinning so all 44 workers can execute in parallel.
With `clang -O3 -march=native` on a Xeon E5-2696 v4 (22C/44T, 32 GB RAM), a
measured run took 0.83-0.86 s of whole-process wall time, included all
allocation/initialization/ticks, peaked at 4,776.9 MiB RSS, and printed
`4267112559`. One run equals 300 ticks = 100 tokens at 3 spike ticks/token.
This falls in the 500-1200 ms (best) bucket of the stress verdict scale.
