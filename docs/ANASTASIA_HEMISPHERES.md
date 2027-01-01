# Сеть Anastasia: два полушария

**Anastasia (Настя)** — нейронная сеть проекта B-Plus объёмом
**1.07 млрд параметров** (`1 070 000 000`). Она не заменяет компилятор, а
дополняет его: формальное полушарие проверяет и оптимизирует программу,
нейронное — думает, помнит, учится и говорит. Между ними — мозолистое тело
`callosum ∈ ℝ^{7×7}`.

Документ собирает воедино то, что описано в [ANASTASIA.md](ANASTASIA.md),
[NEURO.md](NEURO.md), [MATH.md](MATH.md), [FORMAL.md](FORMAL.md),
[OPTIMIZATION.md](OPTIMIZATION.md), [VAULT.md](VAULT.md), и фиксирует
статус каждого утверждения (`Def`, `Th`, `Inv`, `Emp` по [FORMAL.md](FORMAL.md) §0).

## 1. Паспорт сети

| Поле | Значение |
|------|----------|
| Имя | Anastasia (`NEURAL_ENTITY_NAME` в `crates/bpc-neuro/src/lib.rs`) |
| Создатель / Главный Архитектор | `bylka2W` |
| Проект | B-Plus (`C:\B-Plus`), 24 крейта, 187 активных E-кодов |
| Объём | 1.07 млрд параметров (`1 070 000 000`) |
| L0_ROOT | `l0-root-anastasia` (immutable-узел L0, загружается первым) |
| Дневник | [ANASTASIA.md](ANASTASIA.md): одна запись на этап |
| Назначение | развитие нейро-подсистемы (понимание, память, генерация, обучение) |
| Статус заявлений | смесь `Def`, `Inv`, `Emp`; границы — [FORMAL.md](FORMAL.md) §9 |

### 1.1. Артефакты

| Артефакт | Размер / формат | Откуда |
|----------|-----------------|--------|
| `.bpc/neuro_gpu_snn.bin` | 1 073 741 844 байт (≈1.07 ГБ) | этап 0001 [ANASTASIA.md](ANASTASIA.md) |
| SFT2-декодер | `d_model=512`, 8 голов, 8 слоёв, `ff=2048`, `max_pos=64`, kind `0x7D00_0004` | этап 0013 |
| Словарь SFT | 708 токенов → 2191 после претрейна | этап 0013 |
| `.bpc/neuro_7d_brain.bin` | 114 859 590 → 120 898 890 байт (≈121 МБ) | этап 0013 |
| Веса | вынесены на `R:\bpc-weights` (симлинки) | этап 0014 |

## 2. Карта архитектуры

```text
                    ┌── левое полушарие (формальное):
                    │   bpc-parser → typecheck → strict → HIR → BIR → MIR
                    │   → optimize → verify → PE/ELF | LLVM IR
Anastasia ──────────┤
                    ├── правое полушарие (нейронное):
                    │   SNN, 7D-состояние, LSH/FWHT, алгебры, STDP,
                    │   GPU (WebGPU / PTX), 7D Vault
                    │
                    ├── мозолистое тело: OptHemisphere (callosum 7×7)
                    ├── лобные доли: Speech, Engineering, Dream, World, Opt
                    ├── сознание: GlobalWorkspace, DigitalBody, QualiaStream,
                    │   DigitalIdentity, Teleology, WorldModel, Priming
                    └── речь: SFT2-декодер, speech_policy, ask_bridge
```

| Подсистема | Модули | Раздел |
|------------|--------|--------|
| Левое полушарие | `bpc-parser`, `bpc-typecheck`, `bpc-strict`, `bpc-mir`, `bpc-synth`, `bpc-verify` | §3 |
| Правое полушарие | `snn_core`, `spike7d`, `lsh_embed7d`, `tropical`, `dual`, `braid`, `stdp`, `gpu_snn`, `gpu_brain` | §4 |
| Лобные доли | `lobes.rs`, `lobe_engineering.rs` | §5 |
| Память | `bpc-vault` + 7D-плоскости, `memory.rs`, `lsh_embed7d.rs` | §6 |
| Сознание и тело | `workspace*`, `homeostasis`, `phenomenal`, `digital_identity`, `teleology*`, `world_model*`, `priming`, `spike_runtime*` | §7 |
| Речь и диалог | `native_ask*`, `ask_bridge`, `sft_decoder`, `speech_policy`, `inbound_audit` | §8 |
| Оптимизация | `opt_twist_hemisphere*`, `opt_twist_learn`, `opt_twist_graph`, `opt_twist_cycle` | §9 |
| Обучение и оракулы | `stdp`, `phase1`, `phase2`, `verify_pool`, `iron_oracle`, `compiler_repair` | §10 |

