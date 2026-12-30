# Математическая шпаргалка B-Plus

Сводка формул, определений и констант проекта с перекрёстными ссылками на
подробные документы. Все утверждения согласованы с
[LANGUAGE_MODEL.md](LANGUAGE_MODEL.md), [FORMAL.md](FORMAL.md),
[NEURO.md](NEURO.md), [VAULT.md](VAULT.md), [RUNTIME.md](RUNTIME.md) и
[OPTIMIZATION.md](OPTIMIZATION.md).

## 1. Язык и семантика

```text
B-Plus = (Σ, G, Γ, ⊢, C, ⟦·⟧, Compile)
Σ — алфавит Unicode
G — грамматика (bpc-parser)
Γ — контекст типов; ⊢ — суждение типизации
C — чекеры: typecheck, borrow, strict
⟦·⟧ : Expr → (State ⇀ Val)
Compile : Gas ⊢ Source → Either Diag (Image × Proof)
```

Состояние исполнения и трасса:

```text
σ = (ρ, m, p)            ρ : Var ⇀ ℤ_{2^64},  m : Addr ⇀ ℤ_{2^64}
⟦i⟧ : State ⇀ State      ⟦e⟧_σ ∈ ℤ_{2^64}
run(P, input) = ω ⟺ ⟨P, m₀(input)⟩ →* ⟨v, m⟩ ∧ ω = obs(m)
```

Замена допустима, если `∀σ: σ ⊨ P ⇒ ⟦l⟧_σ = ⟦r⟧_σ` (или обе `⊥`).
Арифметика — в кольце `ℤ / 2^64ℤ` (с знаковой интерпретацией `i64` в
`[-2^63, 2^63-1]`); `nsw`/`nuw`/`inbounds` выдаются только при
доказанном отсутствии переполнения.

Строгость `bpc-strict` — наименьшая неподвижная точка множества правил
вывода над абстрактным состоянием; `total`-функция обязана иметь
терминирующую меру (`decreases`), контракт — `{P} f {Q}`.

## 2. Память и раскладка

```text
align_up(x, a) = ⌈x / a⌉ · a
offset(f₀) = 0
offset(fᵢ) = align_up(offset(fᵢ₋₁) + size(fᵢ₋₁), align(fᵢ))
size(S) = align_up(offset(last) + size(last), align(S))
LE: word32 = b₀ + 2^8·b₁ + 2^16·b₂ + 2^24·b₃
SoA: a₀ = 0, a_k = ⌈(a_{k−1} + w_{k−1}) / w_k⌉ · w_k
```

`view`-структуры `field Name : Bytes<N>` читают память без копии;
выравнивание 64 байта для векторов/бит-планов. Подробно —
[ZERO_COPY.md](ZERO_COPY.md).

## 3. Интервалы и KnownBits

```text
I^♯ = { [lo, hi] | lo, hi ∈ ℤ ∪ {−∞, +∞}, lo ≤ hi }
γ([lo, hi]) = { x ∈ ℤ | lo ≤ x ≤ hi },  α(S) = [min S, max S]
[lo₁,hi₁] + [lo₂,hi₂] = [lo₁+lo₂, hi₁+hi₂]
[lo₁,hi₁] − [lo₂,hi₂] = [lo₁−hi₂, hi₁−lo₂]
min = [min(lo₁,lo₂), min(hi₁,hi₂)]
max = [max(lo₁,lo₂), max(hi₁,hi₂)]
[lo,hi] & [lo',hi'] ⊆ [0, min(hi,hi')]  (lo, lo' ≥ 0)
lfp(F) = ⋃_{n≥0} F^n(⊥̂),  F(X) = X ∪ ⋃_b transfer_b(X)
```

```text
z(x & y) = z(x) ∪ z(y)      o(x & y) = o(x) ∩ o(y)
z(x | y) = z(x) ∩ z(y)      o(x | y) = o(x) ∪ o(y)
z(x ^ y) = (z(x)∩z(y)) ∪ (o(x)∩o(y))
o(x ^ y) = (z(x)∩o(y)) ∪ (o(x)∩z(y))
```

