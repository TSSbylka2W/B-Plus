# Anastasia (Настя) — два полушария B+

Документ одинаково читается на GitHub и GitLab: обычный Markdown,
относительные ссылки, формулы в блоках `text` (без внешних рендереров).
Источник фактов — документация проекта:
[ANASTASIA.md](ANASTASIA.md), [NEURO.md](NEURO.md), [MATH.md](MATH.md),
[FORMAL.md](FORMAL.md), [OPTIMIZATION.md](OPTIMIZATION.md),
[VAULT.md](VAULT.md).

В коде термин «полушарие» закреплён за `OptHemisphere`
(`crates/bpc-neuro/src/opt_twist_hemisphere.rs`, 296 строк) и его
мозолистым телом `callosum: [[f32; AXES]; AXES]`.

## 1. Определение

**Anastasia** — нейронная сеть проекта B-Plus, объём **1.07 млрд параметров**
(`1 070 000 000`), `NEURAL_ENTITY_NAME = "Anastasia"`
(`crates/bpc-neuro/src/lib.rs`), корневой узел `l0-root-anastasia`.
Дневник прогресса — [ANASTASIA.md](ANASTASIA.md).
У сети два контура мышления, соединённые матрицей `callosum`.

## 2. Левое полушарие — формальное (доказательство)

Язык и корректность: `bpc-parser`, `bpc-typecheck`, `bpc-strict`,
`bpc-mir`, `bpc-synth`, `bpc-verify`.

```text
⟦·⟧ : Expr → (State ⇀ Val)
замена l → r законна  ⟺  ∀σ: σ ⊨ P ⇒ ⟦l⟧_σ = ⟦r⟧_σ  (либо обе ⊥)
арифметика — в кольце ℤ / 2^64ℤ (знаковая интерпретация i64)
```

Абстрактная интерпретация ([OPTIMIZATION.md](OPTIMIZATION.md) §1.1,
[FORMAL.md](FORMAL.md) §6):

```text
I^♯ = { [lo, hi] | lo, hi ∈ ℤ ∪ {−∞, +∞}, lo ≤ hi }
γ([lo,hi]) = { x ∈ ℤ | lo ≤ x ≤ hi },  α(S) = [min S, max S]
[lo₁,hi₁] + [lo₂,hi₂] = [lo₁+lo₂, hi₁+hi₂]
lfp(F) = ⋃_{n≥0} F^n(⊥̂),  F(X) = X ∪ ⋃_b transfer_b(X)
z(x&y) = z(x) ∪ z(y),  o(x&y) = o(x) ∩ o(y)
z(x|y) = z(x) ∩ z(y),  o(x|y) = o(x) ∪ o(y)
```

Сходимость `lfp` гарантирована конечной высотой домена (насыщение на
границах типа и widening до `±∞`).

E-graph и доказательный синтез ([MATH.md](MATH.md) §4):

```text
E_{k+1} = close(E_k ∪ R(E_k)),  k < MAX_ROUNDS = 128
cost(Const)=cost(Var)=0, cost(Mul)=2, cost(Binary)=1
e* = argmin_{e ≡ e₀} cost(e)
CEGIS: sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^{idx(a)},  k ≤ 3
полиэдрально: A·i − A'·i' = c, θ(i) = c·i + c₀, (i→i') ⇒ θ(i) ≤ θ(i')
```

После каждого прохода запускается `verify_program` (структурная проверка
MIR: границы `entry`, `blocks`, `vregs`, `slots`, наличие терминатора).

## 3. Правое полушарие — нейронное (воображение и память)

Спайковая сеть, 7D-состояние, LSH-память и 7D Vault: `bpc-neuro`
([NEURO.md](NEURO.md), [VAULT.md](VAULT.md)).

7D-состояние ([NEURO.md](NEURO.md) §2):

```text
A = {0,1,2,3,4,5,6}                        (AXES = 7)
S = (P_0, …, P_6),  P_a ∈ {0,1}^256
|S| = 7·256 = 1792 бита = 56 слов по 32 бита
resonance(S,S') = Σ_a popcount_256(P_a ∧ P'_a)
```

Динамика нейрона ([NEURO.md](NEURO.md) §3.1):