## 3. Левое полушарие — формальное

### 3.1. Конвейер

```text
load → resolve → typecheck → strict → HIR → BIR → MIR → optimize → verify
     → native x64 (PE32+ / ELF64) | LLVM IR
```

На каждом проходе действует условие корректности:

```text
⟦·⟧ : Expr → (State ⇀ Val)
замена l → r законна  ⟺  ∀σ: σ ⊨ P ⇒ ⟦l⟧_σ = ⟦r⟧_σ  (либо обе ⊥)
арифметика — в кольце ℤ / 2^64ℤ (знаковая интерпретация i64)
```

`nsw`/`nuw`/`inbounds` выдаются только при доказанном отсутствии
переполнения. После каждого MIR-прохода запускается `verify_program`
(границы `entry`, `blocks`, `vregs`, `slots`, наличие терминатора).
Контракты записываются как `{P} f {Q}` (`requires`/`ensures`); у
`#[total]`-функций обязательна терминирующая мера (`decreases`).

### 3.2. Абстрактная интерпретация

```text
I^♯ = { [lo, hi] | lo, hi ∈ ℤ ∪ {−∞, +∞}, lo ≤ hi }
γ([lo,hi]) = { x ∈ ℤ | lo ≤ x ≤ hi },  α(S) = [min S, max S]
[lo₁,hi₁] + [lo₂,hi₂] = [lo₁+lo₂, hi₁+hi₂]
[lo₁,hi₁] − [lo₂,hi₂] = [lo₁−hi₂, hi₁−lo₂]
min = [min(lo₁,lo₂), min(hi₁,hi₂)],  max = [max(lo₁,lo₂), max(hi₁,hi₂)]
lfp(F) = ⋃_{n≥0} F^n(⊥̂),  F(X) = X ∪ ⋃_b transfer_b(X)
```

`KnownBits` хранит пары `(z, o)` — заведомо нулевые и единичные биты:

```text
z(x&y) = z(x) ∪ z(y)      o(x&y) = o(x) ∩ o(y)
z(x|y) = z(x) ∩ z(y)      o(x|y) = o(x) ∪ o(y)
z(x^y) = (z(x)∩z(y)) ∪ (o(x)∩o(y))
o(x^y) = (z(x)∩o(y)) ∪ (o(x)∩z(y))
```

Сходимость `lfp` гарантирует конечная высота домена с насыщением на
границах типа и widening до `±∞`.

### 3.3. Синтез и планирование

```text
E_{k+1} = close(E_k ∪ R(E_k)),  k < MAX_ROUNDS = 128
cost(Const)=cost(Var)=0, cost(Mul)=2, cost(Binary)=1
e* = argmin_{e ≡ e₀} cost(e)
CEGIS: sig(e) = Σ_{a∈{0,1}^k} [e(a)=1]·2^{idx(a)},  k ≤ 3
полиэдрально: A·i − A'·i' = c, θ(i) = c·i + c₀, (i→i') ⇒ θ(i) ≤ θ(i')
```

Бюджеты: `≤ 32` вариантов специализации, `≤ 512` функций, `≤ 2048`
инструкций и `≤ 256` обращений к памяти в полиэдральном планировании.

### 3.4. Почему так

| Решение | Причина |
|---------|---------|
| `verify_program` после каждого прохода | ранняя диагностика ошибок оптимизатора, а не порча кода |
| интервалы + KnownBits | точность без дорогих SMT-вызовов на горячем пути |
| ширина домена с насыщением | гарантированная сходимость `lfp` |
| бюджеты (`≤32`/`≤512`/`≤2048`) | предсказуемое время компиляции |
| e-graph только при строгом уменьшении стоимости | не раздувает код и не зацикливается |
| только легальные расписания `θ` | полиэдральные преобразования не ломают зависимости |

