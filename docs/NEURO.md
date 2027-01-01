# Нейро-подсистема B-Plus (`bpc-neuro`)

Нейро-подсистема — необязательный слой поверх компилятора: спайковая сеть
(SNN), 7-осевое состояние, GPU-инференс/обучение (WebGPU/WGSL, PTX через
`nvcuda`), оракулы верификации и доказательный ремонт кода. Обычная
компиляция (`bpc check`, `bpc build`, `bpc run`) от неё не зависит; крейт
`bpc-neuro` подключается только командами `bpc neuro *`, `bpc bake` и
MCP-инструментом `neuro_agent`.

Нейронная сеть проекта носит имя **Anastasia** (1.07 млрд параметров,
`1 070 000 000`); в коде это `pub const NEURAL_ENTITY_NAME: &str = "Anastasia"`
в `crates/bpc-neuro/src/lib.rs`. Дневник её прогресса —
[ANASTASIA.md](ANASTASIA.md).

## 1. Карта модулей

| Группа | Модули | Назначение |
|--------|--------|------------|
| Идентичность | `lib.rs` (`NEURAL_ENTITY_NAME`), [ANASTASIA.md](ANASTASIA.md) | сеть **Anastasia** (1.07 млрд параметров) и дневник её прогресса |
| Токенизация | `code_tokenizer*`, `bpe`, `bpe_encode`, `tokenizer*`, `vocab_*`, `seeds` | словарь кода `CODE_VOCAB_SIZE = 4096`, BPE, атомарные токены |
| Корпус | `corpus`, `corpus_code`, `phase1_types`, `terminal_*` | чтение исходников, окна контекста, покрытие терминалов |
| SNN-ядро | `snn_core`, `snn_trainer*`, `snn_io`, `gpu_snn*`, `gpu_brain`, `spiking_attention*`, `parallel_brain` | спайки, мембранный потенциал, торможение, CPU/GPU-проходы |
| Состояние 7D | `spike7d*`, `refractory_7d`, `braid`, `tropical`, `dual`, `polyhedral*` | бит-планы, рефрактерность, алгебры, полиэдральные тайлы |
| Обучение | `stdp`, `sparse_tile`, `ternary`, `parallel_stdp`, `phase1`, `phase2`, `phase2_tasks`, `calibration` | награда, разреженность, упаковка весов, калибровка |
| Память и поиск | `lsh_embed7d`, `native_model`, `legacy_model`, `brain_model*`, `brain_header`, `brain_payload`, `checksum` | форматы `LSH7`, `TRN7`, `EPI7`, `BPN` |
| Инференс | `brain_ask*`, `native_ask`, `neuro_agent`, `neuro_agent_plan*`, `neuro_agent_oracle_flow` | ответы с опорой на vault, ReAct-агент, план и oracle-цикл |
| Оракулы и ремонт | `verify_pool*`, `verify_rust*`, `verify_bplus*`, `iron_oracle`, `oracle_*`, `rust_oracle_json`, `compiler_repair` | проверка кандидатов, тесты, плотная награда, ремонт по диагностикам |
| Честный синтез | `typed_synth`, `decoder*`, `corpus_gen` | пустой шаблонный кандидат-лист; генерация только из примитивов |
| Веса/генерация | `bake`-путь, `compiler_axes`, `domain_prune`, `transplant` | сжатие пространства поиска, сериализация |
| Синхронизация батчей | `synapse_batch`, `gpu_exec` (`bpc-cli`) | агрегаты popc/тропики/dual/GF(256) на CPU/GPU |

## 2. 7-осевое состояние

Определение. Состояние 7D — вектор из семи бит-планов:

```text
A = {0, 1, 2, 3, 4, 5, 6}                     (AXES = 7)
S = (P_0, ..., P_6),  P_a ∈ {0,1}^256
|S| = 7 · 256 = 1792 бита = 56 слов по 32 бита
```

В `spike7d` каждый план — `BitPlane256` из `PLANE_WORDS = 4` слов `u64`
(4 · 64 = 256 бит), выровненный на 64 байта. В GPU-раскладке
`gpu_snn_types` ось занимает `WORDS_PER_AXIS = 8` слов `u32`
(8 · 32 = 256 бит), а запись состояния имеет шаг `STATE_STRIDE = 59` слов:

| Смещение | Поле |
|----------|------|
| `0..55` | `BRAID_WORDS = 7 · 8` слов бит-планов |
| `56` | `POTENTIAL_OFFSET` — мембранный потенциал |
| `57` | `REFRACTORY_OFFSET` — счётчик рефрактерности |
| `58` | `SPIKE_OFFSET` — флаг спайка на тике |

Резонанс двух состояний — число общих единичных бит:

```text
resonance(S, S') = Σ_{a=0..6} popcount_256(P_a ∧ P'_a)
```

Почему так: резонанс — целочисленная операция `AND + POPCNT`, она
выполняется без ветвей и одинаково на CPU и GPU; порог `EPISODE_RESONANCE = 0.6`
сравнивает нормированную близость эпизодов.

## 3. Спайковая сеть

### 3.1. Слои и потенциал

`INFERENCE_LAYER_SIZES = [1792, 1024, 1536, 1792, 1024, 2048]`. Для нейрона
`i` слоя `l` на тике `t`:

```text
u_i(t+1) = leak(u_i(t)) + Σ_j w_ij · s_j(t) − inhibition_i(t)
leak(u)  = u − sign(u) · ⌊|u| / LEAK_DIVISOR⌋,  LEAK_DIVISOR = 4
s_i(t)   = 1  ⟺  u_i(t) ≥ θ_l  ∧  refractory_i(t) = 0
```

где `LAYER_THRESHOLD = 48`, `INHIBITION_STRENGTH = 1`, `WEIGHT_LIMIT = 64`,
`REFRACTORY_TICKS = 12`. После спайка `u_i ← 0`, `refractory_i ← 12`.
Параллельные проходы (`parallel_brain`) считают слои независимыми
полосами: `parallel_layer_step(layer, active)` возвращает
`(ActiveMask, Vec<i16>)`, `parallel_forward(core, input)` — `SnnOutput`.

### 3.2. Адаптивный порог

Начальный порог `INITIAL_THRESHOLD = 48`; границы `THRESHOLD_MIN = 4`,
`THRESHOLD_MAX = 4096`. Целевая частота спайков — от `TARGET_LOW_PERCENT = 2%`
до `TARGET_HIGH_PERCENT = 5%`. Если активность слоя ниже 2%, порог
уменьшается; если выше 5% — увеличивается.

Почему так: адаптивный порог удерживает сеть в разреженном режиме, при
котором вычислительная стоимость пропорциональна числу спайков, а не числу
нейронов.

### 3.3. Параметры запуска

| Константа | Значение | Смысл |
|-----------|----------|-------|
| `MAX_NEURONS` | 4096 | предел нейронов на слой/модель |
| `MAX_TICKS` | 64 | предел тиков одного прогона |
| `MIN_BATCH` / `MAX_BATCH` | 128 / 512 | окно пакетной обработки |
| `DEFAULT_NEURONS` | 4096 | размер фазы 1 |
| `DEFAULT_CONTEXT_TOKENS` | 8 | длина контекста токенов |
| `DEFAULT_TICKS` | 4 | тиков на пример |
| `DEFAULT_MAX_DOCS` | 4096 | документов корпуса |
| `DEFAULT_MAX_SAMPLES` | 8192 | обучающих окон |
| `SAMPLE_DRIVE` | 24 | драйв входа |
| `TARGET_SPIKES` | 2 | целевое число спайков |

### 3.4. GPU SNN (`gpu_snn`, `gpu_brain`)

- `gpu_snn.rs` — WebGPU-инференс (`wgpu`): compute-шейдеры
  `snn_step.wgsl` и `snn_homeostasis.wgsl`; `gpu_snn_types.rs` задаёт
  `GpuSnnConfig { neurons, batch, ticks, target_low_percent,
  target_high_percent }` с проверкой `128 ≤ batch ≤ 512`,
  `neurons ≤ 4096`, `ticks ≤ 64`; `gpu_snn_cpu.rs` — эталон
  `run_cpu_reference`; `gpu_snn_io.rs` — контекст, буферы, пайплайны.
  При отсутствии/ошибке `wgpu` используется CPU-эталон.
- `gpu_brain.rs` — GPU-обучение весов: `GPU_LAYERS = 4`, шейдер
  `brain_train.wgsl`, `BrainOp { layer, index, delta }`,
  `BrainTrainReport { backend, updates, spikes, ops }`, `train_brain` и
  `train_cpu`; границы весов `WEIGHT_MIN..WEIGHT_MAX`.