## 4. Оптимизация и синтез

```text
специализация: σ = (f, [c₁,…,cₙ]), f_σ(p) = Const(cᵢ) при cᵢ ≠ ⊥
тропическое:   x ⊕ y = max(x, y), x ⊗ y = sat_add(x, y), 0_𝕋 = −∞
e-graph:       E_{k+1} = close(E_k ∪ R(E_k)), k < MAX_ROUNDS = 128
стоимость:     cost(Const)=cost(Var)=0, cost(Mul)=2, cost(Binary)=1
извлечение:    e* = argmin_{e ≡ e₀} cost(e)
CEGIS:         sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^{idx(a)}, k ≤ 3
полиэдрально:  A·i − A'·i' = c,  θ(i)=c·i+c₀,  (i→i') ⇒ θ(i) ≤ θ(i')
```

Гетерогенная стоимость:

```text
T = min(workers, units) · lanes · bandwidth
box = units · max(8, bytes_per_unit) + 64
compute = ⌈box / T⌉
cost = compute + phases · workers + [nodes > 1] · ⌈compute / 32⌉
phases = 2 или 2·depth(wavefront)
```

### 4.1. Векторы и SIMD

```text
тип: Simd<T,N> = TxN,  T ∈ {i8,u8,i16,u16,i32,u32,i64,u64,f32,f64}
границы: 1 ≤ N ≤ 64,  N · sizeof(T) ≤ 256 байт
Bytes<N>: N > 0;  BitPlane<N>: N mod 8 = 0, N/8 ∈ {1,2,4,8,16,32}
элементно: (x op y)_i = wrap_w(x_i op y_i),  i = 0..N−1
int-вектор: + − & | ^ ~ == !=;  float-вектор: + − * / == !=
порядок: (x ≤ y) = ∀i. x_i ≤ y_i   (аналогично <, ≥, >; результат bool)
simd_max(a,b)_i     = max(a_i, b_i)
simd_cmpeq(a,b)_i   = w-битная маска всех единиц, если a_i = b_i, иначе 0
simd_movemask(v)    = Σ_{i=0..N−1} bit_{w−1}(v_i) · 2^i      (i64)
simd_reduce_max(v)  = max_i v_i                               (скаляр T)
SSE2: 16 байт = 128 бит; AVX2: 32 байта = 256 бит (иначе 2×SSE2)
```

### 4.2. GPU-модель

```text
PTX: .version 8.8, .target sm_120, .address_size 64
SPIR-V: версия 1.5 (0x0001_0500), Shader, Logical GLSL450,
        GLCompute, LocalSize = [64,1,1], local-size ≤ 3 чисел
HLSL: pipeline → #include "/Engine/Public/Platform.ush",
      Texture2D tN / RWTexture2D uN, StructuredBuffer<T>,
      [numthreads(x,y,z)], void pass(uint3 tid : SV_DispatchThreadID)
GPU-layout: |S| mod 16 = 0 (top-level), off_i = align_up(prev, align(τ_i)),
            align(τ_i) = natural(τ_i), no #[packed], no #[align]
LAUNCH_LANES = 64, ELEMENT_BYTES = 8, GF_WORDS = 4, GF_REDUCTION = 0x425
gpu-bench: TOKEN_COUNT = 100, BUFFER_BYTES = 16_384_000,
           OUTPUT_BYTES = 400, SCRATCH_BYTES = 12_800,
           EXPECTED_CHECKSUM = 4_097_375_674
WebGPU/WGSL (bpc-neuro): SNN_BATCH 128..512, AXES = 7, WORDS_PER_AXIS = 8,
           STATE_STRIDE = 59, потолок 4096 нейронов, 64 тика
```

## 5. Нейро-алгебры