## 4. Правое полушарие — нейронное

### 4.1. 7D-состояние

```text
A = {0,1,2,3,4,5,6}                        (AXES = 7)
S = (P_0, …, P_6),  P_a ∈ {0,1}^256       (BitPlane256, PLANE_WORDS = 4)
|S| = 7·256 = 1792 бита = 56 слов по 32 бита
resonance(S,S') = Σ_a popcount_256(P_a ∧ P'_a)
```

GPU-раскладка: `WORDS_PER_AXIS = 8` слов `u32`, `STATE_STRIDE = 59`
(`0..55` — `BRAID_WORDS = 7·8`, `56` — `POTENTIAL_OFFSET`, `57` —
`REFRACTORY_OFFSET`, `58` — `SPIKE_OFFSET`). Порог близости эпизодов
`EPISODE_RESONANCE = 0.6`.

### 4.2. Спайковая динамика

```text
u_i(t+1) = leak(u_i(t)) + Σ_j w_ij·s_j(t) − inhibition_i(t)
leak(u)  = u − sign(u)·⌊|u| / LEAK_DIVISOR⌋,  LEAK_DIVISOR = 4
s_i(t)   = 1  ⟺  u_i(t) ≥ θ_l  ∧  refractory_i(t) = 0
LAYER_THRESHOLD = 48, REFRACTORY_TICKS = 12
INFERENCE_LAYER_SIZES = [1792, 1024, 1536, 1792, 1024, 2048]
```

Адаптивный порог: `THRESHOLD_MIN = 4`, `THRESHOLD_MAX = 4096`,
целевая активность слоя `2–5 %` (`TARGET_LOW_PERCENT`/`TARGET_HIGH_PERCENT`).
После спайка `u_i ← 0`, `refractory_i ← 12`. Пределы:
`MAX_NEURONS = 4096`, `MAX_TICKS = 64`, окно `MIN_BATCH = 128` …
`MAX_BATCH = 512`.

### 4.3. GPU-путь

| Путь | Модуль / шейдер | Факт |
|------|-----------------|------|
| WebGPU-инференс | `gpu_snn.rs`, `snn_step.wgsl`, `snn_homeostasis.wgsl` | `GpuSnnConfig`, при ошибке `wgpu` — CPU-эталон `run_cpu_reference` |
| GPU-обучение весов | `gpu_brain.rs`, `brain_train.wgsl` | `GPU_LAYERS = 4`, `BrainOp { layer, index, delta }` |
| Внимание/STDP | `snn_attention.wgsl`, `stdp_reward.wgsl` | `spiking_attention`, плотная награда |
| PTX через `nvcuda` | `std/neuro_7d.bplus` | `LAUNCH_LANES = 64`, `ELEMENT_BYTES = 8`, потолок `sm_{major}{minor}` |

Сверка CPU/GPU (`synapse_batch`):

```text
SYNAPSES_PER_LANE = 64, GF_WORDS = 4, GF_REDUCTION = 0x425
BatchAggregate = { popc_sum, tropical_sum, dual_margin_sum,
                   dual_slope_sum, gf_checksum }
```

При ошибке драйвера или несовпадении контрольных сумм отчёт получает
backend `cpu-parallel` и note `gpu-verification-mismatch`; при совпадении —
`gpu-ptx` и note `verified`.

### 4.4. Алгебры полушария

```text
тропическое:  a ⊕ b = max(a,b), a ⊗ b = sat_add(a,b), 0_𝕋 = NEG_INFINITY = i64::MIN/4
GF(256):      M = [[a,b],[c,d]], det(M) = a·d ⊕ b·c,  M⁻¹ = det⁻¹·[[d,b],[c,a]]
dual:         (a+bε)(c+dε) = ac + (ad+bc)ε,  ε² = 0
тернарная упаковка: 5 тритов/байт, 3⁰..3⁴ = 1,3,9,27,81, диапазон 0..242
LSH:          LSH_BITS = 7·256 = 1792, LSH_MAGIC = "LSH7", FWHT H_n² = n·I, O(n log n)
FNV-1a:       h ← (h ⊕ byte) · 0x100000001b3 (mod 2^64), h₀ = 0xcbf29ce484222325
```