- Дополнительные WGSL-шейдеры: `snn_attention.wgsl` (`spiking_attention`),
  `stdp_reward.wgsl` (`snn_trainer_gpu`/STDP-награда).

### 3.5. Синхронизация батчей (`synapse_batch`)

`synapse_batch.rs` собирает СВОД пакета синапсов для CPU/GPU-сверки:

```text
SYNAPSES_PER_LANE = 64
GF_WORDS = 4
GF_REDUCTION = 0x425
BatchAggregate = { popc_sum, tropical_sum, dual_margin_sum,
                   dual_slope_sum, gf_checksum }
SynapseBatch = { lanes, synapses, gf_lanes, popc_input,
                 tropical_left, tropical_right,
                 dual_potential, dual_threshold, expected }
```

`build_synapse_batch(core)` заполняет входы из `SnnCore`;
`parallel_cpu_aggregate(batch)` считает эталонный агрегат по лейнам.
`GF(256)`-xtime выполняется над 4 словами `u64` на блок с редукцией
`0x425`: перенос через старший бит старшего слова превращается в маску
`0 − carry` и подмешивается к младшему слову, остальные слова сдвигаются
с переносом бита из предыдущего слова.

## 4. Алгебры нейро-слоя

### 4.1. Тропическое (max-plus) полукольцо

`tropical.rs` задаёт полукольцо `(𝕋, ⊕, ⊗)` с `NEG_INFINITY = i64::MIN / 4`:

```text
a ⊕ b = max(a, b)
a ⊗ b = saturating_add(a, b)
0_𝕋  = NEG_INFINITY   (-2305843009213693952 в std/neuro_7d)
1_𝕋  = 0
```

Дистрибутивность выполняется на насыщенной арифметике; матричное умножение
`C_ij = ⊕_k (A_ik ⊗ B_kj)` используется для кратчайших путей и путей
вывода в графе исправлений.

### 4.2. Матрицы над `GF(256)` (braid)

`braid.rs` хранит матрицы 2×2 над конечным полем `GF(2^8)`:

```text
M = [[a, b], [c, d]],  a,b,c,d ∈ GF(256)
(M₁ · M₂) — обычное умножение над GF(256)
det(M) = a·d ⊕ b·c,   M⁻¹ = det(M)⁻¹ · [[d, b], [c, a]]
```

Генераторы задают запутанное преобразование состояния; композиция и
обратная матрица позволяют откатывать изменения весов и проверять
обратимость. Почему так: `GF(256)` инвертируется таблицей и не имеет
деления на ноль иначе как при `det = 0`; это быстрый линейный слой поверх
бит-планов.

### 4.3. Дуальные числа

`dual.rs` представляет `a + b·ε` с `ε² = 0`:

```text
(a + bε) ± (c + dε) = (a ± c) + (b ± d)ε
k · (a + bε)        = (k·a) + (k·b)ε
(a + bε)(c + dε)    = (a·c) + (a·d + b·c)ε
```

Дифференциал `b` используется в `threshold_margin` для оценки запаса до
порога: если изменение входа `δx` даёт `δu`, маржа равна `(θ − u) / δu` в
дуальной арифметике. Почему так: один проход даёт и значение, и
производную по параметру без символьного дифференцирования.

### 4.4. Тернарная упаковка

`ternary.rs` упаковывает веса в `{-1, 0, +1}` по 5 тритов в байт:

```text
TRITS_PER_BYTE = 5
степени: 3⁰ = 1, 3¹ = 3, 3² = 9, 3³ = 27, 3⁴ = 81
диапазон байта: 0..242 (3⁵ − 1 = 242)
value = Σ_{k=0..4} t_k · 3^k,  t_k ∈ {−1, 0, +1}
```

`quantize_one` отображает `i8`-вес в ближайший трит. Почему так:
`5 · log2(3) ≈ 7.92` бит информации на байт без таблицы перекодировки;
умножения на трит сводятся к сложению/вычитанию.

## 5. Обучение

### 5.1. STDP с плотной наградой

`stdp.rs` ограничивает число пар на слой: `MAX_PAIRS_PER_LAYER = 4096`,
шаг награды `REWARD_STEP = 1`. Функция штрафа за ошибки:

```text
error_penalty(e) = 3, если e ∈ {E0521, E0522}
                 = 4, если e = E0584
                 = 2, иначе
```

