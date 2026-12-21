# Состояние проекта

Срез на 2026-12-21. Все числа — результат прогонов на указанной ревизии и
окружении; при изменении кода их нужно перепроверять, а не переписывать по
памяти.

## 1. Ревизия и окружение

```text
repo      : C:\B-Plus, ветка main
base      : efb61fe (Pack arena, share if-conversion, and widen alias scopes)
состояние : поверх efb61fe в рабочем дереве: polyhedral-проход (fusion,
            tile/interchange/skew), произведение доменов интервал ×
            сравнение по модулю × KnownBits, закрытые формулы квадратичных
            сумм, 4-полосное расщепление моноидных циклов, 5 ограниченных
            проходов (SAT/CEGIS-супероптимизатор, e-graph, тропические
            полукольца, 5-умножение свёртки, дуальные числа), разреженные
            тензоры (std/sparse.bplus), 6 новых бенчмарков (26 пар), каналы
            std/sync.bplus на TTAS lock + futex_wait
компилятор: bpc 1.0.0-dev, Rust workspace из 16 крейтов, edition 2024
тулчейн   : stable-x86_64-pc-windows-gnu
clang     : C:\tools\llvm-mingw\bin\clang.exe (23.1.8), в PATH не входит
```

Нативный путь не требует LLVM, libc, CRT или внешнего линкера. `clang`
нужен только LLVM-режиму (`--backend llvm`, `--release` на host-цели).
`unsafe` разрешён только в `bpc-sys`; остальные крейты —
`#![forbid(unsafe_code)]`.

## 2. Проверки