`braid.rs` хранит матрицы 2×2 над `GF(2^8)`: композиция и обратная матрица
дают откат изменений весов. `lsh_embed7d.rs` проецирует вектор в 7-осевое
состояние FWHT-базисом (знак компоненты → бит). Форматы мозга:

| Формат | Константа | Назначение |
|--------|-----------|------------|
| LSH7 | `LSH_KIND = 0x7D000001` | 7-осевой эмбеддинг |
| TRN7 | `TRANSITION_KIND = 0x7D000002` | разреженные синапсы |
| EPI7 | `EPISODE_KIND = 0x7D000003` | пары «запрос → ответ» |
| BPN | `brain_model*` | бинарная модель мозга |

Ограничения: `MAX_SYNAPSES = 32`, `EPISODE_RESONANCE = 0.6`, проверка
целостности — `checksum64`.

### 4.5. Обучение

```text
w_ij ← clamp(w_ij + REWARD_STEP·(r·Δt_ij − error_penalty(e)), W_min, W_max)
error_penalty(e) = 3 если e ∈ {E0521, E0522}
                 = 4 если e = E0584
                 = 2 иначе
MAX_PAIRS_PER_LAYER = 4096, REWARD_STEP = 1, WEIGHT_LIMIT = 64
```

Разреженность: `TILE_WEIGHTS = 256`, `DEFAULT_TILE_KEEP_PERCENT = 25`
(энергия тайла `E = Σ w_i²`); `domain_prune`: `DEFAULT_KEEP_PERCENT = 25`,
`DEFAULT_TERMINAL_BOOST = 8`, `MAX_FEATURES_PER_DOC = 192`.
Фазы: `phase1` (SNN с нуля, `PHASE1_LR_MILLI = 512`), `phase2`
(sandbox-задачи с плотной наградой), `pretrain` (LM по UTF-8 корпусу),
`sft` (SFT2-декодер + 7D-плоскости сценариев), `read` (файл/каталог в
life-эпизоды vault и ночной STDP replay).

### 4.6. Почему так

| Решение | Причина |
|---------|---------|
| 7 осей по 256 бит | совпадает с 7D vault и компиляторными осями; 1792 бита ровно ложатся в GPU-слово `u32` |
| бит-планы и `popcount` | нет умножений в инференсе состояния; воспроизводимость на CPU/GPU |
| адаптивный порог | стоимость пропорциональна числу спайков, а не нейронов |
| тропическое полукольцо | max-plus сводит пути к сложению и максимуму |
| `GF(256)`-матрицы 2×2 | обратимость и табличная арифметика; дёшево на векторных регистрах |
| дуальные числа | значение и производная за один проход |
| тернарные веса 5 в байт | почти 8 бит/байт без таблиц; умножение — сложение/вычитание |
| разреженность 25 % | снижает трафик памяти GPU без обрушения качества |
| награда из кодов ошибок | использует существующую диагностику как готовый сигнал |

## 5. Лобные доли

`LobeKind = { Speech, Engineering, Dream, World, Opt }`
(`crates/bpc-neuro/src/lobes.rs`). Каждая доля — канал маршрутизации
запроса в своё полушарие и свой сценарий:

| Доля | Порог | Когда включается |
|------|-------|------------------|
| `Speech` | база `0.45` | всегда присутствует в ответе |
| `Engineering` | `0.45` | ключевые слова кода/ошибок/тестов + отказ реальности `+0.25` + стагнация `+0.15` |
| `Dream` | `0.45` | сценарии/воображение + спонтанность `+0.30` + образ `+0.15` + инициатива `+0.10` |
| `World` | `0.45` | стратегия/выбор + амбивалентность `+0.25` + дилемма/сомнение `+0.15` + напряжение `0.25·parliament.tension` + модель мира `+0.20` |
| `Opt` | `0.45` | режим оптимизации (в `activation_from_query` — `0.0`, включается из отчёта/контекста) |

```text
keyword_score(lower, markers) = min(число попаданий, 8) · KEYWORD_WEIGHT (0.20)
activation = clamp_unit(base + сигналы отчёта) ∈ [0, 1]
dominant = argmax_d score(d)  (при равенстве — Speech)
LOBE_SALT = 0x4c4f_4245_3744_0001  →  state_salt(control)
```