Веса ограничены `WEIGHT_MIN .. WEIGHT_MAX` (в `brain_model` — `i8`,
`WEIGHT_LIMIT = 64` в SNN). Обновление:

```text
w_ij ← clamp(w_ij + REWARD_STEP · (r · Δt_ij − error_penalty(e)), W_min, W_max)
```

где `r` — награда за успешную проверку, `Δt_ij` — временная корреляция
спайков. `brain_model::train` ограничивает веса диапазоном
`WEIGHT_MIN..WEIGHT_MAX` и возвращает число изменённых слотов;
`transition_score` оценивает следующий токен по последним 8 токенам
контекста.

Почему так: плотная награда использует уже существующий код ошибки
компилятора как сигнал обучения, а не отдельную модель вознаграждения;
ограничение пар `4096` фиксирует верхнюю границу памяти на слой.

### 5.2. Разреженные тайлы и доменное отсечение

- `sparse_tile.rs`: `TILE_WEIGHTS = 256`, `DEFAULT_TILE_KEEP_PERCENT = 25`;
  из группы 256 весов сохраняются тайлы с наибольшей энергией
  `E = Σ w_i²`.
- `domain_prune.rs`: `DEFAULT_KEEP_PERCENT = 25`,
  `DEFAULT_TERMINAL_BOOST = 8`, `MAX_FEATURES_PER_DOC = 192`; признаки
  хешируются FNV-1a, терминалы получают усиление в 8 раз перед отбором
  верхней четверти.

Почему так: 25% — компромисс между плотностью матрицы и точностью;
беречь 25% тайлов вместо 25% отдельных весов сохраняет локальность
доступа GPU.

### 5.3. Фазы обучения

| Фаза | Команда | Суть |
|------|---------|------|
| 1 | `bpc neuro phase1` | обучение SNN с нуля на чистом корпусе, `PHASE1_LR_MILLI = 512` (LR 0.512), `eval_batch = 128` |
| 2 | `bpc neuro phase2` | sandbox-задачи B-Plus/Rust с плотной наградой; `batch`/`iterations`, опционально clippy |
| — | `bpc neuro pretrain` | языковая предподготовка `SftDecoder` на UTF-8 корпусе (окна ≤64 токенов, `--corpus`, `--max-bytes`, `--steps`, `--vocab`); словарь = токены ответов SFT ∪ топ-N частотных токенов корпуса; повторный запуск продолжает обучение с текущего декодера |
| — | `bpc neuro sft` | SFT `SftDecoder` (формат `SFT2`: d_model=512, 8 голов, 8 слоёв, ff=2048, vocab из ответов) + 7D-плоскости по сценариям `sft_dataset`; при совместимом словаре дообучает уже имеющийся декодер |
| — | `bpc neuro read` | чтение файла/каталога в личные life-эпизоды vault (`read`/`book`) с последующим ночным STDP replay (`GlobalWorkspace::night_replay`, `--limit`, `--no-replay`) |

Во второй фазе `--cargo`/clippy включает `cargo_check` для Rust-задач;
неудачная задача получает `best_reward_milli = -4000`. При обучении
`neuro_train::run_synapse_batch` может запустить GPU-батч (`gpu_exec`):
ядра `std/neuro_7d.bplus` (`neuro_gpu_popc`, `neuro_tropical_max`,
`neuro_dual_margin`, `neuro_gf256_xtime`) исполняются через `nvcuda` с
`LAUNCH_LANES = 64`, `ELEMENT_BYTES = 8`, PTX под `sm_{major}{minor}`
устройства; агрегат сверяется с `SynapseBatch::expected`. При ошибке
драйвера или несовпадении контрольных сумм отчёт получает backend
`cpu-parallel` и note `gpu-verification-mismatch`; при совпадении —
`gpu-ptx` и note `verified`. Формат отчёта:
`GpuBatchReport { backend, device, target, lanes, synapses, verified,
popc, tropical, dual_margin, dual_slope, gf, elapsed_ms, note }`.

`std/neuro_7d.bplus` дополнительно содержит `#[repr(C)] #[align(64)]
struct Neuro7dState` (8 полей `i64`/`u64`: `tropical_best`, `dual_value`,
`dual_slope`, `popc`, `gf_low`, `gf_word_one`, `gf_word_two`, `gf_high`)
и `pure fn neuro_state_zero()` с тропическим нулём `0 − 2^61`.

## 6. LSH 7D и форматы мозга

