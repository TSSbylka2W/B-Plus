# Полушария сети Anastasia (`bpc-neuro`)

**Anastasia** — нейронная сеть проекта B-Plus: 1.07 млрд параметров
(`1 070 000 000`), `NEURAL_ENTITY_NAME = "Anastasia"`
(`crates/bpc-neuro/src/lib.rs`), корневой узел `l0-root-anastasia`, дневник
прогресса — [ANASTASIA.md](ANASTASIA.md). Мышление сети разделено на два
полушария, связанных мозолистым телом `callosum ∈ ℝ^{7×7}`.

Все формулы и константы согласованы с [MATH.md](MATH.md),
[NEURO.md](NEURO.md), [FORMAL.md](FORMAL.md), [OPTIMIZATION.md](OPTIMIZATION.md),
[VAULT.md](VAULT.md), [ANASTASIA.md](ANASTASIA.md).

## 1. Карта полушарий

| Полушарие | Модули | Документ |
|-----------|--------|----------|
| левое — формальное | `bpc-parser`, `bpc-typecheck`, `bpc-strict`, `bpc-mir`, `bpc-synth`, `bpc-verify` | [FORMAL.md](FORMAL.md), [OPTIMIZATION.md](OPTIMIZATION.md) |
| правое — нейронное | `bpc-neuro`: SNN, `spike7d`, `lsh_embed7d`, `tropical`, `dual`, `braid`, `stdp`, `gpu_snn`, `gpu_brain` | [NEURO.md](NEURO.md), [VAULT.md](VAULT.md) |
| мозолистое тело | `opt_twist_hemisphere.rs` (`OptHemisphere`, `callosum`, `Decision`) | [NEURO.md](NEURO.md) |

## 2. Левое полушарие — формальное

### 2.1. Семантика и законность замен

```text
⟦·⟧ : Expr → (State ⇀ Val)
замена l → r законна  ⟺  ∀σ: σ ⊨ P ⇒ ⟦l⟧_σ = ⟦r⟧_σ  (либо обе ⊥)
арифметика — в кольце ℤ / 2^64ℤ (знаковая интерпретация i64 в [−2^63, 2^63−1])
```

`nsw`/`nuw`/`inbounds` выдаются только при доказанном отсутствии
переполнения. После каждого прохода MIR запускается `verify_program`:
границы `entry`, `blocks`, `vregs`, `slots`, наличие терминатора.

### 2.2. Абстрактная интерпретация

```text
I^♯ = { [lo, hi] | lo, hi ∈ ℤ ∪ {−∞, +∞}, lo ≤ hi }
γ([lo,hi]) = { x ∈ ℤ | lo ≤ x ≤ hi },  α(S) = [min S, max S]
[lo₁,hi₁] + [lo₂,hi₂] = [lo₁+lo₂, hi₁+hi₂]
[lo₁,hi₁] − [lo₂,hi₂] = [lo₁−hi₂, hi₁−lo₂]
min = [min(lo₁,lo₂), min(hi₁,hi₂)],  max = [max(lo₁,lo₂), max(hi₁,hi₂)]
lfp(F) = ⋃_{n≥0} F^n(⊥̂),  F(X) = X ∪ ⋃_b transfer_b(X)
z(x&y) = z(x) ∪ z(y),  o(x&y) = o(x) ∩ o(y)
z(x|y) = z(x) ∩ z(y),  o(x|y) = o(x) ∪ o(y)
z(x^y) = (z(x)∩z(y)) ∪ (o(x)∩o(y))
o(x^y) = (z(x)∩o(y)) ∪ (o(x)∩z(y))
```

Сходимость `lfp` гарантирует конечная высота домена (насыщение на границах
типа и widening до `±∞`). Бюджеты проходов: `≤ 32` вариантов специализации,
`≤ 512` функций, `≤ 2048` инструкций и `≤ 256` обращений к памяти в
полиэдральном планировании.

### 2.3. E-graph, CEGIS, полиэдральность

```text
E_{k+1} = close(E_k ∪ R(E_k)),  k < MAX_ROUNDS = 128
cost(Const)=cost(Var)=0, cost(Mul)=2, cost(Binary)=1
e* = argmin_{e ≡ e₀} cost(e)
CEGIS: sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^{idx(a)},  k ≤ 3
полиэдрально: A·i − A'·i' = c, θ(i) = c·i + c₀, (i→i') ⇒ θ(i) ≤ θ(i')
```

E-graph применяется только при строгом уменьшении стоимости; CEGIS на
таблице истинности доказывает эквивалентность для малых конусов.

### 2.4. Почему так