```text
7D-состояние: S = (P₀,…,P₆), P_a ∈ {0,1}^256, |S| = 1792 бита
резонанс:     resonance(S,S') = Σ_a popcount(P_a ∧ P'_a)
мембрана:     u_i(t+1) = leak(u_i(t)) + Σ_j w_ij·s_j(t) − inhibition_i(t)
leak(u):      u − sign(u)·⌊|u|/4⌋  (LEAK_DIVISOR = 4)
спайк:        s_i(t) = 1 ⟺ u_i(t) ≥ θ_l ∧ refractory_i(t)=0
порог:        48, границы [4, 4096], цель 2–5% спайков
STDP:         w_ij ← clamp(w_ij + Δ · (r·Δt_ij − error_penalty(e)))
error_penalty: E0521/E0522 → 3, E0584 → 4, иначе 2
```

```text
тернарная упаковка: 5 тритов/байт, 3⁰..3⁴ = 1,3,9,27,81, диапазон 0..242
GF(256):     M = [[a,b],[c,d]], det = ad ⊕ bc, M⁻¹ = det⁻¹·[[d,b],[c,a]]
GF-xtime:    4 слова/блок, reduction = 0x425, перенос через старший бит слова
dual:        (a+bε)(c+dε) = ac + (ad+bc)ε,  ε² = 0
тропическая матрица: C_ij = ⊕_k (A_ik ⊗ B_kj), NEG_INFINITY = i64::MIN/4
LSH:         LSH_BITS = 7·256 = 1792, FWHT: H_n² = n·I, O(n log n)
FNV-1a:      h ← (h ⊕ byte) · 0x100000001b3 (mod 2^64), h₀ = 0xcbf29ce484222325
synapse_batch: SYNAPSES_PER_LANE = 64, GF_WORDS = 4, GF_REDUCTION = 0x425
GPU brain:   GPU_LAYERS = 4; SNN STATE_STRIDE = 59, POTENTIAL_OFFSET = 56,
             REFRACTORY_OFFSET = 57, SPIKE_OFFSET = 58
oracle:      reward = 1000·success − 500·syntax − 200·style (floor −4000)
             timeout: rust compile 30 с, test 10 с, quality 30 с
```

## 6. Vault

```text
CORE = 0x1f (L1–L5), SANDBOX = 0x60 (L6–L7), ALL = 0x7f
BITPLANE_BITS = 512, MAX_NODES = 1_500_000, FORMAT_VERSION = 5
plane_similarity(P,Q) = |P∩Q| / |P∪Q|   (порог 0.7)
IDF(t) = ln(1 + (N − df(t) + 0.5)/(df(t) + 0.5))
norm(tf,dl) = tf·(K1+1) / (tf + K1·(1 − B + B·dl/avgdl))
K1 = 1.2, B = 0.75
score(d) = Σ_t IDF(t)·weight(t)·norm(tf_d(t), dl_d)
         + 4·header + 3·tags + 2·[needle] + 12·[E-код]
weights:  direct 1.0, stem 0.9, synonym 0.35, prefix 0.5
активация: factor = 1 + min(√w·0.15, 1.5), scale 0.35, cap 6.0
триграммы: cos(A,B) = |A∩B| / √(|A|·|B|)
бюджет:   BYTES_PER_TOKEN = 4, DEFAULT_BUDGET = 1800
briefing: BRIEFING_LIMIT = 1500;  context: DEFAULT_CONTEXT_CHARS = 7600
```

## 7. Рантайм

```text
PE: KERNEL32 = 38, KERNELBASE = 3, WS2_32 = 19, TOTAL = 60
    DESCRIPTOR_SIZE = 80, IAT_SIZE = 60·8 = 480 байт
xorshift64*: x ^= x >> 12; x ^= x << 25; x ^= x >> 27
             next = x · 0x2545F4914F6CDD1D (mod 2^64)
seed₀ = 0 → 0x9E3779B97F4A7C15
clobber: safe(call) ⟺ live_after(call) ∩ clobber(call) = ∅
services: Clock, Fs, Net, Random, Stdio
providers: Clock.{Manual,Fixed}, Fs.Mem, Random.Fixed, Net.Mock, Stdio.Capture
SIMD: SIMD_WARP_LANES = 32, SIMD_MAX_LANES = 64, SIMD_MAX_BYTES = 256
CRC32C: полином 0x82F6_3B78 (SSE4.2 _mm_crc32_u64/u8 → scalar)
checksum: internet_checksum = !fold32(Σ 16-битных слов) (RFC 1071)
dispatch: (AVX2, SSE2, SSE4.2, scalar) по CPUID+XGETBV
```