`lsh_embed7d.rs` проецирует вектор в 7-осевое состояние:

```text
LSH_KIND = 0x7D00_0001,  LSH_BITS = 7 · 256 = 1792,  LSH_MAGIC = "LSH7"
проекция: FWHT-базис, знак компоненты → бит
```

Преобразование Уолша–Адамара `H_n` удовлетворяет `H_n² = n·I` и
выполняется за `O(n log n)`. Близкие входы дают малую разницу
Хэмминга, что и превращается в пересечение бит-планов.

Форматы бинарных файлов мозга:

| Формат | Константа | Назначение |
|--------|-----------|------------|
| LSH | `LSH_MAGIC = "LSH7"`, `LSH_KIND = 0x7D000001` | 7-осевой эмбеддинг |
| Переходы | `TRANSITION_MAGIC = "TRN7"`, `TRANSITION_KIND = 0x7D000002` | разреженные синапсы |
| Эпизоды | `EPISODE_MAGIC = "EPI7"`, `EPISODE_KIND = 0x7D000003` | пары «запрос → ответ» |

Ограничения: `MAX_SYNAPSES = 32`, `EPISODE_RESONANCE = 0.6`, проверка
целостности — `checksum64`.

## 7. Токенизатор и компиляторные оси

`code_tokenizer.rs`: `CODE_VOCAB_SIZE = 4096`, `ERR_ID = 4`; словарь
состоит из ключевых слов, операторов, типов, идентификаторов и E-кодов.
Граница токена `boundary_ok` требует, чтобы алфавитно-цифровая часть
куска не примыкала к такой же части соседа (атомарные куски не рвутся
посередине идентификатора).

`compiler_axes.rs` задаёт семь осей контекста компилятора:

| Индекс | Ось | Что кодирует |
|--------|-----|--------------|
| 0 | `SYNTAX_DEPTH` | глубина вложенности |
| 1 | `EXPECTED_TYPE` | ожидаемый тип |
| 2 | `INTERVAL` | интервальная оценка |
| 3 | `OWNERSHIP` | займы/владение |
| 4 | `STRICT_RULES` | строгие правила |
| 5 | `VAULT` | узел 7D vault |
| 6 | `CONTRACT` | `requires`/`ensures`/`decreases` |

Каждая ось — 256-битный план; сходство контекстов — резонанс по семи осям.
Почему так: компиляторная диагностика уже имеет эти семь координат, и
поиск похожих исправлений становится битовой операцией.

## 8. Оракулы, награда и `compiler_repair`

### 8.1. Пул проверки и награда

`verify_pool_types.rs` задаёт:

```text
REWARD_SUCCESS_MILLI = 1000
REWARD_SYNTAX_MILLI  = -500
REWARD_STYLE_MILLI   = -200
REWARD_FLOOR_MILLI   = -4000
CodeLanguage ∈ {Rust, BPlus}
Reward { passed, milli, diagnostics, ... }
```

`verify_pool.rs`: `DEFAULT_WORKERS = 22`, `default_workers()` берёт
`available_parallelism`, `verify_one(VerifyRequest)` проверяет синтаксис
(и при `cargo_check` — `cargo check`/`clippy`), `verify_batch` раздаёт
запросы воркерам. Награда кандидата — сумма `success/syntax/style` с
полом `-4000`; `Reward::with_dense` добавляет плотные сигналы оракула.

### 8.2. Iron oracle (`iron_oracle`)

- `verify_task_diagnostics(task, source)`:
  `CodeLanguage::Rust → verify_rust_oracle`, `BPlus → verify_bplus_oracle`.
- `verify_task_reward` = `Reward::from_diagnostics` + `with_dense`.
- `verify_task_batch(task, sources, workers)` — параллельный прогон
  (воркеры ограничены `DEFAULT_WORKERS`).
- `neuro_agent_oracle_flow::apply_iron_oracle` перепроверяет кандидатов,
  прошедших базовый фильтр, и заменяет reward на oracle-результат, если
  iron oracle нашёл ошибку; вместе с `repair_source` это образует цикл
  «генерация → дешёвая проверка → iron oracle → ремонт».

### 8.3. Rust-oracle

- `verify_rust.rs`/`verify_rust_cargo.rs` — синтаксис, `cargo check`,
  `cargo clippy`.