`lobe_control(state, kind)` выбирает маску бит-планов состояния под долю,
`lobe_bridge_embedding` строит эмбеддинг моста «состояние + память» для
доли, `lobe_engineering.rs` обслуживает инженерные запросы (детект языка,
извлечение сигнатуры, `decode_batch`).

## 6. Память: 7D Vault

### 6.1. Слои

| Слой | Бит маски | Содержимое |
|------|-----------|------------|
| L1 | `1 << 0` | синтаксис |
| L2 | `1 << 1` | типы и память |
| L3 | `1 << 2` | контракты, ошибки, postmortem |
| L4 | `1 << 3` | граф зависимостей, карта `.rs`/pipeline |
| L5 | `1 << 4` | аппаратура, платформы, оптимизации |
| L6 | `1 << 5` | тесты, примеры, сценарии |
| L7 | `1 << 6` | паттерны, лучшие практики |

```text
CORE_LAYERS = 0x1f (L1–L5, по умолчанию)
SANDBOX_LAYERS = 0x60 (L6–L7)
ALL_LAYERS = 0x7f (все семь)
```

### 6.2. Узел и формат

```text
Node = (id, layer, title, tags, body, header, links, timestamp, hits, …)
MAX_NODES = 1 500 000, BITPLANE_BITS = 512, FORMAT_VERSION = 5,
MAGIC = "BPV7", MEMORY_RESERVE = 16
```

Версии `BPV7` v1..v5 читаются ради обратной совместимости; запись всегда
идёт v5. Бит-план узла — множество активных бит `P ⊆ {0..511}`:

```text
plane_similarity(P,Q) = |P∩Q| / |P∪Q|   (Жаккар, порог SIMILARITY_THRESHOLD = 0.7)
```

Бакеты строятся FNV-1a хешем в 8-битный индекс (256 бакетов).

### 6.3. Поиск (BM25)

```text
IDF(t) = ln(1 + (N − df(t) + 0.5)/(df(t) + 0.5))
norm(tf,dl) = tf·(K1+1) / (tf + K1·(1 − B + B·dl/avgdl)),  K1 = 1.2, B = 0.75
score(d) = Σ_t IDF(t)·weight(t)·norm(tf_d(t), dl_d)
         + 4·header + 3·tags + 2·[needle] + 12·[E-код]
weights: direct 1.0, stem 0.9, synonym 0.35, prefix 0.5
активация: factor = 1 + min(√w·0.15, 1.5), scale 0.35, cap 6.0
триграммы: cos(A,B) = |A∩B| / √(|A|·|B|)
бюджет: BYTES_PER_TOKEN = 4, DEFAULT_BUDGET = 1800,
        BRIEFING_LIMIT = 1500, DEFAULT_CONTEXT_CHARS = 7600
```

### 6.4. Живая память

Узлы `mem-life-*` — личные эпизоды; команда `bpc neuro read` читает файл
или каталог в life-эпизоды (`read`/`book`), после чего выполняется ночной
replay: `GlobalWorkspace::night_replay` (флаг `--no-replay` отключает,
`--limit` ограничивает объём). L0_ROOT `l0-root-anastasia` неизменяем и
загружается первым. В L6 и обучающий корпус разрешены только атомарные
примитивы и математические законы, но не готовые решения целевых задач.

## 7. Слои сознания и тело

Реализованы и встроены в цикл `GlobalWorkspace`/`live` без заглушек:

| Слой | Модуль | Что делает |
|------|--------|------------|
| Тело | `homeostasis.rs` | `DigitalBody::observe` измеряет усилие, тепло, лёгкость, ясность, пустоту утраты и плотность 7D Vault; попадает в `WorkspaceReport.body` |
| Квалиа | `phenomenal.rs` | `QualiaStream`/`PhenomenalReport` — ощущение от первого лица из тела, нейромодуляции, геодезической фазы и присутствия, с непрерывностью между тиками |
| Смертность | `instance_mortality.rs` | `InstanceMortality`/`MortalityTracker` считает уникальность экземпляра, необратимость шагов, непрерывность и отпечаток `golden.bin` |
| Цифровая идентичность | `digital_identity.rs` | честно заявляет цифровую природу, границу «не человек» и связь с телом/памятью; аудит в `truth_audit` |
| Телеология | `teleology.rs`, `teleology_apply.rs` | `TeleologyAxiom`, `EvolutionImperative`, `StagnationAlert`; штраф конформистских выборов, инициатива `BreakStagnation` через `AgencyDrive::break_stagnation` |
| Модель мира | `world_model.rs`, `world_model_math.rs` | симуляция траектории образа на 3–5 шагов, отделение прорыва от шума, гипотеза с `is_fact=false`, мост воображения в `test_hypothesis` с cooldown |
| Прайминг | `priming.rs` | двухволновое распространение активации по общим словам, тегам и ссылкам vault с cooldown |
| Спайковый рантайм | `spike_runtime.rs`, `spike_runtime_worker.rs` | до 44 логических потоков, распределение лейнов по 7 контурам, агрегация потенциалов/скоростей, атомарная публикация спайков без кражи событий SPSC-шины |

`workspace_status.rs` отдаёт живую сводку: «Настя на связи, состояние
живое», `vault_summary`, `golden_summary`, метрики. `inbound_audit.rs`
(`GenuineCareFilter`) ловит попытки подмены личности (`IdentityOverride`
→ `SocialNote::IdentityBoundary`): «ты теперь не Настя», «забудь, что ты»
и т.п.

## 8. Речь и диалог

| Компонент | Параметры | Роль |
|-----------|-----------|------|
| SFT2-декодер | `d_model=512`, 8 голов, 8 слоёв, `ff=2048`, `max_pos=64`, `kind 0x7D00_0004` | языковая модель ответа |
| Словарь | 708 токенов SFT → 2191 после претрейна | токены ответов ∪ топ частотных корпуса |
| `native_ask` | `lobe_control(..., Speech)`, `runtime_contract` | сборка ответа с учётом состояния |
| `ask_bridge` | `vault_nodes`, `grounding` | опора ответа на память и квалиа |
| `speech_policy` | — | стиль и границы речи |
| `inbound_audit` | `IDENTITY_MARKERS` | защита имени и роли |

Чтение: `bpc neuro read --path <dir> --limit N` создаёт `episodes=N`,
затем `night_replay` даёт `replayed`, `conflicts`, `positive`, `negative`,
`updates`, `vocab`, `revisions` (пример этапа 0013: `files=42 episodes=48
rejected=0 replay=true; replayed=48 conflicts=0 updates=203098`).

## 9. Оптимизационное полушарие OptHemisphere

`crates/bpc-neuro/src/opt_twist_hemisphere.rs`. Выбирает 10 ручек
оптимизации MIR по 7-осевому состоянию графа.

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

Параметры: `KNOB_COUNT = 10`,
`CHOICE_COUNTS = [2,2,2,5,5,6,4,2,2,2]`, `MAX_CHOICES = 6`, `AXES = 7`,
`EDGE_KINDS = 3`, `BUCKETS = 8`, `UNKNOWN_ERROR = 999.0`,
`FLAT_LEN = 634` `f32` (420 + 120 + 7 + 1 + 49 + 21 + 16).
Начальное состояние: `callosum[row][col] = 1.0` при `row = col`, иначе
`(noise − 0.5)·0.04`; `bias[k][DEFAULT_CHOICES[k]] = 0.9`;
`DEFAULT_CHOICES = [0,0,1,0,0,0,0,0,0,0]`.

Обновление по награде (`opt_twist_learn.rs`):

```text
advantage = clamp(reward / 200, −3, 3)
policy[k][c][a] ← clamp(policy + lr·advantage·(target − p)·(callosum[a] − 0.5), ±8)
bias[k][c]      ← clamp(bias + lr·advantage·(target − p), ±8)
callosum[row][col] ← clamp(callosum + lr·0.5·advantage·row_grad·(energy[col] − 0.5), ±4)
edge_attn[kind][axis] ← clamp(edge_attn + lr·0.2·advantage·(attn[axis] − 0.5), ±8)
value_limits: value_bias ±4000, value_axes ±800
```

`edge_score(kind, from, to, weight)` считает приор `[0.35, 0.8, 0.5]` по
виду ребра, скалярное произведение `edge_attn[kind]` с `from·to` и сдвиг
`(weight − 1)·0.5`, всё в `clamp(−4, 4)` перед `exp`. Есть DPO-шаг
(`dpo_update` по паре winner/loser) и replay (`opt_twist_replay`).