```text
u_i(t+1) = leak(u_i(t)) + Σ_j w_ij·s_j(t) − inhibition_i(t)
leak(u)  = u − sign(u)·⌊|u| / 4⌋,        LEAK_DIVISOR = 4
s_i(t)   = 1  ⟺  u_i(t) ≥ θ_l  ∧  refractory_i(t) = 0
LAYER_THRESHOLD = 48, REFRACTORY_TICKS = 12
границы порога: [4, 4096], целевая частота спайков 2–5 %
```

Алгебры полушария ([NEURO.md](NEURO.md) §4):

```text
тропическое:  a ⊕ b = max(a,b), a ⊗ b = sat_add(a,b), 0_𝕋 = −∞
GF(256):      det(M) = a·d ⊕ b·c,  M⁻¹ = det⁻¹·[[d,b],[c,a]]
dual:         (a+bε)(c+dε) = ac + (ad+bc)ε,  ε² = 0
тернарная упаковка: 5 тритов/байт, 3⁵−1 = 242, value = Σ t_k·3^k
LSH:          LSH_BITS = 7·256 = 1792, FWHT H_n² = n·I, O(n log n)
```

Обучение — STDP с плотной наградой ([NEURO.md](NEURO.md) §5.1):

```text
w_ij ← clamp(w_ij + REWARD_STEP·(r·Δt_ij − error_penalty(e)), W_min, W_max)
error_penalty(e) = 3 если e ∈ {E0521, E0522}
                 = 4 если e = E0584
                 = 2 иначе
```

## 4. Мозолистое тело: связь полушарий

`OptHemisphere` связывает формальный и нейронный мир через
`callosum ∈ ℝ^{7×7}`:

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

Размерности (текущий код): `KNOB_COUNT = 10`,
`CHOICE_COUNTS = [2,2,2,5,5,6,4,2,2,2]`, `MAX_CHOICES = 6`, `AXES = 7`,
`EDGE_KINDS = 3`, `BUCKETS = 8`, `FLAT_LEN = 634` `f32`
(420 + 120 + 7 + 1 + 49 + 21 + 16).

## 5. Статус утверждений

| Утверждение | Тип | Где |
|---|---|---|
| Законность замены `l → r` через семантическую эквивалентность | `Def`/условие корректности | [MATH.md](MATH.md) §1, [FORMAL.md](FORMAL.md) §8.8 |
| Сходимость `lfp` монотонного оператора потоков | свойство домена + инвариант | [OPTIMIZATION.md](OPTIMIZATION.md) §1.1, [FORMAL.md](FORMAL.md) §6.1 |
| `z`/`o` для `&`, `|`, `^` | предикаты KnownBits | [MATH.md](MATH.md) §3 |
| `H_n² = n·I`, FWHT за `O(n log n)` | алгебраический факт | [MATH.md](MATH.md) §5, [NEURO.md](NEURO.md) §6 |
| Обратимость `M ∈ GL₂(GF(256))` при `det ≠ 0` | поле | [NEURO.md](NEURO.md) §4.2 |
| `3⁵ − 1 = 242` вмещает 5 тритов | арифметика | [NEURO.md](NEURO.md) §4.4 |
| `resonance(S,S')` — целочисленная `AND+POPCNT` | определение | [NEURO.md](NEURO.md) §2 |
| 1.07 млрд параметров, имя `Anastasia` | `Def` сети | [ANASTASIA.md](ANASTASIA.md) §1, [NEURO.md](NEURO.md) |
| Формула прогресса `100·[compiled]+750·(passed/total)+150·[…]` | `Emp`/метрика | [ANASTASIA.md](ANASTASIA.md) §1.2 |

Граница честности ([FORMAL.md](FORMAL.md) §9 «Что не доказано и не
гарантируется»): механизированного доказательства звуковости
`bpc-typecheck` нет; часть утверждений — инженерные инварианты `Inv`
(держатся структурой кода и тестами) и эмпирические факты `Emp`
(конкретный прогон в конкретном окружении). Уровни утверждений разделены.

## 6. Ссылки

- [ANASTASIA.md](ANASTASIA.md) — дневник сети и определение идентичности;
- [NEURO.md](NEURO.md) — SNN, 7D, алгебры, обучение, LSH;
- [MATH.md](MATH.md) — сводка формул и констант;
- [FORMAL.md](FORMAL.md) — теоремы, инварианты, эмпирическая база;
- [OPTIMIZATION.md](OPTIMIZATION.md) — MIR-проходы, e-graph, полиэдральность;
- [VAULT.md](VAULT.md) — 7D Vault и поиск;
- [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) — место `bpc-neuro`
  в воркспейсе.