- `oracle_tests.rs`: `rust_test_module`/`rust_call` собирают тест-модуль
  из сигнатуры и контракта задачи; `oracle_quality::zero_alloc_module`
  добавляет тест `oracle_zero_alloc` с `GlobalAlloc`-счётчиком
  (`before == after`, ошибка `zero-alloc violated`).
- `verify_rust_oracle.rs` компилирует и запускает тест с таймаутами
  `COMPILE_TIMEOUT = 30 с`, `TEST_TIMEOUT = 10 с`, кэширует результат по
  хэшу источника; каталог — `BPC_NEURO_ORACLE_DIR` (иначе
  `target/neuro_oracle`).
- `rust_oracle_json.rs::parse_rustc_json` разбирает JSON-диагностики
  `rustc` в `VerifyDiagnostic` (код, сообщение, спаны; fallback `E-RUST`).
- `verify_rust_quality.rs` проверяет `QualityPolicy`: `QUALITY_TIMEOUT =
  30 с`, `AsmMetrics { instructions, panic_calls, alloc_calls,
  vector_instructions, stack_bytes }`, `analyze_asm` считает метрики по
  asm-листингу, `lint_asm` и `verify_rust_quality` выдают диагностики
  `E-QUALITY-ALLOC/PANIC/STACK/SIMD/INSTR/COMPILE/IO`.

### 8.4. B-Plus-oracle

`verify_bplus_oracle.rs` разбирает и проверяет модуль средствами
`bpc-parser`/`bpc-services`, строит тест-блок `oracle_bplus_tests::
bplus_test_block` и исполняет его через `bpc-vm` (`VmServices`,
`ProviderPlan` с детерминированными провайдерами). Результат — список
`VerifyDiagnostic` с байтовыми спанами.

### 8.5. `compiler_repair`

`diagnostic_kind(code, message)` классифицирует диагностику:

| Код | Вид |
|-----|-----|
| `E0308` | `type_mismatch` |
| `E0369` | `operator_trait` |
| `E0382` | `use_after_move` |
| `E0599` | `missing_method` |
| `E0425` | `unresolved_value` |
| `E-ORACLE-TEST` | `test_assertion` (assert/panicked) или `test_failure` |
| `E-QUALITY-*` | `quality_alloc`, `quality_panic`, `quality_stack`, `quality_simd`, `quality_instr`, `quality_compile`, `quality_io` |
| иначе | `other` |

`repair_with_diagnostics(source, diagnostics)` просматривает до 8
диагностик и применяет детерминированные правки: для `operator_trait`
переписывает `a + b` со `&str` в `format!("{}{}", a, b)`, для
`type_mismatch` (`E0308`, `mismatched types`) добавляет `(expr) as i64`
или `(expr) as usize` по тексту ожидания; остальные виды пока не
переписываются. Почему так: ремонт ограничен безопасными локальными
шаблонами, а не перегенерацией всего файла.

## 9. Агент (`neuro_agent`)

Агент работает как цикл ReAct над чертежом архитектора:

```text
QueryVault → Plan → CodeGen → Verify → Feedback → (Repair) → Oracle
```

| Параметр | Значение | Смысл |
|----------|----------|-------|
| `DEFAULT_AGENT_BATCH` | 128 | пакет кандидатов |
| `DEFAULT_AGENT_ITERATIONS` | 8 | итераций уточнения |
| `TOP_FEEDBACK` | 8 | лучших диагностик в следующий шаг |
| `EditMode` | `Create`, `InsertFn`, `ReplaceFn`, `PatchSpan` | способ правки файла |
| `QualityPolicy` | — | критерии приёмки результата |
| `AgentTask` | — | чертёж: язык, файл, сигнатура, задача, корень |

`neuro_agent_plan.rs`: `DEFAULT_THRESHOLD = 10`, `plan_task(task,
vault_context) -> TaskPlan` строит план из сигнатуры/описания (интент,
порог, диапазон, метки, массив-параметр, vault-запрос);
`neuro_agent_plan_intent.rs` определяет интент через `has_token`/`has_any`
(`detect_intent`). План направляет генерацию и поиск в vault, но не
подставляет готовое решение.

Генерация не пишет в репозиторий напрямую: сначала `Verify` (парсер →
резолвер → typecheck → `bpc-strict`, при необходимости `cargo check`),
затем semantic gate и iron oracle; только принятый кандидат применяется.
`brain_ask` дополняет ответ поиском по vault (`vault_nodes`, `grounding`).