| Решение | Причина |
|---------|---------|
| `verify_program` после каждого прохода | ранняя диагностика ошибок оптимизатора, а не порча кода |
| интервалы + KnownBits | точность без дорогих SMT-вызовов на горячем пути |
| ширина домена с насыщением | гарантированная сходимость `lfp` |
| бюджеты (`≤32`/`≤512`/`≤2048`) | предсказуемое время компиляции |
| только легальные расписания `θ` | полиэдральные преобразования не ломают зависимости |

## 3. Правое полушарие — нейронное

### 3.1. 7D-состояние

```text
A = {0,1,2,3,4,5,6}                        (AXES = 7)
S = (P_0, …, P_6),  P_a ∈ {0,1}^256       (BitPlane256, PLANE_WORDS = 4)
|S| = 7·256 = 1792 бита = 56 слов по 32 бита
resonance(S,S') = Σ_a popcount_256(P_a ∧ P'_a)
```

В GPU-раскладке `WORDS_PER_AXIS = 8` слов `u32`, `STATE_STRIDE = 59`:
`0..55` — `BRAID_WORDS = 7·8`, `56` — `POTENTIAL_OFFSET`, `57` —
`REFRACTORY_OFFSET`, `58` — `SPIKE_OFFSET`. Порог близости эпизодов
`EPISODE_RESONANCE = 0.6`.

### 3.2. Спайковая динамика

```text
u_i(t+1) = leak(u_i(t)) + Σ_j w_ij·s_j(t) − inhibition_i(t)
leak(u)  = u − sign(u)·⌊|u| / LEAK_DIVISOR⌋,  LEAK_DIVISOR = 4
s_i(t)   = 1  ⟺  u_i(t) ≥ θ_l  ∧  refractory_i(t) = 0
LAYER_THRESHOLD = 48, REFRACTORY_TICKS = 12
```

Адаптивный порог: границы `THRESHOLD_MIN = 4`, `THRESHOLD_MAX = 4096`,
целевая частота спайков `TARGET_LOW_PERCENT = 2 %` …
`TARGET_HIGH_PERCENT = 5 %`. После спайка `u_i ← 0`,
`refractory_i ← 12`. `INFERENCE_LAYER_SIZES = [1792, 1024, 1536, 1792, 1024, 2048]`.

### 3.3. Алгебры полушария

```text
тропическое:  a ⊕ b = max(a,b), a ⊗ b = sat_add(a,b), 0_𝕋 = NEG_INFINITY = i64::MIN/4
GF(256):      M = [[a,b],[c,d]], det(M) = a·d ⊕ b·c,  M⁻¹ = det⁻¹·[[d,b],[c,a]]
dual:         (a+bε)(c+dε) = ac + (ad+bc)ε,  ε² = 0
тернарная упаковка: 5 тритов/байт, 3⁰..3⁴ = 1,3,9,27,81, диапазон 0..242
LSH:          LSH_BITS = 7·256 = 1792, LSH_MAGIC = "LSH7", FWHT H_n² = n·I, O(n log n)
```

`braid.rs` хранит матрицы 2×2 над `GF(2^8)`; композиция и обратная матрица
дают откат изменений весов. `lsh_embed7d.rs` проецирует вектор в 7-осевое
состояние FWHT-базисом (знак компоненты → бит).

### 3.4. STDP с плотной наградой

```text
w_ij ← clamp(w_ij + REWARD_STEP·(r·Δt_ij − error_penalty(e)), W_min, W_max)
error_penalty(e) = 3 если e ∈ {E0521, E0522}
                 = 4 если e = E0584
                 = 2 иначе
MAX_PAIRS_PER_LAYER = 4096, REWARD_STEP = 1, WEIGHT_LIMIT = 64
```

### 3.5. Почему так

| Решение | Причина |
|---------|---------|
| резонанс `AND + POPCNT` | целочисленно, без ветвей, одинаково на CPU и GPU |
| адаптивный порог | вычислительная стоимость пропорциональна числу спайков, а не нейронов |
| `GF(256)`-брайд | обратимый линейный слой над бит-планами без деления на ноль при `det ≠ 0` |
| тропическое полукольцо | кратчайшие пути и пути вывода в графе исправлений |
| дуальные числа | значение и производная за один проход без символьного дифференцирования |
| тернарная упаковка | `5·log₂3 ≈ 7.92` бит на байт, умножение на трит — сложение/вычитание |
| `4096` пар на слой | фиксированная верхняя граница памяти |

## 4. Мозолистое тело

`OptHemisphere` связывает формальный и нейронный контуры через матрицу
`callosum: [[f32; AXES]; AXES]` (`AXES = 7`):

