use crate::model::{Node, Vault};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OptimizationFormula {
    pub id: &'static str,
    pub title: &'static str,
    pub tags: &'static [&'static str],
    pub body: &'static str,
}

pub const OPTIMIZATION_FORMULAS: [OptimizationFormula; 18] = [
    OptimizationFormula {
        id: "opt-bit-packing",
        title: "Optimization: bit packing and SWAR masks",
        tags: &["optimization", "formula", "bit_packing", "swar", "simd"],
        body: "Pack fields into 64-bit words: `word = (a & 0xFF) | ((b & 0xFF) << 8) | ((c & 0xFF) << 16)`. Extract with `(word >> shift) & mask`. SWAR compares four bytes in parallel: `((x ^ y) - 0x01010101) & ~(x ^ y) & 0x80808080`. Use masks instead of per-field branches; prefer shifts and and-masks over division or remainder by powers of two.",
    },
    OptimizationFormula {
        id: "opt-lut-synth",
        title: "Optimization: LUT synthesis for branchless decisions",
        tags: &["optimization", "formula", "lut", "branchless", "when"],
        body: "Replace small decision trees with a table lookup: `index = clamp(value, 0, 7)` then `result = table[index]`. For binary predicates use `index = (value > 0) as i64` and `result = a + index * (b - a)`. For modulo ranges use multiply-high reduction: `q = ((n as u128 * magic) >> shift) as i64; r = n - q * d`. LUT synthesis removes avoidable branches inside loops.",
    },
    OptimizationFormula {
        id: "opt-polyhedral-nd",
        title: "Optimization: polyhedral loop nests and tiling",
        tags: &["optimization", "formula", "polyhedral", "tiling", "loop"],
        body: "For an n-dimensional loop nest with bounds `0 <= i < N`, apply affine scheduling `theta(i, j) = (i + s*j, j)` to improve locality. Tile loops with `TILE = 64`: `for ii in 0..N step TILE { for jj in 0..M step TILE { for i in ii..min(ii+TILE,N) { for j in jj..min(jj+TILE,M) { ... } } } }`. Interchange loops so the innermost stride is 1 and fuse adjacent loops over the same bounds.",
    },
    OptimizationFormula {
        id: "opt-memory-pack",
        title: "Optimization: 64-byte memory packing and alignment",
        tags: &["optimization", "formula", "memory_pack", "align64", "cache"],
        body: "Align hot buffers to 64-byte cache lines: `Aligned<64, [N]i64>`. Pack field sizes so structs have no padding: order fields largest-first and size to 64 bytes. Process arrays in contiguous 64-byte tiles: 8 i64 lanes per cache line. Hoist allocations out of loops and reuse one arena buffer; avoid `str_concat` inside loops.",
    },
    OptimizationFormula {
        id: "opt-interval-knownbits",
        title: "Optimization: Interval times KnownBits",
        tags: &["optimization", "formula", "interval", "knownbits", "range"],
        body: "Track interval `[lo, hi]` and known bits `(known_zero, known_one)`. Intersection narrows ranges: `lo = max(lo, other.lo); hi = min(hi, other.hi)`. For `x & mask` every bit outside mask becomes known zero. For `x >> k` where `lo >= 0` bits shift down. Use proved `0 <= x <= 255` to replace `x / 4` with `x >> 2` and `x % 8` with `x & 7`; use bounds checks to remove overflow-prone additions.",
    },
    OptimizationFormula {
        id: "opt-branch-to-math",
        title: "Optimization: branch to arithmetic or LUT",
        tags: &["optimization", "formula", "branch", "select", "arithmetic"],
        body: "Convert boolean returns: `if cond { return true }\nreturn false` becomes `return cond`; negated form becomes `return !cond`. Convert min/max to select formulas: `r = a + ((b - a) & -((b < a) as i64))`. Convert abs: `sign = x >> 63; return (x ^ sign) - sign`. Replace parity tests `x % 2 == 0` with `(x & 1) == 0`. Eliminate branches from hot loops with multiply-mask arithmetic.",
    },
    OptimizationFormula {
        id: "opt-granlund-div",
        title: "Optimization: Granlund-Montgomery division by constants",
        tags: &["optimization", "formula", "granlund", "division", "magic"],
        body: "For constant divisor `d` choose magic `M = floor(2^(32+l)/d) + 1`, shift `l = ceil(log2(d))`, then `q = (n * M) >> (32+l)`, correcting when `n` is signed. Division by power of two with proven non-negative `n` is `n >> k`; remainder is `n & ((1 << k) - 1)`. Never leave variable divisions inside inner loops when interval bounds prove the divisor range.",
    },
    OptimizationFormula {
        id: "opt-swar-simd",
        title: "Optimization: SWAR and SIMD lane batching",
        tags: &["optimization", "formula", "swar", "simd", "vectorize"],
        body: "Process 2/4/8 lanes per instruction with explicit lane masks: `sum = (a & M) + (b & M)`; carry-safe compare `((a | H) - (b & ~H)) ^ ((a ^ ~b) & H)`. For B-Plus vector arrays use `Aligned<64, [8]i64>` and unroll loops by 4 with independent accumulators so LLVM emits SIMD without dependencies. Reduce branch count per element by computing masks once outside the loop.",
    },
    OptimizationFormula {
        id: "opt-z2-64-inverse",
        title: "Law: modular inverse in Z/2^64Z via Newton-Raphson",
        tags: &["optimization", "formula", "math", "modular", "inverse"],
        body: "For odd `a`, inverse modulo 2^64 satisfies `inv = 1; inv *= 2 - a * inv` repeated 6 times with wrapping u64 arithmetic (each step doubles correct bits: 1->2->4->8->16->32->64). Division by odd constant `d` becomes `q = ((n as u128) * inv as u128) >> 64` with sign correction; division by 2^k becomes `n >> k` and remainder `n & ((1<<k)-1)`.",
    },
    OptimizationFormula {
        id: "opt-anf-qmc",
        title: "Law: ANF (Zhegalkin) and Quine-McCluskey branch folding",
        tags: &["optimization", "formula", "math", "boolean", "anf", "swar"],
        body: "Every boolean function over GF(2) has unique algebraic normal form `f(x) = XOR over subsets S of AND_{i in S} x_i`. Convert truth table with Mobius transform `a[mask] ^= a[mask without bit]`; evaluate branchlessly with XOR/AND masks. Quine-McCluskey merges minterms differing in one bit into prime implicants; small decision trees become `(mask & term) == term` bit expressions removing all if/else mispredictions.",
    },
    OptimizationFormula {
        id: "opt-gf2n",
        title: "Law: Galois field GF(2^n) arithmetic and hash tables",
        tags: &["optimization", "formula", "math", "galois", "gf2n", "hash"],
        body: "GF(2^8) multiplication uses carry-less mask multiply reduced by `x^8 + x^4 + x^3 + x + 1` (0x11b): `p = 0; repeat 8 { p ^= a & (0 - (b & 1)); hi = a & 0x80; a = (a << 1) & 0xFF; b >>= 1; if hi != 0 { a ^= 0x1b } }`. GF(2^64) uses polynomial `x^64 + x^4 + x^3 + x + 1` (0x1b) and shift-XOR; implement CRC, error correction, and VPSHUFB lookup permutations with table-free constant-time formulas.",
    },
    OptimizationFormula {
        id: "opt-monoid-simd",
        title: "Law: monoid and semiring reductions to parallel SIMD",
        tags: &[
            "optimization",
            "formula",
            "math",
            "monoid",
            "semiring",
            "reduce",
        ],
        body: "A loop `total = combine(total, a[i])` is vectorizable when `combine` is associative with identity `e`: split into independent lane accumulators `acc0..acc3 = e`, fold each lane, then combine lanes once. Distributive semiring expressions `sum(a[i] * k)` hoist constants: `k * sum(a[i])`; integer overflow is ruled out using interval bounds before reassociation.",
    },
    OptimizationFormula {
        id: "opt-graph-topo",
        title: "Law: dependency DAG, topological cut and critical path",
        tags: &[
            "optimization",
            "formula",
            "math",
            "graph",
            "dag",
            "parallel",
        ],
        body: "Build dependency DAG of statements/functions: edge `u -> v` when `v` reads a value written by `u`. Kahn topological order exposes independent branches for parallel workers; critical path length is `dist[v] = weight[v] + max dist[pred]`. Minimal cut partitions hot loops and independent branches across cores while preserving observable order of effects.",
    },
    OptimizationFormula {
        id: "opt-chebyshev-pade",
        title: "Law: Chebyshev and Pade approximations for transcendentals",
        tags: &[
            "optimization",
            "formula",
            "math",
            "chebyshev",
            "pade",
            "approx",
        ],
        body: "Approximate smooth functions on interval [a,b] with Chebyshev nodes `x_k = (a+b)/2 + (b-a)/2 * cos(pi*(k+0.5)/N)` and polynomial coefficients `c_j = (2/N) sum f(x_k) T_j(t_k)`. Pade [m/n] matches Taylor coefficients through rational `P(x)/Q(x)` near zero, with error bounded on the interval. Replace sin/exp/log/sqrt hot calls with fixed-degree polynomials when guaranteed error is below target ULP; range-reduce first.",
    },
    OptimizationFormula {
        id: "opt-lattice-overflow",
        title: "Law: Interval times KnownBits lattice and overflow proofs",
        tags: &[
            "optimization",
            "formula",
            "math",
            "lattice",
            "interval",
            "knownbits",
            "overflow",
        ],
        body: "Product lattice `(Interval x KnownBits)` join narrows ranges and bit knowledge. Overflow proof: signed add is safe when `min + min >= MIN && max + max <= MAX`; unsigned add when `max <= MAX - other_max`; multiply check sign extremes or use checked bound `a <= MAX / b`. Known zero/one masks prove shift counts `< width` and divisibility by powers of two before rewriting division to shifts and masks.",
    },
    OptimizationFormula {
        id: "opt-crc-galois",
        title: "Law: CRC, Galois network codes and slicing-by-8",
        tags: &[
            "optimization",
            "formula",
            "math",
            "crc",
            "galois",
            "network",
            "gf2n",
        ],
        body: "CRC over GF(2)[x] is polynomial remainder; reflected CRC tables derive from `table[b] = fold(b, poly)`. Slicing-by-8 processes 8 bytes per iteration combining GF(2) linear tables; CRC32C and CRC64 use reflected polys `0x82f63b78` and `0x42f0e1eba9ea3693`. Network parity uses XOR sums; Reed-Solomon erasure decoding uses `GF(2^8)` log/exp tables and Forney syndromes. Prefer shift/XOR loops with masks for constant-time hashes.",
    },
    OptimizationFormula {
        id: "opt-fast-roots-permute",
        title: "Law: fast integer roots, Pade and bit permutations",
        tags: &[
            "optimization",
            "formula",
            "math",
            "sqrt",
            "icbrt",
            "bitperm",
            "pade",
        ],
        body: "Integer square root via Newton `x = (x + n / x) >> 1` on an overestimate converges quadratically; verify `x*x <= n < (x+1)*(x+1)`. Integer cube root uses scaled Newton `x = (2*x + n/(x*x))/3` with u128 intermediates. Bit reversals/permutations use butterfly swaps `x = ((x >> 1) & 0x5555...) | ((x & 0x5555...) << 1)`, then 2/4/8/16/32-bit stages; arbitrary permutations use composable masks and shifts or PDEP/PEXT where available.",
    },
    OptimizationFormula {
        id: "opt-atomics-lockfree",
        title: "Law: lock-free atomics with Acquire/Release ordering",
        tags: &[
            "optimization",
            "formula",
            "math",
            "atomics",
            "lockfree",
            "acquire",
            "release",
        ],
        body: "Publish data with store `Release` after writing payload; readers load `Acquire` to establish happens-before. Compare-exchange uses `AcqRel` on success and `Acquire` on failure; counters use `Relaxed` where no data dependency exists. Single-producer ring buffer publishes `tail` with Release and consumes `head` with Acquire; seqlock increments odd/even with AcqRel and validates sequence after reading. Use `fetch_add`, `fetch_or`, and CAS loops with backoff; never mix Relaxed publication with payload writes.",
    },
];