Почему так: обратная связь компилятора — детерминированный и дешёвый
оракул; `Verify` перед записью гарантирует, что нейро-кандидат не нарушает
строгие правила проекта.

## 10. Честность синтеза

Правила проекта запрещают подменять генерацию шаблонами:

1. В `typed_synth*`, шаблонах, паттернах и корпусе нельзя хранить готовые
   решения целевых задач `hard_v2`/`hard_bplus`/`hard_benchmark` или копии
   эталонов с переименованиями. `typed_synth.rs` в текущем срезе не
   содержит кандидатов (`candidates` пуст) — это намеренная заглушка, а
   не скрытый шаблон.
2. В 7D vault (L6) и обучающий корпус допускаются только атомарные
   примитивы и математические законы: синтаксис Rust/B-Plus, `AtomicU64`,
   SWAR-маски, сдвиги в `&mut [u8]`, модульная инверсия, общие примеры из
   `std`/`crates`.
3. Код собирается с нуля токенами и примитивами через спайки GPU SNN,
   срез 7D vault и итеративный ремонт по ошибкам `rustc` / `bpc strict` /
   `QualityPolicy` (`compiler_repair`).
4. Рост метрик достигается только качеством декодера SNN, обучением на GPU
   и `compiler_repair`, а не готовыми ответами.

Проверки: `crates/bpc-neuro/tests/hard_v2.rs` — 6 процедурных fuzz-задач
(`procedural_tlv_zero_alloc_fuzz`, `procedural_swar_bitplane_fuzz`,
`procedural_fixed_buffer_btree_fuzz`, `procedural_tiled_conv5d_fuzz`,
`procedural_csr_graph_fuzz`, `procedural_lockfree_ring_fuzz`), входы
генерируются детерминированно от seed; `hard_benchmark.rs` — 8 задач
(`merge_intervals`, `lcs`, `parse_i64`, `ring_buffer`, `topo_sort`,
`dijkstra`, `lower_bound`, `kv_sum`) с формулой `pass_at_k(n, c, k)` и
выводом `BENCH <name> pass@1=… pass@8=…`. Шаблонов решений в генераторе
нет — цифры отражают только вклад SNN/оракула/ремонта.

## 11. Почему нейро-слой устроен так

| Решение | Причина |
|---------|---------|
| 7 осей по 256 бит | совпадает с 7D vault и компиляторными осями; 1792 бита ровно ложатся в GPU-слово `u32` без хвостов |
| бит-планы и `popcount` | нет умножений в инференсе состояния; воспроизводимость на CPU/GPU |
| тропическое полукольцо | max-plus сводит пути к сложению и максимуму без потерь порядка |
| `GF(256)`-матрицы 2×2 | обратимость и табличная арифметика; дёшево на векторных регистрах |
| насыщенная арифметика | исключает переполнение при обучении и детерминирована между платформами |
| тернарные веса 5 в байт | почти 8 бит/байт без таблиц; умножение — сложение/вычитание |
| разреженность 25% | снижает трафик памяти GPU без обрушения качества |
| WGSL+`gpu_snn`/`gpu_brain` | один compute-путь на любой `wgpu`-адаптер; CPU-эталон для сверки |
| PTX-ядра `std/neuro_7d` через `nvcuda` | проверка батчей на реальном GPU без CUDA Toolkit; откат на `cpu-parallel` |
| награда из кодов ошибок | использует существующую диагностику как готовый сигнал |
| iron oracle и `compiler_repair` | дорогой оракул применяется только к прошедшим дешёвую проверку; ремонт локальный |
| пустой `typed_synth` | честность синтеза: никаких готовых решений задач в генераторе |
| проверка перед записью | строгие инварианты B-Plus важнее скорости генерации |

## 12. Ссылки

- [LANGUAGE_MODEL.md](LANGUAGE_MODEL.md) — математическая модель языка;
- [FORMAL.md](FORMAL.md) — формальная модель, 7-осевая верификация;
- [VAULT.md](VAULT.md) — 7D vault, который читает агент;
- [OPTIMIZATION.md](OPTIMIZATION.md) — синтез и e-graph;
- [RUNTIME.md](RUNTIME.md) — GPU-путь PTX/SPIR-V/HLSL и `nvcuda`;
- [MATH.md](MATH.md) — сводка формул и констант;
- [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) — место крейта в конвейере;
- [../AGENTS/INTERNALS.md](../AGENTS/INTERNALS.md) — карта исходников.
