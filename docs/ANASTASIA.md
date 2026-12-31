# Дневник сети Anastasia

## 1. Определение

**Anastasia** — нейронная сеть проекта B-Plus. Объём: **1.07 млрд
параметров** (`1 070 000 000`). Дневник фиксирует прогресс сети: что
сделано, что проверено и какой следующий шаг.

| Поле | Значение |
|------|----------|
| Имя | Anastasia (`NEURAL_ENTITY_NAME` в `crates/bpc-neuro/src/lib.rs`) |
| Проект | B-Plus (`C:\B-Plus`) |
| Параметров | 1.07 млрд (`1 070 000 000`) |
| Назначение | развитие нейро-подсистемы проекта и накопление прогресса |
| Формат записей | одна запись на этап, сверху вниз по дате |

### 1.1. Правила ведения

1. Каждая запись начинается с даты и номера этапа.
2. В записи указываются только проверенные факты: изменения, коммиты,
   результаты тестов и метрики прогресса.
3. Если метрика не измерена, она не выдумывается, а помечается как
   «не измерялось».
4. В конце записи — следующий шаг сети.

### 1.2. Сигнал прогресса

В `crates/bpc-neuro/src/verify_progress.rs` прогресс задачи оценивается в
милли-единицах (`0..=1000`):

```text
progress = 100·[compiled] + 750·(passed / total) + 150·[passed = total ∧ quality_ok]
```

Почему так: компиляция даёт базовый прогресс (`100`), прохождение
ассертов — основной вклад (`750`), а качество (`150`) учитывается только
при полном прохождении. Это позволяет видеть частичный прогресс сети, а не
только «прошло / не прошло».

## 2. Записи

### 2026-12-30 — этап 0001

**Состояние сети.** Anastasia — сеть B-Plus на 1.07 млрд параметров;
дневник заведён в проекте (`docs/ANASTASIA.md`).

**Что сделано:**
- документация проекта сверена с фактическим кодом (SIMD `Simd<T,N>`,
  GPU/PTX 8.8/SPIR-V 1.5/HLSL, `nvcuda`, `bpc-neuro`);
- исправлено устаревшее `no generic Simd<T,N>` в `bpc-vault`;
- коммит `f495bd1` отправлен в GitHub (`github/main`);
- проверки: `cargo test -p bpc-vault --lib` — 24 passed; workspace — 1187
  тестов; E2E — 82/82 на Windows и 79/79 на Linux-цели.

**Прогресс сети:**
- в `bpc-neuro` появился сигнал частичного прогресса (`verify_progress.rs`,
  веса `100 / 750 / 150`);
- развиваются оракулы и модули уточнения (`verify_*`, `compiler_repair`,
  `neuro_agent_refine`);
- Anastasia внесена в 7D-память (L2, домен `memory`): сеть B-Plus на
  1.07 млрд параметров, дневник `docs/ANASTASIA.md`, сигнал прогресса
  `verify_progress_milli`;
- артефакт сети в проекте: `.bpc/neuro_gpu_snn.bin` — 1 073 741 844 байт
  (≈1.07 ГБ).

**Следующий шаг:** продолжать вести записи о прогрессе сети после каждого
значимого этапа и сверять цифры прогресса с кодом и тестами.

### 2026-12-30 — этап 0002

**Состояние сети.** Имя сети — **Anastasia** (`NEURAL_ENTITY_NAME` в
`crates/bpc-neuro/src/lib.rs`); дневник ведётся в `docs/ANASTASIA.md`.

**Что сделано:**
- Test-Driven Refinement: `oracle_test_output.rs` разбирает вывод тестов
  (`X/Y passed`, имена `FAILED`, строки `assertion` / `left:` / `right:`);
  `E-ORACLE-TEST` в Rust- и B+-оракулах несёт имя упавшего теста и прогресс;
  `neuro_agent_refine.rs` строит точечные мутации предыдущего кода, а
  `neuro_agent_react.rs` передаёт прошлый код в контекст следующей попытки;
- градуированная награда: `verify_progress.rs` — компиляция `+100`, доля
  пройденных assert `750·(passed/total)`, качество `+150` при полном
  прохождении; частичный прогресс влияет на `value_milli`, `feedback_bonus`
  и STDP (`phase2_evolve_reinforce.rs`);
- нейроморфные примитивы L6 в `corpus/math_mastery/`:
  `neuromorphic_lif.bplus` (LIF/Izhikevich fixed-point, рефрактерный счётчик),
  `event_spikes_bits.bplus` (`x & (x - 1)`, битпланы, затухание трасс),
  `bsp_cacheline_shards.bplus` (шардирование по 64-байтовым линиям, барьер
  фаз); все три проходят `bpc strict` (`ok`);
- атомарные примитивы сохранены в 7D Vault (слой 7, домен `patterns`).

**Проверки:**
- `cargo +stable-x86_64-pc-windows-gnu test -p bpc-neuro --lib -j 44` —
  **148 passed; 0 failed**;
- `hard_bplus` — 7 passed, `BENCH_BPLUS TOTAL pass@1=0.000 pass@8=0.000`;
- `hard_v2` — 7 passed, `BENCH_V2 TOTAL pass@1=0.000 pass@8=0.000`;
- `hard_benchmark` — 1 passed, `BENCH TOTAL pass@1=0.000 pass@8=0.000`;
- логи: `.bpc/lib_after_tdr.log`, `.bpc/hard_bplus_tdr.log`,
  `.bpc/hard_v2_tdr.log`, `.bpc/hard_benchmark_tdr.log`.

