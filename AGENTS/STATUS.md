# Состояние проекта

Срез на 2026-12-21. Все числа — результат прогонов на указанной ревизии и
окружении; при изменении кода их нужно перепроверять, а не переписывать по
памяти.

## 1. Ревизия и окружение

```text
repo      : C:\B-Plus, ветка main
base      : 061feb7 (Optimize MIR/LLVM with CTFE, DSE, float vectors and verification fuzzing) на origin
состояние : не закоммичены scanner builtins, tiling, SSA-промоушен LLVM и tests/e2e/run.ps1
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
| `cargo test --workspace` | 577 тестов, 0 failed, doc-tests 0 |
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

Разбиение 577 тестов по крейтам:

```text
bpc-backend 40, bpc-bir 6, bpc-cli 60 (45 unit + build_command 1 +
lessons 1 + tooling 5 + differential 3 + differential_float_vectors 1 +
vector_copy 1 + field_diff 1 + stream_fusion 1 + select_inline 1),
bpc-diagnostics 13, bpc-hir 8, bpc-lexer 10, bpc-llvm 21, bpc-mir 49,
bpc-parser 68, bpc-proto 15, bpc-resolver 10, bpc-source 3, bpc-strict 177,
bpc-sys 12, bpc-typecheck 47, bpc-vm 38; сумма 577.
```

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

MIR-оптимизации (`crates/bpc-mir`): inline, свёртка констант,
алгебраические упрощения, DCE, copy/slot forwarding, LICM, BCE по
доказанным индексам, strength reduction степеней двойки, range-анализ,
Select/CMOV, Loop/Stream Fusion для counted-циклов `for i in S..E` с
независимыми телами, свёртка константных циклов (CTFE), DSE и loop tiling
(`opt_tiling.rs`: strip-mining канонических counted-циклов с телом ≥ 4
инструкций и memory/call-операцией, tile size 64, не более 8 циклов на
функцию; выполняется после `fold_constant_loops`). Деление на не-степенные
константы: `clang -O3` на LLVM-пути, `magic.rs` на нативном.

LLVM-эмиттер (`crates/bpc-llvm/src/emit_fn.rs`) выполняет SSA-промоушен
(Mem2Reg) для параметров, sret и vreg'ов с единственным определением во
входном блоке: `alloca`/`store`/`load` заменяются SSA-значениями
(`ssa_values`), что убирает лишние обращения к стеку до `clang -O3`.

Команды: `run`, `build`, `emit-llvm`, `check`, `strict`, `test`, `ir`,
`hir`, `bir`/`bpl`, `cfg`, `dom`, `loops`, `graph`, `fmt`, `fix`,
`explain`, `dll`, `hlsl`, `doctor`, `llms`, `init`, `mcp`, `--version`,
`--help`. Детали — [COMMANDS.md](COMMANDS.md).

## 4. Возможности языка и проверок

- Домены METAL/PLAN: `fn`, типы, структуры, `pipeline`/HLSL; `state`,
  `on`, `always`, `entry`, `exit`, `fire`.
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
  `llvm.x86.{avx2,ssse3}.pshuf.b` (снижается до `VPSHUFB`); векторные типы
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
   Часть builtin'ов (`str_concat` и др.) пока не поддержана LLVM-путём —
   для таких программ нужен `--backend native`.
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
   синхронны, в LLVM-рантайме нет thread-builtin'ов, нативный аллокатор не
   потокобезопасен). `shuffle_lut` реализован через `PSHUFB`/`VPSHUFB`,
   `scan_eq` — через `PMOVMSKB`/`VPMOVMSKB` + `icmp eq`; `VPGATHERDD`,
   `POPCNT`/`PDEP` и остальных сканерных builtin'ов нет. Stream Fusion ограничен counted-циклами
   `for i in S..E` с независимыми телами; `BitPlane<N>` поддержан для
   8/16/32/64/128/256 бит; `field` bounds использует свободный код `E0323`
   (`E0467` занят PLAN timeouts). Фиктивных бенчмарков для
   нереализованного нет.

## 7. Бенчмарки (эмпирические)

`benchmarks/RESULTS.md` — генерация 2026-12-21 08:43, B-Plus (`bpc-llvm`,
`clang -O3 -march=native`) против Rust (`rustc -O`), одинаковые алгоритмы,
7 измерений после прогрева, `min`/`median` в мс:

| Задача | B-Plus min | B-Plus median | Rust min | Rust median | B-Plus/Rust (min) | Память B-Plus/Rust |
|--------|--------|-----------|----------|-------------|---------------|----------------|
| `collatz` | 232.18 | 236.97 | 236.17 | 242.01 | 0.98 | 0.91 |
| `fib` | 5.71 | 6.16 | 5.84 | 6.47 | 0.98 | 0.91 |
| `field_stream` | 14.18 | 14.34 | 47.09 | 53.44 | 0.30 | 0.91 |
| `loop_sum` | 23.97 | 24.62 | 39.08 | 40.05 | 0.61 | 0.91 |
| `matmul` | 5.04 | 5.26 | 6.27 | 6.68 | 0.80 | 0.90 |
| `sieve` | 6.82 | 7.62 | 5.96 | 6.83 | 1.14 | 0.96 |
| `sort` | 10.47 | 11.68 | 9.95 | 10.64 | 1.05 | 0.91 |

Пик памяти B-Plus 3.17–3.39 MiB против 3.48–3.58 MiB у Rust.
`benchmarks/compare.ps1` собирает B-Plus через `bpc run --release`, печатает
выбранный backend и probe `llvm:`. В этом прогоне `sieve` и `sort` немного
медленнее Rust; предыдущий прогон той же серии давал для них 0.97x и 1.00x,
то есть разница в пределах шума/вариативности машины. Loop tiling не
затронул бенчмарки: в их MIR нет подходящих циклов (маркер `LogicalAnd` от
tiling отсутствует), новый результат отражает scanner/Mem2Reg/шум.

## 8. Ближайшие шаги

1. Держать `fmt`/`clippy`/`cargo test --workspace`/E2E зелёными после
   каждой правки.
2. Расширять поддержку builtin'ов в `bpc-llvm`, чтобы `--release` работал
   для большего числа std-модулей.
3. При изменении диагностики синхронно обновлять `explain_*.rs`,
   `ACTIVE_CODES`, `AGENTS/ERROR_CODES.md` и таблицы диагностик.
4. Закрывать пункты roadmap и покрывать их тестами; не добавлять
   незавершённое в раздел реализованного.