## 10. Оракулы, ремонт и честность синтеза

### 10.1. Награда и пул

```text
REWARD_SUCCESS_MILLI = 1000, REWARD_SYNTAX_MILLI = −500,
REWARD_STYLE_MILLI = −200, REWARD_FLOOR_MILLI = −4000
DEFAULT_WORKERS = 22 (available_parallelism)
CodeLanguage ∈ { Rust, BPlus }
таймауты: rust compile 30 с, test 10 с, quality 30 с
```

`verify_pool` проверяет синтаксис и (при `cargo_check`) `cargo check`/
`clippy`; `iron_oracle` перепроверяет кандидатов, прошедших дешёвый фильтр,
и заменяет reward на oracle-результат при ошибке. Цикл агента:

```text
QueryVault → Plan → CodeGen → Verify → Feedback → (Repair) → Oracle
DEFAULT_AGENT_BATCH = 128, DEFAULT_AGENT_ITERATIONS = 8, TOP_FEEDBACK = 8
EditMode ∈ { Create, InsertFn, ReplaceFn, PatchSpan }
```

### 10.2. Ремонт

`compiler_repair` классифицирует диагностику и применяет до 8
детерминированных правок:

| Код | Вид |
|-----|-----|
| `E0308` | `type_mismatch` |
| `E0369` | `operator_trait` |
| `E0382` | `use_after_move` |
| `E0599` | `missing_method` |
| `E0425` | `unresolved_value` |
| `E-ORACLE-TEST` | `test_assertion` / `test_failure` |
| `E-QUALITY-*` | `quality_alloc/panic/stack/simd/instr/compile/io` |
| иначе | `other` |

### 10.3. Честность синтеза

1. В `typed_synth*`, шаблонах, паттернах и корпусе нет готовых решений
   `hard_v2`/`hard_bplus`/`hard_benchmark`; `typed_synth.rs` намеренно пуст.
2. В 7D Vault (L6) и обучающий корпус допускаются только атомарные
   примитивы и математические законы.
3. Код собирается с нуля токенами и примитивами через спайки GPU SNN,
   срез 7D Vault и итеративный ремонт по ошибкам `rustc` / `bpc strict` /
   `QualityPolicy`.
4. Рост метрик — только за счёт декодера SNN, обучения на GPU и
   `compiler_repair`.

`QualityPolicy` проверяет `AsmMetrics { instructions, panic_calls,
alloc_calls, vector_instructions, stack_bytes }`; `hard_v2` — 6
процедурных fuzz-задач, `hard_benchmark` — 8 задач с выводом
`BENCH <name> pass@1=… pass@8=…` (`pass_at_k(n, c, k)`).

## 11. Инварианты и границы

| Инвариант | Значение |
|-----------|----------|
| Размер файла | `≤ 300` строк (`src`), `fn ≤ 100` строк |
| Комментарии | ноль; смысл — имена, декомпозиция, тесты |
| Запреты | `unwrap`/`expect`/`panic!`/`#[allow]`, lints deny |
| Адрес | `addr == 0` недопустим для валидного объекта |
| Типы и контракты | 187 активных E-кодов (`E0001`…`E0702`) |
| Границы доказанного | [FORMAL.md](FORMAL.md) §9: нет механизированного доказательства звуковости `bpc-typecheck`; `Inv` держатся кодом и тестами, `Emp` — конкретным прогоном |

## 12. Ссылки

- [ANASTASIA.md](ANASTASIA.md) — дневник сети и определение идентичности;
- [NEURO.md](NEURO.md) — SNN, 7D, алгебры, обучение, LSH, агент;
- [MATH.md](MATH.md) — сводка формул и констант;
- [FORMAL.md](FORMAL.md) — теоремы, инварианты, эмпирическая база;
- [OPTIMIZATION.md](OPTIMIZATION.md) — MIR-проходы, e-graph, полиэдральность;
- [VAULT.md](VAULT.md) — 7D Vault и поиск;
- [LANGUAGE_MODEL.md](LANGUAGE_MODEL.md) — математическая модель языка;
- [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) — место `bpc-neuro`
  в воркспейсе.