```text
energy(state)[a] = popcount(P_a) / 256
energy           = ½ · (global_energy + attention_pool(graph))
callosum[row]    = Σ_col C[row][col] · energy[col]
logits[k][c]     = Σ_a policy[k][c][a] · callosum[a] + bias[k][c]
probs[k]         = softmax(logits[k], T), T ≥ 0.05, (logit−top)/T ∈ [−60, 60]
value(decision)  = value_bias + Σ_a value_axes[a]·callosum[a]
                  + Σ_k value_choice[k][choice_k]
err_bucket ← 0.8 · err_bucket + 0.2 · |reward − value(decision)|
```

Параметры (`crates/bpc-neuro/src/opt_twist_hemisphere.rs`): `KNOB_COUNT = 10`,
`CHOICE_COUNTS = [2,2,2,5,5,6,4,2,2,2]`, `MAX_CHOICES = 6`, `AXES = 7`,
`EDGE_KINDS = 3`, `BUCKETS = 8`, `UNKNOWN_ERROR = 999.0`,
`FLAT_LEN = 634` `f32` (420 + 120 + 7 + 1 + 49 + 21 + 16).

Начальное состояние: `callosum[row][col] = 1.0` при `row = col`, иначе
`(noise − 0.5)·0.04`; `bias[k][DEFAULT_CHOICES[k]] = 0.9`;
`DEFAULT_CHOICES = [0,0,1,0,0,0,0,0,0,0]`. `edge_score(kind, from, to, weight)`
считает приор `[0.35, 0.8, 0.5]` по виду ребра, скалярное произведение
`edge_attn[kind]` с `from·to` и сдвиг `(weight − 1)·0.5`, всё в
`clamp(−4, 4)` перед `exp`.

### 4.1. Почему так

| Решение | Причина |
|---------|---------|
| `callosum` 7×7 на 7 осей | один линейный слой связывает оси состояния и политику ручек |
| `policy[k][c][a]` по осям | выбор опции ручки зависит от возбуждённости осей |
| `softmax` с `T ≥ 0.05` и клипом `[−60, 60]` | численно устойчивое сэмплирование без переполнения `exp` |
| `bucket_err` EMA `0.8/0.2` | предсказуемая оценка ошибки значения на 8 корзинах графа |
| `FLAT_LEN` фиксирован | сериализация и `restore` проверяют точную длину `f32`-вектора |

## 5. Статус утверждений

| Утверждение | Тип | Где |
|---|---|---|
| Законность замены `l → r` через семантическую эквивалентность | `Def`/условие корректности | [MATH.md](MATH.md) §1, [FORMAL.md](FORMAL.md) §8.8 |
| Сходимость `lfp` монотонного оператора потоков | свойство домена | [OPTIMIZATION.md](OPTIMIZATION.md) §1.1, [FORMAL.md](FORMAL.md) §6.1 |
| `z`/`o` для `&`, `|`, `^` | предикаты KnownBits | [MATH.md](MATH.md) §3 |
| `H_n² = n·I`, FWHT за `O(n log n)` | алгебраический факт | [MATH.md](MATH.md) §5, [NEURO.md](NEURO.md) §6 |
| Обратимость `M ∈ GL₂(GF(256))` при `det ≠ 0` | поле | [NEURO.md](NEURO.md) §4.2 |
| `3⁵ − 1 = 242` вмещает 5 тритов | арифметика | [NEURO.md](NEURO.md) §4.4 |
| `resonance(S,S')` — целочисленная `AND+POPCNT` | определение | [NEURO.md](NEURO.md) §2 |
| 1.07 млрд параметров, имя `Anastasia` | `Def` сети | [ANASTASIA.md](ANASTASIA.md) §1, [NEURO.md](NEURO.md) |
| Формула прогресса `100·[compiled]+750·(passed/total)+150·[…]` | `Emp`/метрика | [ANASTASIA.md](ANASTASIA.md) §1.2 |

Границы применимости — [FORMAL.md](FORMAL.md) §9: механизированного
доказательства звуковости `bpc-typecheck` нет; часть утверждений имеет статус
инженерных инвариантов `Inv` (держатся структурой кода и тестами) и
эмпирических фактов `Emp` (прогон конкретной версии в конкретном окружении).

## 6. Ссылки

- [ANASTASIA.md](ANASTASIA.md) — дневник сети и определение идентичности;
- [NEURO.md](NEURO.md) — SNN, 7D, алгебры, обучение, LSH;
- [MATH.md](MATH.md) — сводка формул и констант;
- [FORMAL.md](FORMAL.md) — теоремы, инварианты, эмпирическая база;
- [OPTIMIZATION.md](OPTIMIZATION.md) — MIR-проходы, e-graph, полиэдральность;
- [VAULT.md](VAULT.md) — 7D Vault и поиск;
- [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) — место `bpc-neuro`
  в воркспейсе.