pub fn add_math_laws(vault: &mut Vault) {
    let nodes = [
        (
            "law-lattice-interval",
            "Law: lattice interval times KnownBits",
            "Interval `[lo, hi]` is a lattice under intersection; KnownBits carries `(known_zero, known_one)`. Join narrows both domains: `lo=max(lo1,lo2)`, `hi=min(hi1,hi2)`, known bits intersect. Prove `0 <= x < 2^k` before turning `/ 2^k` into `>> k` and `% 2^k` into `& (2^k-1)`; rule out signed overflow with `lo + lo <= hi + hi` bounds.",
        ),
        (
            "law-ring-z64",
            "Law: ring Z/2^64Z and multiplicative inverse",
            "Elements of Z/2^64Z wrap modulo 2^64. Odd elements form a group under multiplication. Newton iteration `x = x * (2 - a*x)` doubles inverse precision, enabling exact division-free constant division and reciprocal multiplication with shifts.",
        ),
        (
            "law-galois-gf2n",
            "Law: Galois field GF(2^n)",
            "GF(2^n) has characteristic two; addition is XOR, multiplication is carry-less polynomial multiplication modulo an irreducible polynomial (`0x11b` for GF(2^8), `x^64+x^4+x^3+x+1` for GF(2^64)). Inverse via exponentiation `a^(2^n-2)` or extended Euclid. Used for hashes, ECC, CRC and branchless table lookups.",
        ),
        (
            "law-anf-swar",
            "Law: Zhegalkin ANF and SWAR branch folding",
            "Boolean formulas over GF(2) reduce to algebraic normal form with XOR/AND only. Mobius transform over truth masks yields coefficients in O(n 2^n). Quine-McCluskey merges implicants; nested `if/&&/||` chains fold into branchless bit masks and SWAR lane operations.",
        ),
        (
            "law-polyhedral-cache",
            "Law: polyhedral scheduling and 64-byte cache tiling",
            "Affine loop nests are scheduled by unimodular transformations preserving lexicographic order. Tile loops by 64 bytes (`8 x i64`) so each inner iteration touches one cache line; interchange loops to stride-1 access and combine monoid reductions along independent lanes.",
        ),
        (
            "law-chebyshev-pade",
            "Law: Chebyshev interpolation and Pade rational approximation",
            "Chebyshev nodes minimize interpolation error on a closed interval; coefficients are computed by discrete cosine projection. Pade approximants match derivatives at a point using rational functions and replace costly transcendentals with bounded-error polynomial arithmetic in hot paths.",
        ),
        (
            "law-crc-galois-network",
            "Law: CRC, Galois fields and network erasure codes",
            "CRC and network checksums are GF(2) polynomial arithmetic: addition is XOR, multiplication is carry-less with reduction modulo the generator polynomial. Slicing-by-8 uses linear GF(2) tables for eight bytes per step; Reed-Solomon parity and erasure recovery operate over GF(2^8) with primitive polynomial 0x11d and log/exp tables.",
        ),
        (
            "law-fast-roots-bitperm",
            "Law: fast integer roots, Padé and bit permutations",
            "Integer nth roots use Newton iteration with initial power-of-two upper bounds and exact correction; Newton for sqrt doubles bits per step. Bit permutation networks factor any mask permutation into log(width) butterfly stages of shifts and masks; PEXT/PDEP accelerate arbitrary bit gathers/scatters. Padé approximants match derivatives at a point to bound rational approximation error.",
        ),
        (
            "law-atomics-ordering",
            "Law: lock-free atomics Acquire/Release memory ordering",
            "Release store and Acquire load synchronize publication of immutable payload; AcqRel RMW establishes both directions. Relaxed is valid only for independent counters and statistics where no other memory is ordered. Lock-free ring buffers use monotonic sequence counters with CAS; seqlocks use odd/even sequence checks and Acquire loads to avoid torn reads without blocking.",
        ),
    ];
    for (id, title, body) in nodes {
        let _ = vault.insert(Node::new(
            id,
            6,
            title,
            &["math", "axiom", "formula", "l6"],
            body,
        ));
    }
}

pub fn add_optimizations(vault: &mut Vault) {
    for formula in &OPTIMIZATION_FORMULAS {
        let _ = vault.insert(Node::new(
            formula.id,
            6,
            formula.title,
            formula.tags,
            formula.body,
        ));
    }
}

pub fn optimization_formula(id: &str) -> Option<&'static OptimizationFormula> {
    OPTIMIZATION_FORMULAS
        .iter()
        .find(|formula| formula.id == id)
}