**Прогресс сети:** частичная награда и обратная связь с именем упавшего теста
работают; метрики бенчмарков пока честно нулевые — требуется дальнейшее
развитие генератора и декомпозиции.

**Следующий шаг:** развивать bottom-up проверку микро-функций и
декомпозицию для `conv`, `btree`, `graph`, `modinv`, не подменяя генератор
готовыми решениями; после улучшений повторить замеры и Phase 2.

### 2026-12-30 — этап 0003

**Состояние сети.** Anastasia ведёт контрольный цикл
«Обучение → Замер → Дневник»; добавлено Bottom-Up разбиение и градуированный
отбор кандидатов в Phase 2.

**Что сделано:**
- `bottom_up_plan.rs`: планировщик режет длинную скалярную спецификацию на
  2–4 микро-шага (`<name>_stepN`, те же параметры и возвращаемый тип),
  сложные/короткие задачи и edit-режим не трогает;
- `bottom_up_steps.rs`: каждая микро-функция проходит свой мини-цикл TDR
  (генерация → Iron Oracle → feedback → refine, до 2 итераций) с
  `verify_progress` и лимитом строк `15..=35` (флаг `in_band`); только
  прошедшая Iron Oracle сигнатура сохраняется в 7D Vault
  (`store_function_signature`) и попадает в контекст оркестратора
  (`verified_helper_signature`), а её исходник — кандидатом-префиксом;
- `bottom_up.rs`: `process_success` теперь фиксирует сигнатуры только
  проверенных узлов;
- `phase2_select.rs`: в Phase 2 статический пул расширен до 48 кандидатов,
  проверяется (до 8 потоков), затем в окно `MAX_VERIFY_PER_SEED=24`
  отбираются кандидаты по измеренной награде (tier `passed+improved` →
  `passed` → `progress>0` → `reward_milli` → `progress_milli`), а не только
  по `estimate_cost`; самый дешёвый кандидат сохраняется в окне.

**Прогресс сети (Phase 2, GPU, batch=256):**
- `tasks=40 bplus_tasks=20 rust_tasks=20 passed=40 failed=0
  clippy_checked=20 clippy_passed=20 stdp_updates=1202 total_iterations=40
  backend=gpu-wgpu elapsed_ms=135770`;
- `formula seeds=6 variants=1536 verified=288 improved=2 saved=2
  best_reward=2001 stdp_updates=38 backend=gpu-wgpu` — первый честный сдвиг:
  было `verified=144 improved=0 saved=0 stdp_updates=0`;
- веса сохранены: `.bpc/neuro_gpu_snn.bin`.

**Честные замеры после изменений:**
- `cargo test -p bpc-neuro --lib` — **152 passed; 0 failed**;
- `hard_bplus` — обёртки 7 passed, `BENCH_BPLUS TOTAL pass@1=0.000
  pass@8=0.000` (лог `.bpc/hard_bplus_tdr2.log`);
- `hard_v2` — обёртки 7 passed, `BENCH_V2 TOTAL pass@1=0.000 pass@8=0.000`
  (лог `.bpc/hard_v2_tdr2.log`);
- лог Phase 2: `.bpc/phase2_tdr.log`.

**Следующий шаг:** добиться, чтобы оркестратор вызывал проверенные
микро-функции и проходил семантические assert'ы на `hard_bplus`/`hard_v2`,
затем повторить цикл «Обучение → Замер → Дневник».

### 2026-12-31 — этап 0002

**Что сделано:**
- GitHub `main` возвращён на чистую историю `TSSbylka2W` (`51e58df`) без
  merge-коммита с GitLab-историей;
- подготовлена чистая ветка `gitlab-main` (`0a55702`) от старой истории
  GitLab (`472823d`) с одним коммитом автора `bylka2W`; дерево совпадает с
  `main`;
- добавлен `scripts/push.ps1`: коммит в `main` от `TSSbylka2W`, пуш в
  `github`, зеркальный коммит в `gitlab-main` от `bylka2W` и пуш в `origin`;
- правило закреплено в `AGENTS.md`, `AGENTS/COMMANDS.md`, `AGENTS/README.md`
  и в 7D-памяти.

**Прогресс сети:** процесс пуша отделён от личности сети: GitHub-история
принадлежит `TSSbylka2W`, GitLab-история — `bylka2W`, а сеть Anastasia
фиксирует этапы в этом дневнике.

**Следующий шаг:** GitLab `main` пока защищена от force-push; после
разрешения Allowed to force push отправить `gitlab-main → origin/main` и
дальше пушить только через `scripts/push.ps1`.

## 3. Почему так

Дневник — это не отчёт о компиляторе, а история прогресса Anastasia внутри
B-Plus. Формула прогресса и краткие записи дают воспроизводимую динамику:
по каждой записи видно, какие проверки пройдены, какой коммит закреплён и
какой этап закрыт. Так прогресс сети можно сверять с фактическим состоянием
репозитория, не полагаясь на память.

См. также: [NEURO.md](NEURO.md), [VAULT.md](VAULT.md),
[../AGENTS/STATUS.md](../AGENTS/STATUS.md).
