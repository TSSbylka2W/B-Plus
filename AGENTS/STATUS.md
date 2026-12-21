# Состояние проекта

Срез на 2026-12-21. Все числа — результат прогонов на указанной ревизии и
окружении; при изменении кода их нужно перепроверять, а не переписывать по
памяти.

## 1. Ревизия и окружение

```text
repo      : C:\B-Plus, ветка main
base      : 86cf306 (Optimize string lifetimes, inline slots, and LLVM IR metadata)
состояние : закоммичена партия: malloc/calloc-аллокатор и align 16, свободная
            упаковка std/arena.bplus, общий if-conversion ромбов в Select,
            alias.scope/noalias для слотов, &mut-параметров/sret и свежих
            аллокаций, inbounds-GEP, чистка IR рантайма строк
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
| `cargo test --workspace` | 607 тестов, 0 failed, doc-tests 0 |
| `cargo fmt --all -- --check` | без расхождений |
| `cargo clippy --workspace --all-targets -- -D warnings` | без предупреждений |
| E2E Windows | 79 passed, 0 failed |
| E2E Linux-цель | 76 passed, 0 failed; 3 Windows-only пропущены |
| `bpc doctor` | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)`, self-test ok |
| `bpc strict std/*.bplus` (`net`, `raw_net`, `packet`, `http`, `auth`, `tls`, `json`) | ok |
| Fuzz-корпус парсера/strict | 300 мутаций + 10 семян, без panic |
| Каталог диагностик | 119 активных кодов, равен `bpc explain` |
| Лимиты кода | `.rs` ≤ 300 строк, функции ≤ 100, без BOM, без `#[allow]` |
| Хвосты E2E | `target/e2e-tmp` пуст после прогона |

Разбиение 607 тестов по крейтам:

```text
bpc-backend 40, bpc-bir 6, bpc-cli 64 (47 unit + build_command 1 +
lessons 1 + tooling 5 + differential 5 + differential_float_vectors 1 +
vector_copy 1 + field_diff 1 + stream_fusion 1 + select_inline 1),
bpc-diagnostics 13, bpc-hir 9, bpc-lexer 10, bpc-llvm 27, bpc-mir 63,
bpc-parser 70, bpc-proto 15, bpc-resolver 10, bpc-source 3, bpc-strict 178,
bpc-sys 12, bpc-typecheck 49, bpc-vm 38; сумма 607.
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
1D loop tiling (`opt_tiling.rs` + `opt_tiling_loops.rs`) отключён в
`optimize_program` и остаётся только тестовым (`cfg(test)`): на `matmul_large`
он давал ~8% регрессии; 2D/3D Tile + Loop Interchange не реализован.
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
7. **Roadmap.** Не реализованы: фиберы, единый сетевой поллер поверх
   IOCP/epoll/io_uring, расширенные доказательства границ срезов,
   SoA/стабильный ABI/DLL-инструменты, захватывающие замыкания в
   `thread_spawn`, многоаргументные итераторы замыканий, self-host
   bootstrap, BDD-синтез ветвей, SoA по умолчанию, `VPGATHERDD`,
   `POPCNT`/`PDEP` и `std/succinct.bplus`, `Bijection`, SIMD DFA,
   polyhedral scheduler, автоматическое параллельное исполнение `~>`
   потоков (нет представления stream/независимости в HIR/BIR/MIR, VM-потоки
   синхронны; LLVM-рантайм `std/sync.bplus` уже поддерживает `thread_*`,
   `atomic_*`, `mutex_*`, `futex_*` через `atomicrmw`/`cmpxchg`, `CreateThread`/
   `pthread_create` и `WaitOnAddress`/`futex`, `examples/threads.bplus` и
   `examples/thread_pool.bplus` работают под LLVM на Windows-хосте; Linux-цель
   проверена только по IR-символам, без запуска; простои воркеров пула — короткий
   спин 64 итерации `cpu_pause()` и затем блокирующий `futex_wait(..., -1)`;
   нативный аллокатор всё ещё не потокобезопасен). `shuffle_lut` реализован через `PSHUFB`/`VPSHUFB`,
   `scan_eq` — через `PMOVMSKB`/`VPMOVMSKB` + `icmp eq`; `VPGATHERDD`,
   `POPCNT`/`PDEP` и остальных сканерных builtin'ов нет; MIR SROA для
   локальных агрегатов, сужение разрядности по диапазонам, escape-анализ с
   переносом `mem_alloc` на стек, alias-контракты для `Ty::Ptr`/строк/срезов,
   2D/3D tile+interchange и автоматический параллелизм `~>` не
   реализованы. Stream Fusion ограничен counted-циклами
   `for i in S..E` с независимыми телами; `BitPlane<N>` поддержан для
   8/16/32/64/128/256 бит; `field` bounds использует свободный код `E0323`
   (`E0467` занят PLAN timeouts). 1D tiling отключён, 2D/3D polyhedral
   tile/interchange, KnownBits, закрытые формулы полиномиальных
   рекуррентностей, автоматическое расщепление моноидов, field/morphism IR
   и автопараллельный `~>` не реализованы. Шесть контрольных бенчмарков
   (`conv2d_stencil`, `lz_compress`, `arena_tree`, `simd_hashmap`,
   `http_json_serde`, `work_stealing_queue`) добавлены с парными
   Rust-версиями; 6 остальных старых кандидатов (`nbody`, `json_scan`,
   `hash_probe`, `parallel_reduce` и др.) также закрыты. `collatz`
   остаётся около 1.0x (ctz-батчинг не реализован). Фиктивных
   бенчмарков и непроверенных ускорений для нереализованного нет.

## 7. Бенчмарки (эмпирические)

`benchmarks/RESULTS.md` — генерация 2026-12-21 17:57, B-Plus (`bpc-llvm`,
`clang -O3 -march=native`) против Rust (`rustc -O`), одинаковые алгоритмы,
7 измерений после прогрева, `min`/`median` в мс, 20 задач, расхождений
контрольных сумм нет:

| Задача | B-Plus min | B-Plus median | Rust min | Rust median | B-Plus/Rust (min) | Память B-Plus/Rust |
|--------|--------|-----------|----------|-------------|---------------|----------------|
| `arena_tree` | 29.65 | 33.72 | 30.66 | 33.72 | 0.97 | 0.97 |
| `chacha20` | 53.16 | 56.73 | 83.50 | 92.11 | 0.64 | 0.91 |
| `collatz` | 133.04 | 143.49 | 140.01 | 154.66 | 0.95 | 0.91 |
| `conv2d_stencil` | 28.82 | 29.92 | 38.69 | 41.75 | 0.74 | 0.93 |
| `fib` | 4.88 | 5.01 | 5.31 | 5.96 | 0.92 | 0.91 |
| `field_stream` | 10.06 | 11.39 | 39.27 | 40.55 | 0.26 | 0.91 |
| `hash_probe` | 75.78 | 83.03 | 65.89 | 71.04 | 1.15 | 0.94 |
| `http_json_serde` | 119.64 | 122.58 | 126.99 | 158.37 | 0.94 | 0.91 |
| `json_scan` | 30.72 | 32.78 | 56.67 | 66.43 | 0.54 | 0.91 |
| `loop_sum` | 22.18 | 23.47 | 22.74 | 25.93 | 0.98 | 0.91 |
| `lz_compress` | 47.81 | 51.80 | 41.35 | 46.32 | 1.16 | 0.91 |
| `matmul` | 4.65 | 4.83 | 5.83 | 6.00 | 0.80 | 0.92 |
| `matmul_large` | 69.92 | 75.53 | 118.17 | 123.78 | 0.59 | 0.93 |
| `nbody` | 5.45 | 5.62 | 5.99 | 7.39 | 0.91 | 0.91 |
| `parallel_reduce` | 6.79 | 8.47 | 9.27 | 9.80 | 0.73 | 0.89 |
| `sieve` | 4.57 | 5.26 | 5.12 | 5.86 | 0.89 | 0.96 |
| `simd_hashmap` | 114.16 | 121.76 | 129.49 | 132.19 | 0.88 | 0.97 |
| `sort` | 6.54 | 7.14 | 6.86 | 7.25 | 0.95 | 0.91 |
| `varint_decode` | 6.08 | 6.37 | 8.46 | 10.89 | 0.72 | 0.89 |
| `work_stealing_queue` | 19.90 | 21.14 | 20.86 | 23.06 | 0.95 | 0.90 |

Новые бенчмарки: `conv2d_stencil` (3×3 Gaussian stencil, 160×160,
1024 итерации), `lz_compress` (LZ77 hash-chain, 32K корзин, глубина 12,
256 KiB × 4), `arena_tree` (500k узлов × 4 раунда на `std/arena.bplus` с
O(1) free-list, обход, удаление каждого 7-го, повторное использование
10k слотов), `simd_hashmap` (SwissTable-подобная таблица, группы по 16
байт, `scan_eq`, 1M insert/lookup/delete + 200k), `http_json_serde`
(50k циклов JSON + HTTP-ответ поверх `std/json.bplus` и `std/string.bplus`,
HTTP-разбор локальный из-за отсутствия `net_set_timeout` в LLVM),
`work_stealing_queue` (`thread_pool_new(1024, 8)`, 512 неравномерных
задач через `atomic_add`). Пик памяти B-Plus в обычных задачах
3.17–3.57 MiB (8.75 MiB на `matmul_large`, 10.74 MiB на `hash_probe`,
20.74 MiB на `simd_hashmap`) против 3.48–3.83 MiB (9.42 MiB, 11.43 MiB,
21.42 MiB) у Rust. `http_json_serde` после `free_strings` — 3.19 MiB против
3.52 MiB (0.91x; раньше 57 MiB из-за неосвобождаемых временных строк),
`arena_tree` — 18.01 против 18.59 MiB (0.97x; Arena упакована в два блока
памяти: values и общий stamps/links; Rust-версия использует `Vec<Node>`).
`collatz` держится около 1.0x и заметно шумит между
прогонами (0.95–1.13x); `lz_compress` ≈ 1.15x, `hash_probe` ≈ 1.15x,
`sort` ≈ 0.95x.
`benchmarks/compare.ps1` собирает B-Plus через `bpc run --release`, печатает
выбранный backend и probe `llvm:`. `matmul_large` (512×512 плоские массивы
`i64`, контрольная сумма `805300217`) добавлен как cache-heavy нагрузка.
Вклад tiling измерен отдельным чередующимся A/B на одном и том же компиляторе
с включённым и отключённым проходом (20 раундов после 2 прогревов, контрольная
сумма совпадает): ON min/median/mean 59.89/63.76/64.64 мс, OFF
55.56/58.94/59.09 мс, память в обоих случаях 8.76 MiB. То есть 1D tiling на
`matmul_large` медленнее примерно на 8% (median +8.16%, min +7.80%,
mean +9.39%), поэтому он отключён в `optimize_program` (проход остался
тестовым). После отключения прогон `compare.ps1 -Filter matmul_large -NoRust
-Runs 15` дал min/median 55.91/59.33 мс при 8.79 MiB.

## 8. Ближайшие шаги

1. Держать `fmt`/`clippy`/`cargo test --workspace`/E2E зелёными после
   каждой правки.
2. Расширять поддержку builtin'ов в `bpc-llvm`, чтобы `--release` работал
   для большего числа std-модулей.
3. При изменении диагностики синхронно обновлять `explain_*.rs`,
   `ACTIVE_CODES`, `AGENTS/ERROR_CODES.md` и таблицы диагностик.
4. Закрывать пункты roadmap и покрывать их тестами; не добавлять
   незавершённое в раздел реализованного.