## 8. Сводная таблица констант

| Подсистема | Константа | Значение |
|------------|-----------|----------|
| язык | версия `bpc` | `0.0.0.10` |
| workspace | крейтов | 24 |
| диагностика | активных кодов | 187 (`E0001`…`E0702`) |
| нейро | `AXES`, `PLANE_BITS` | 7, 256 |
| нейро | `BRAID_BITS`, `REFRACTORY_TICKS` | 1792, 12 |
| нейро | `LEAK_DIVISOR`, `LAYER_THRESHOLD` | 4, 48 |
| нейро | `DEFAULT_NEURONS`, `DEFAULT_TICKS` | 4096, 4 |
| нейро | `TILE_WEIGHTS`, `KEEP_PERCENT` | 256, 25 |
| нейро | `LSH_KIND`, `TRANSITION_KIND`, `EPISODE_KIND` | `0x7D000001`..`0x7D000003` |
| vault | `BITPLANE_BITS`, `MAX_NODES` | 512, 1 500 000 |
| vault | `K1`, `B`, `ECODE_BONUS` | 1.2, 0.75, 12 |
| vault | `SIMILARITY_THRESHOLD` | 0.7 |
| vault | `BRIEFING_LIMIT`, `DEFAULT_BUDGET` | 1500, 1800 |
| vault | `DEFAULT_CONTEXT_CHARS` | 7600 |
| рантайм | `IAT_SIZE`, `DESCRIPTOR_SIZE` | 480, 80 |
| рантайм | `MAX_FILE_BYTES`, `MAX_SCAN_DEPTH` | 65 536, 8 |
| верификация | `DEFAULT_PROGRAMS`, `VERIFY_WINDOW` | 32, 1 000 000 |
| синтез | `MAX_ROUNDS` (e-graph) | 128 |
| SIMD | `SIMD_WARP_LANES`, `SIMD_MAX_LANES`, `SIMD_MAX_BYTES` | 32, 64, 256 |
| GPU | PTX `.version` / default target | 8.8, `sm_120` |
| GPU | SPIR-V version / default `LocalSize` | 1.5, `[64,1,1]` |
| GPU | `LAUNCH_LANES`, `ELEMENT_BYTES` | 64, 8 |
| GPU | `EXPECTED_CHECKSUM` (`gpu-bench`) | 4 097 375 674 |
| GPU | `TOKEN_COUNT`, `BUFFER_BYTES`, `OUTPUT_BYTES`, `SCRATCH_BYTES` | 100, 16 384 000, 400, 12 800 |
| нейро | `SYNAPSES_PER_LANE`, `GF_WORDS`, `GF_REDUCTION` | 64, 4, `0x425` |
| нейро | `GPU_LAYERS`, `STATE_STRIDE` | 4, 59 |
| нейро | `DEFAULT_WORKERS` (verify pool) | 22 |

## 9. Почему формулы сведены в один документ

| Решение | Причина |
|---------|---------|
| единая нотация `⟦·⟧`, `σ`, `⊑`, `lfp` | одна семантика от языка до бэкенда |
| формулы с константами | документация и код сверяются по числам, а не по описаниям |
| ссылки на подсистемные документы | детальный контекст не раздувает шпаргалку |
| таблица констант | быстрый аудит устаревших значений при изменениях |

## 10. Ссылки

- [LANGUAGE_MODEL.md](LANGUAGE_MODEL.md) — модель языка и «почему так»;
- [FORMAL.md](FORMAL.md) — теоремы и доказательства;
- [NEURO.md](NEURO.md) — нейро-подсистема;
- [VAULT.md](VAULT.md) — 7D vault;
- [RUNTIME.md](RUNTIME.md) — рантайм и бэкенды;
- [OPTIMIZATION.md](OPTIMIZATION.md) — оптимизация и синтез;
- [TOOLING.md](TOOLING.md) — CLI, LSP, MCP.