| Проверка | Результат |
|----------|-----------|
| `cargo test --workspace` | 681 тест, 0 failed, doc-tests 0 |
| `cargo fmt --all -- --check` | без расхождений |
| `cargo clippy --workspace --all-targets -- -D warnings` | без предупреждений |
| E2E Windows | 80 passed, 0 failed |
| E2E Linux-цель | 77 passed, 0 failed; 3 Windows-only пропущены |
| `bpc doctor` | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)`, self-test ok |
| `bpc strict std/*.bplus` (`net`, `raw_net`, `packet`, `http`, `auth`, `tls`, `json`) | ok |
| Fuzz-корпус парсера/strict | 300 мутаций + 10 семян, без panic |
| Каталог диагностик | 119 активных кодов, равен `bpc explain` |
| Лимиты кода | `.rs` ≤ 300 строк, функции ≤ 100, без BOM, без `#[allow]` |
| Хвосты E2E | `target/e2e-tmp` пуст после прогона |

Разбиение 681 теста по крейтам:

```text
bpc-backend 40, bpc-bir 6, bpc-cli 72 (47 unit + advanced_optimizations 2 +
build_command 1 + lessons 1 + tooling 5 + differential 5 +
differential_float_vectors 1 + new_optimizations 3 + tensor_optimizations 3 +
vector_copy 1 + field_diff 1 + stream_fusion 1 + select_inline 1),
bpc-diagnostics 13, bpc-hir 9, bpc-lexer 10, bpc-llvm 27, bpc-mir 129,
bpc-parser 70, bpc-proto 15, bpc-resolver 10, bpc-source 3, bpc-strict 178,
bpc-sys 12, bpc-typecheck 49, bpc-vm 38; сумма 681.
```

Профили Cargo (`Cargo.toml`): `[profile.dev]` — `opt-level = 0`,
`debug = "line-tables-only"`, `codegen-units = 16`, `incremental = true`;
`[profile.test]` — `opt-level = 1`, `debug = "line-tables-only"`,
`codegen-units = 16`; `[profile.release]` — `lto = "thin"`,
`codegen-units = 16` (вместо `fat`/1). Замер на этом хосте: чистая сборка
`cargo clean --release; cargo build --release` — 130.9 с до правки и 41.5 с
после (≈3.15× быстрее); инкрементальная — 26–40 с. Сгенерированный код
`matmul_large` не изменился по контрольной сумме (`805300217`), прогон
`compare.ps1 -Filter matmul_large -NoRust -Runs 5` дал 61.16/62.53 мс
(min/median) против 60.07/61.58 мс в таблице — разница в пределах шума.

## 3. Конвейер

```text
compile : Src ⇀ Img
compile = emit_native ∘ verify_MIR ∘ optimize ∘ lower_MIR ∘ lower_BIR
        ∘ lower_HIR ∘ strict ∘ typecheck ∘ resolve ∘ load
```

`crates/bpc-cli/src/pipeline.rs`:

```text
.bplus + импорты (bpc-parser::load_program)
  → bpc-resolver
  → bpc-typecheck
  → bpc-strict::check_strict_with_analysis
  → bpc-hir::lower_program_with_proven_indices
  → bpc-bir::lower_program
  → bpc-mir::lower_program
  → bpc-mir::optimize_program
  → bpc-mir::verify_program
  → bpc-backend (PE32+ / ELF64 / freestanding / DLL)
    или bpc-llvm → clang -O3 -march=native (host, release)
```

Выбор бэкенда (`crates/bpc-cli/src/compile.rs`):

```text
debug      ⇒ native
--release  ∧ backend = none ∧ host ∧ clang ⇒ llvm, иначе native
--backend llvm ⇒ clang ∧ host ∧ ¬freestanding
```

`bpc build` идёт тем же путём, но только пишет образ.

MIR-оптимизации (`crates/bpc-mir`): inline (включая функции с `sret` и
локальными слотами, с ремапом `ScanEq`/`ShuffleLut` и слотов), свёртка
констант, алгебраические упрощения, DCE, copy/slot forwarding, LICM, BCE по
доказанным индексам, strength reduction степеней двойки, range-анализ,
общий if-conversion коротких ромбов в `Select` (включая многозаписные ветви
и условные обмены; ветви с памятью/вызовами не трогаются), Loop/Stream Fusion
для counted-циклов `for i in S..E` с независимыми телами, свёртка константных
циклов (CTFE), DSE и `opt_string_free` (вставка `mem_free` для
неэкранированных временных строк; в VM/native `mem_free` — no-op, освобождает
LLVM-рантайм). В LLVM-эмиттере `internal` linkage у всех функций кроме
`__bpc_main`, `freeze` для promoted-def, дедупликация `zext`/алиасов,
`alias.scope`/`noalias` для слотов, `&mut`-параметров/sret и свежих
результатов `mem_alloc` (shared `&T` могут алиасить друг друга и взаимный
`noalias` не получают), `noalias` на результаты `mem_alloc`, `inbounds` на GEP
индексной арифметики. Аллокатор LLVM-рантайма — `malloc`/`calloc`/`free` с
выравниванием 16 байт (стековые слоты ≥32 байт — `align ≥16` без
принудительного 64); `std/arena.bplus` использует 2 блока памяти: отдельный
блок значений и общий блок stamps/links.
1D loop tiling (`opt_tiling.rs` + `opt_tiling_loops.rs`) по-прежнему
отключён в `optimize_program` и остаётся тестовым (`cfg(test)`): на
`matmul_large` он давал ~8% регрессии; активный polyhedral-проход его
заменяет. Polyhedral (`opt_polyhedral*.rs`) анализирует аффинные гнёзда
циклов и зависимости (включая исключение зависимостей Фурье–Моцкиным),
затем применяет fusion соседних гнёзд, 2D/3D tiling, interchange и skew
треугольных циклов, только если легальность доказана; принимаются прямые
`Load`/`Store` без вызовов, делений и ветвлений в теле, поэтому
`matmul_large` с `mem_read_i64`/`mem_write_i64` не преобразуется.
Произведение доменов `opt_lattice*.rs` (интервал × сравнение по модулю ×
KnownBits) уточняет факты и сворачивает ветви после `opt_branch`; закрытые
формулы `opt_closed_form*.rs` сворачивают линейные и квадратичные суммы по
символьным границам (квадратичный путь — шаг 1 и `count <= 1_000_000_000`);
`opt_monoid*.rs` разворачивает моноидные циклы с загрузками в 4 независимые
скалярные полосы-аккумулятора и сливает их после цикла, оставляя скалярный
хвост. Пять ограниченных проходов (`docs/FORMAL.md`, §8.8.1): SAT/CEGIS-
супероптимизатор `opt_sat.rs` + `opt_superopt*.rs` (битовые конусы `i64`/`u64`,
`k≤3`, цена `≤5`, замена только при меньшем числе инструкций), e-graph
`opt_egraph*.rs` (`≤256` узлов, `≤4` итерации, `≤256` слияний, извлечение по
стоимости), тропические полукольца `opt_tropical.rs` (`min_i64`/`max_i64`:
идемпотентность, поглощение, константы, повтор), 5-умножение свёртки
`opt_conv_fft*.rs` (4 выхода, 16 произведений над 8 листьями, диапазон
`±2²²`) и дуальные числа `opt_dual_numbers.rs` + `opt_counts.rs` (нулевые и
дублирующиеся произведения). Все проходы проверены unit-тестами и
VM/native/LLVM-дифференциалом `advanced_optimizations.rs`.
BCE/range-анализ уточняет границы по операндам `LogicalAnd`, по
произведениям (`a * b <= k` уточняет множители, `opt_bce_refine.rs`) и
расширяет диапазоны до порогов сравнений (`widen_range`), чтобы проверки
границ снимались в циклах со ступенчатым индексом. Деление на не-степенные
константы: `clang -O3` на LLVM-пути, `magic.rs` на нативном.
В LLVM-эмиттере `emit_rotate.rs` распознаёт 32-битный поворот
`((x << k) | (x >> (32 - k))) & 0xffffffff` (и вариант с `|` в обратном
порядке, `k` 1..31) и понижает его в `llvm.fshl.i32`; старшие 32 бита
`i64` переносятся отдельно.

LLVM-эмиттер (`crates/bpc-llvm/src/emit_fn.rs`) строит SSA по алгоритму
Брауна (`ssa.rs`, `ssa_cfg.rs`): доминаторы, границы доминирования, phi-узлы
в заголовках циклов и переименование всех скалярных/указательных vreg'ов с
определениями, а также параметров и sret. `ssa_live.rs` считает liveness и
пропускает phi для мёртвых на входе в блок переменных (pruned SSA);
`alloca`/`store`/`load` заменяются SSA-именами и `phi`; неопределённые мёртвые
vreg'ы не получают стек. Контракты аргументов/возвратов: `noundef` для
скаляров, `nonnull` и `dereferenceable(N)` для ссылок и `Bytes<min..>`,
`align` только при доказуемом выравнивании типа элемента. Аварийные ветки
границ/деления получают `!prof` с весами 2000:1; тривиальные `llvm.assume` с
`lo >= hi` не генерируются.

Команды: `run`, `build`, `emit-llvm`, `check`, `strict`, `test`, `ir`,
`hir`, `bir`/`bpl`, `cfg`, `dom`, `loops`, `graph`, `fmt`, `fix`,
`explain`, `dll`, `hlsl`, `doctor`, `llms`, `init`, `mcp`, `--version`,
`--help`. Детали — [COMMANDS.md](COMMANDS.md).

## 4. Возможности языка и проверок

- Домены METAL/PLAN: `fn`, типы, структуры, `pipeline`/HLSL; `state`,
  `on`, `always`, `entry`, `exit`, `fire`.
- Ограниченные непустые срезы `Bytes<min..>`/`Bytes<min..max>`: вызов
  принимает `[N]u8` с `N` в границах, MIR убирает `BoundsCheck` для
  константного индекса `< min`; изменяемые срезы не пересекаются по
  контракту `noalias`.
- Статические диапазоны, `#[total]`/`decreases`, контракты
  `requires`/`ensures`, эффекты `pure`/`#[no_alloc]`/`#[no_io]`,
  `#![forbid(unsafe)]`, `#[must_use]`.
- Трейты, обобщения, const generics, `#[derive]`, замыкания без кучи,
  `defer`, `comptime`, `async fn`/`await` (стираются при понижении),
  арены, `view struct`/`*View`, `field Name : Bytes<N>` с явными
  смещениями, `Bytes<N>`, `BitPlane<8..256>`.
- Линейные ресурсы, сеть (TCP/UDP, IOCP/epoll/io_uring, `raw_net`,
  `af_xdp`, `rio`), потоки, `extern fn`, `#[stack_limit(N)]`,
  `#[heap_budget(N)]`, `#[hot_path]`, `#[pin_core(N)]`, taint/секреты/
  нонсы (`E0460`–`E0466`).
- SIMD-поиск и контрольные суммы (`mem_find_pattern`, `mem_checksum32`,
  `monotonic_ms`) с runtime CPUID-dispatch AVX2/SSE2 (`VPTEST`,
  `vzeroupper`); сканерные builtin'ы `scan_eq` (маска совпадений `u32`) и
  `shuffle_lut` (перестановка байт по таблице) для `[16]u8`/`[32]u8` и
  `BitPlane<128>`/`BitPlane<256>`: VM/native используют `PMOVMSKB`/`VPMOVMSKB`
  и `PSHUFB`/`VPSHUFB`, LLVM — векторный `icmp eq` + `bitcast`/`zext` и
  `llvm.x86.{avx2,ssse3}.pshuf.b` (снижается до `VPSHUFB`); прямой вызов
  `.scan_eq()`/`.shuffle_lut()` на `u8x16`/`u8x32` без промежуточных
  приведений проверен дифференциальным тестом; срезы `[]u8` пока не
  поддержаны. Обычные структуры (без `#[repr(C)]`, `#[packed]`, явных
  `@ offset`, `#[align]` и `Bytes<N>`) раскладываются по размеру полей от
  больших к меньшим в `LayoutEngine`; логические индексы полей в HIR/MIR не
  меняются. Векторные типы
  `u8x16`, `u8x32`, `i8x32`, `u16x8`,
  `u32x4`, `u64x2`; CMOV для простых select; `~>` (`lhs ~> f(args)` →
  `f(lhs, args)`, только синтаксический сахар парсера
  `parser/pipe.rs`); `asm!` и привилегированные интринсики; типизированный
  MMIO (`std/mmio.bplus`); freestanding `x86_64-none`.
- `std/`: `iter`, `string`, `vec`, `arena`, `sync`, `mmio`, `crypto`
  (SHA-256, HMAC, base64, ChaCha20-Poly1305, X25519), `json`, `http`,
  `redis`, `pg`, `auth`, `tls`, `net`, `raw_net`, `packet`.
- `dll_open`/`dll_sym`/`c_call` запрещены (`E0450`).

## 5. Диагностика и документация

- `bpc explain` содержит 119 кодов `E0001`…`E0702`. Выведены из активного
  набора: `E0003`, `E0004`, `E0103`, `E0105`, `E0106`, `E0108`, `E0142`,
  `E0203`–`E0209`, `E0211`, `E0901`–`E0904`.
- `AGENTS/ERROR_CODES.md` и `docs/language[/en]/diagnostics.md` генерируются
  из каталога `bpc explain`; `explain_tests.rs` проверяет точное равенство
  `ACTIVE_CODES` и каталога.
- Форматы `Diagnostic` JSON и `BPC_DIAG_LOG` —
  [AI_ERRORS.md](AI_ERRORS.md) и [schemas/README.md](schemas/README.md).
- Встроенный гайд `llms.txt`: `bpc llms`, `bpc init`, MCP-сервер `bpc mcp`
  (`bpc_check`, `bpc_explain`, `bpc_guide`).
- Справочник языка: `docs/language/README.md` (RU),
  `docs/language/en/README.md` (EN); обзор — `docs/LANGUAGE.md`;
  формальная модель — `docs/FORMAL.md`.

## 6. Известные ограничения

1. **LLVM-путь.** Проверен с `clang` 23.1.8: `bpc run --release` и
   `bpc build --release` идут через `bpc-llvm`. Фолбэк на native срабатывает
   только при отсутствии `clang` (проверено временным переименованием).
   Часть builtin'ов (`net_set_timeout` из `std/net.bplus` и др.) пока не
   поддержана LLVM-путём — для таких программ нужен `--backend native`.
   `str_concat` и `i64_to_string` поддержаны (`runtime_string.rs`); каждый
   `str_concat` выделяет новый буфер, а MIR-проход `free_strings` вставляет
   `mem_free` на последнем использовании неэкранированных временных строк
   (LLVM-рантайм освобождает буфер, ручной `mem_free` исключается
   escape-анализом). На `http_json_serde` пиковая память снизилась с 57.34 до
   3.21 MiB (Rust — 3.52 MiB, 0.91x).
2. **Кросс-цель.** `bpc run` с не-host целью не исполняет образ: с `-o`
   пишет файл и возвращает код 1 `cannot run <Target> image on this host`,
   без `-o` файл не пишется. ELF на Windows-хосте проверяется структурно;
   реального запуска ELF, `io_uring`, threads, freestanding, `asm!`, futex
   в этом окружении нет.
3. **Импорты PE.** `kernel32.dll` (18), `kernelbase.dll` (3), `ws2_32.dll`
   (19); всего 40 слотов, `DESCRIPTOR_SIZE=80`, `IAT_SIZE=320`.
   Linux-образ — статический `ET_EXEC` без libc/`PT_INTERP`; `io_uring` и
   потоки через raw syscall (`mmap`, `clone`, `wait4`).
4. **TLS.** `std/tls.bplus` реализует TLS 1.3 record/ClientHello и
   HKDF/expand-label; полного handshake с проверкой сертификатов нет.
5. **Raw NIC.** `af_xdp_*`/`rio_*` на неподдерживаемых хостах возвращают
   `-1`; strict-правила, capability-гейтинг и in-flight защита
   (`E0423`/`E0428`) реализованы и покрыты тестами. Реальные NIC/AF_XDP/RIO
   требуют соответствующего хоста.
6. **Freestanding и ring 0.** Образы и привилегированные инструкции нельзя
   запустить в этом окружении: проверяются байты инструкций, структура
   ELF/flat-образа и отказы VM/LLVM; VM явно отклоняет `asm!` и MMIO.
7. **Оптимизатор и roadmap.** Реализованы и включены в `optimize_program`:
   polyhedral-проход, произведение доменов интервал × сравнение по модулю ×
   KnownBits, закрытые формулы линейных и квадратичных полиномиальных сумм,
   4-полосное расщепление моноидных циклов (скалярные независимые полосы;
   аппаратный SLP-векторный кодогенератор не заявляется). Не реализованы:
   field/morphism IR, автопараллельный `~>` потоков, фиберы, единый сетевой
   поллер поверх IOCP/epoll/io_uring, расширенные доказательства границ
   срезов, SoA/стабильный ABI/DLL-инструменты, захватывающие замыкания в
   `thread_spawn`, многоаргументные итераторы замыканий, self-host bootstrap,
   BDD-синтез ветвей, SoA по умолчанию, `VPGATHERDD`, `POPCNT`/`PDEP`,
   `std/succinct.bplus`, `Bijection`, SIMD DFA, MIR SROA для локальных
   агрегатов, сужение разрядности по диапазонам, escape-анализ с переносом
   `mem_alloc` на стек, alias-контракты для `Ty::Ptr`/строк/срезов.
   LLVM-рантайм `std/sync.bplus` поддерживает `thread_*`, `atomic_*`,
   `mutex_*`, `futex_*` через `atomicrmw`/`cmpxchg`, `CreateThread`/
   `pthread_create` и `WaitOnAddress`/`futex`; `examples/threads.bplus` и
   `examples/thread_pool.bplus` работают под LLVM на Windows-хосте, Linux-цель
   проверена по IR-символам без запуска; простои воркеров пула — спин 64
   итерации `cpu_pause()` и `futex_wait(..., -1)`, каналы — TTAS lock со
   спином 256 `cpu_pause()` и `futex_wait`; нативный аллокатор всё ещё не
   потокобезопасен. `shuffle_lut` реализован через
   `PSHUFB`/`VPSHUFB`, `scan_eq` — через `PMOVMSKB`/`VPMOVMSKB` + `icmp eq`;
   остальных сканерных builtin'ов нет. Stream Fusion ограничен
   counted-циклами `for i in S..E` с независимыми телами; `BitPlane<N>`
   поддержан для 8/16/32/64/128/256 бит; `field` bounds использует свободный
   код `E0323` (`E0467` занят PLAN timeouts). Старый 1D tiling остаётся
   тестовым; `matmul_large` не преобразуется polyhedral-проходом из-за
   вызовов `mem_read_i64`/`mem_write_i64` в теле. Бенчмарков 26 пар
   (`regex_dfa`, `raytrace_bvh`, `sobel_blur_simd`, `astar_grid`,
   `sha256_blocks`, `mpmc_pipeline` добавлены к 20 прежним); `base64_avx2`
   не выражается текущими векторными операциями B-Plus и заменён на
   `sha256_blocks`. `collatz` остаётся около 1.0x (ctz-батчинг не
   реализован). Фиктивных бенчмарков и непроверенных ускорений нет.

## 7. Бенчмарки (эмпирические)

`benchmarks/RESULTS.md` — генерация 2026-12-21 23:32, B-Plus (`bpc-llvm`,
`clang -O3 -march=native`) против Rust (`rustc -O`), одинаковые алгоритмы,
7 измерений после прогрева, `min`/`median` в мс, 26 задач, расхождений
контрольных сумм нет:

| Задача | B-Plus min | B-Plus median | Rust min | Rust median | B-Plus/Rust (min) | Память B-Plus/Rust |
|--------|--------|-----------|----------|-------------|---------------|----------------|
| `arena_tree` | 30.18 | 32.30 | 29.42 | 33.70 | 1.03 | 0.97 |
| `astar_grid` | 86.87 | 87.25 | 64.67 | 67.82 | 1.34 | 0.65 |
| `chacha20` | 52.29 | 53.87 | 75.34 | 78.35 | 0.69 | 0.91 |
| `collatz` | 132.55 | 134.55 | 132.95 | 139.35 | 1.00 | 0.91 |
| `conv2d_stencil` | 28.33 | 29.84 | 37.36 | 38.02 | 0.76 | 0.92 |
| `fib` | 4.32 | 4.82 | 5.47 | 6.13 | 0.79 | 0.91 |
| `field_stream` | 8.77 | 9.08 | 37.76 | 40.17 | 0.23 | 0.91 |
| `hash_probe` | 73.23 | 74.98 | 65.01 | 68.68 | 1.13 | 0.94 |
| `http_json_serde` | 118.73 | 121.28 | 124.06 | 126.53 | 0.96 | 0.91 |
| `json_scan` | 29.75 | 30.59 | 53.60 | 54.97 | 0.56 | 0.91 |
| `loop_sum` | 22.86 | 23.90 | 23.92 | 24.81 | 0.96 | 0.91 |
| `lz_compress` | 48.25 | 49.15 | 41.87 | 42.56 | 1.15 | 0.91 |
| `matmul` | 4.83 | 5.09 | 5.68 | 6.15 | 0.85 | 0.92 |
| `matmul_large` | 66.88 | 67.56 | 112.28 | 120.57 | 0.60 | 0.93 |
| `mpmc_pipeline` | 196.90 | 213.66 | 149.03 | 162.82 | 1.32 | 0.89 |
| `nbody` | 5.40 | 5.56 | 6.48 | 6.88 | 0.83 | 0.91 |
| `parallel_reduce` | 7.64 | 8.07 | 9.20 | 9.80 | 0.83 | 0.89 |
| `raytrace_bvh` | 107.65 | 109.36 | 104.40 | 106.11 | 1.03 | 0.82 |
| `regex_dfa` | 43.02 | 43.58 | 43.96 | 45.47 | 0.98 | 0.94 |
| `sha256_blocks` | 40.81 | 41.69 | 30.90 | 32.38 | 1.32 | 0.91 |
| `sieve` | 5.18 | 5.29 | 5.14 | 5.73 | 1.01 | 0.96 |
| `simd_hashmap` | 106.60 | 115.98 | 133.20 | 134.20 | 0.80 | 0.97 |
| `sobel_blur_simd` | 13.84 | 14.21 | 17.43 | 18.76 | 0.79 | 0.96 |
| `sort` | 6.92 | 7.27 | 7.38 | 7.94 | 0.94 | 0.91 |
| `varint_decode` | 6.40 | 6.74 | 8.00 | 8.85 | 0.80 | 0.89 |
| `work_stealing_queue` | 19.61 | 20.36 | 21.46 | 22.37 | 0.91 | 0.90 |

`benchmarks/RESULTS.md` также содержит latency/throughput-таблицу
(`ns/unit`, `MB/s` по median и метаданным workload) и таблицу метаданных
(`Unit`, `Units`, `Bytes`); пик RSS — максимум working set за измеренные
прогоны. Быстрее Rust (17 задач): `field_stream` 0.23, `json_scan` 0.56,
`matmul_large` 0.60, `chacha20` 0.69, `conv2d_stencil` 0.76, `fib` 0.79,
`sobel_blur_simd` 0.79, `simd_hashmap` 0.80, `varint_decode` 0.80,
`nbody` 0.83, `parallel_reduce` 0.83, `matmul` 0.85,
`work_stealing_queue` 0.91, `sort` 0.94, `http_json_serde` 0.96,
`loop_sum` 0.96, `regex_dfa` 0.98; паритет `collatz` 1.00; медленнее
`sieve` 1.01, `arena_tree` 1.03, `raytrace_bvh` 1.03, `hash_probe` 1.13,
`lz_compress` 1.15, `sha256_blocks` 1.32, `mpmc_pipeline` 1.32 и
`astar_grid` 1.34. Новые пары: `regex_dfa` (парсер + Thompson NFA + DFA по
подмножествам, скан 8 MiB), `raytrace_bvh` (60000 лучей по BVH из 8192
треугольников, целочисленная фиксированная геометрия), `sobel_blur_simd`
(блюр + Sobel, `i16x16` в B-Plus против скалярных циклов Rust),
`astar_grid` (200 A*-запросов на сетке 128×128 с бинарной кучей),
`sha256_blocks` (65536 блоков SHA-256; явная замена AVX2 Base64, который
не выразить текущими векторными операциями) и `mpmc_pipeline` (200000
элементов через ограниченный канал на 1024 слота, 4 producer + 4 consumer;
B-Plus — каналы `std/sync.bplus` со spin-then-`futex_wait`, Rust —
`Mutex<VecDeque>` + `Condvar`). Отдельный тихий прогон `mpmc_pipeline`
(15 измерений после 2 прогревов) дал B-Plus 170.32/174.97 против Rust
183.82/194.51 мс (0.93x по min).
Прежние шесть добавленных пар: `conv2d_stencil` (3×3 Gaussian stencil,
160×160, 1024 итерации), `lz_compress` (LZ77 hash-chain, 32K корзин,
глубина 12, 256 KiB × 4), `arena_tree` (500k узлов × 4 раунда на
`std/arena.bplus` с O(1) free-list, обход, удаление каждого 7-го,
повторное использование 10k слотов), `simd_hashmap` (SwissTable-подобная
таблица, группы по 16 байт, `scan_eq`, 1M insert/lookup/delete + 200k),
`http_json_serde` (50k циклов JSON + HTTP-ответ поверх `std/json.bplus`
и `std/string.bplus`, HTTP-разбор локальный из-за отсутствия
`net_set_timeout` в LLVM), `work_stealing_queue` (`thread_pool_new(1024, 8)`,
512 неравномерных задач через `atomic_add`). Пик памяти B-Plus ниже Rust
на всех 26 задачах (0.65–0.97x): в обычных задачах 3.19–3.58 MiB против
3.49–3.89 MiB, `matmul_large` 8.75 против 9.43 MiB, `hash_probe` 10.75
против 11.44 MiB, `simd_hashmap` 20.75 против 21.43 MiB, `arena_tree`
18.04 против 18.61 MiB, `sobel_blur_simd` 14.98 против 15.66 MiB,
`regex_dfa` 10.82 против 11.50 MiB, `astar_grid` 3.19 против 4.89 MiB,
`raytrace_bvh` 3.96 против 4.86 MiB. `http_json_serde` после `free_strings`
— 3.21 против 3.54 MiB (раньше 57.34 MiB).
На общем Windows-хосте тайминги шумят между прогонами: `collatz` и `sieve`
около 1.0x (в этом прогоне 1.00x и 1.01x), `http_json_serde` 0.96x,
`mpmc_pipeline` 1.32x в этом прогоне против 0.99x в предыдущем,
`regex_dfa` 0.98x против 1.59x ранее (медианы обоих прогонов близки);
таблица честно приводит значения конкретного прогона. Отношение — по min,
`ns/unit` и `MB/s` — по median.
`benchmarks/compare.ps1` собирает B-Plus через `bpc run --release`, печатает
выбранный backend и probe `llvm:`.
`matmul_large` (512×512 плоские массивы `i64`, контрольная сумма `805300217`)
добавлен как cache-heavy нагрузка. Вклад старого 1D tiling измерен
отдельным чередующимся A/B на одном и том же компиляторе с включённым и
отключённым проходом (20 раундов после 2 прогревов, контрольная сумма
совпадает): ON min/median/mean 59.89/63.76/64.64 мс, OFF
55.56/58.94/59.09 мс, память в обоих случаях 8.76 MiB. То есть 1D tiling на
`matmul_large` медленнее примерно на 8%, поэтому он отключён в
`optimize_program` (проход остался тестовым). Активный polyhedral-проход
тело `matmul_large` с вызовами `mem_read_i64`/`mem_write_i64` не
преобразует.

## 8. Ближайшие шаги

1. Держать `fmt`/`clippy`/`cargo test --workspace`/E2E зелёными после
   каждой правки.
2. Расширять поддержку builtin'ов в `bpc-llvm`, чтобы `--release` работал
   для большего числа std-модулей.
3. При изменении диагностики синхронно обновлять `explain_*.rs`,
   `ACTIVE_CODES`, `AGENTS/ERROR_CODES.md` и таблицы диагностик.
4. Закрывать пункты roadmap и покрывать их тестами; не добавлять
   незавершённое в раздел реализованного.
