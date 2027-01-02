# Состояние проекта

Срез на 2026-12-30. Все числа — результат прогонов на указанной ревизии и
окружении; при изменении кода их нужно перепроверять, а не переписывать по
памяти.

## 1. Ревизия и окружение

```text
repo      : C:\B-Plus, ветка main
base      : 0bd955f (Add neuro SIMD/tropical engine, unified verification, synthesis, and benchmark suite)
состояние : поверх 0bd955f в рабочем дереве: whole-program dataflow
            (константная специализация), data-oriented synthesis (SoA-раскладка
            слотов), гетерогенное планирование (CPU/SIMD/GPU-модель стоимости,
            NUMA-топология, BSP-планировщик), synth-мост equality saturation
            и свёртка пустых Goto; SIMD-векторы Simd<T,N>/TxN и SIMD builtins,
            GPU-путь PTX/SPIR-V/HLSL/nvcuda (bpc ptx/spirv/hlsl/gpu-bench),
            gpu_exec (std/neuro_7d.bplus), bpc-neuro GPU/WGSL (gpu_snn,
            gpu_brain, synapse_batch), оракулы и compiler_repair; плюс
            незавершённые правки парсера/хира (neuro_bits/neuro_soa) и
            strict-правил
компилятор: bpc 0.0.0.10, Rust workspace из 24 крейтов, edition 2024
тулчейн   : stable-x86_64-pc-windows-gnu
clang     : C:\tools\llvm-mingw\bin\clang.exe (23.1.8), в PATH не входит
```

Нативный путь не требует LLVM, libc, CRT или внешнего линкера. `clang`
нужен только LLVM-режиму (`--backend llvm`, `--release` на host-цели).
`unsafe` разрешён только в `bpc-sys`; остальные крейты —
`#![forbid(unsafe_code)]`. GPU-путь не требует CUDA Toolkit: PTX/SPIR-V/HLSL
генерируются собственными крейтами, `nvcuda` грузит драйвер динамически.

## 2. Проверки

| Проверка | Результат |
|----------|-----------|
| `cargo test --workspace` | 1187 тестов (листинг `-- --list`), 0 failed, doc-tests 0 |
| `cargo fmt --all -- --check` | без расхождений |
| `cargo clippy --workspace --all-targets -- -D warnings` | без предупреждений |
| E2E Windows | 82 passed, 0 failed (включая `tls`) |
| E2E Linux-цель | 79 passed, 0 failed; 3 Windows-only пропущены (`threads`, `atomics`, `thread_pool`) |
| `bpc doctor` | `llvm: available (C:\tools\llvm-mingw\bin\clang.exe)`, self-test ok |
| `bpc strict std/*.bplus` (`net`, `raw_net`, `packet`, `http`, `auth`, `tls`, `json`) | ok |
| Fuzz-корпус парсера/strict | 300 мутаций + 10 семян, без panic |
| Каталог диагностик | 187 активных кодов, равен `bpc explain` |
| Лимиты кода | `.rs` ≤ 300 строк, функции ≤ 100, без BOM, без `#[allow]` |
| Хвосты E2E | `target/e2e-tmp` пуст после прогона |

Тесты распределены по всем 24 крейтам (включая `bpc-vault`, `bpc-neuro`,
`bpc-synth`, `bpc-verify`, `bpc-lsp`, `bpc-services`, `bpc-mem-mcp`).
Точный список и число: `cargo +stable-x86_64-pc-windows-gnu test --workspace -- --list`
(1187 тестов).

Профили Cargo (`Cargo.toml`): `[profile.dev]` — `opt-level = 0`,
`debug = "line-tables-only"`, `codegen-units = 256`, `incremental = true`;
`[profile.test]` — `opt-level = 1`, `debug = "line-tables-only"`,
`codegen-units = 256`, `incremental = true`; `[profile.release]` —
`opt-level = 2`, `lto = "fat"`, `codegen-units = 64`, `incremental = true`,
`panic = "abort"`, `strip = "symbols"`. (Прежний замер сборки и
`matmul_large` относится к старому профилю `lto = "thin"`/`codegen-units = 16`
и при изменении профиля подлежит перепроверке.)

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
  → GPU: bpc-backend::{ptx,spirv} (PTX 8.8 / SPIR-V 1.5)
    или bpc-cli::hlsl (pipeline → HLSL)
    или bpc-neuro (WGSL для wgpu)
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
Четыре архитектурных механизма (`docs/FORMAL.md`, §8.8.3):
whole-program dataflow (`opt_whole_*.rs`) считает константы по программе и
специализирует вызовы `f(cᵢ)` в клоны `f__spec_*` (бюджеты 32 варианта/512
функций; `opt_whole_apply.rs` переписывает сайты, мёртвые `FuncAddr` удаляет
DCE); data-oriented synthesis (`opt_soa_*.rs` через `optimize_soa_layout`)
упаковывает поля индексированного слота в раскладку SoA
`base + index*field.size + field.array_offset` при доказанном нулевом
прологе, едином масштабе и отсутствии escape; гетерогенное планирование
(`opt_hetero*.rs`, `bpc-sys/src/topology.rs`, `bpc-backend/src/bsp_runtime.rs`)
считает стоимость CPU/SIMD/GPU-профилей, делит работу на NUMA-чанки и
BSP-фазы, `BspScheduler::with_workers` принимает запланированное число
воркеров; synth-мост (`opt_synth_*.rs`) переписывает срезы выражений через
`bpc-synth`, только если строго падает цена. `opt_cfg_thread::simplify_gotos`
сворачивает цепочки пустых `Goto`/равные ветви `Branch` и обновляет
`entry`; `opt_inline` корректно встраивает при ненулевом `entry`, а
`opt_closed_form` понимает `ShiftLeft` как умножение на степень двойки.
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
`explain`, `dll`, `hlsl`, `ptx`, `spirv`, `gpu-bench`, `verify`, `doctor`,
`llms`, `init`, `mcp`, `--version`, `--help`. Детали — [COMMANDS.md](COMMANDS.md).

## 4. Возможности языка и проверок

- Домены METAL/PLAN: `fn`, типы, структуры, `#[gpu]` (PTX/SPIR-V) и
  `pipeline`/HLSL, `state`, `on`, `always`, `entry`, `exit`, `fire`.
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
- Векторы `Simd<T,N>`/`TxN` (`T ∈ {i8,u8,i16,u16,i32,u32,i64,u64,f32,f64}`,
  `1 ≤ N ≤ 64`, `N · sizeof(T) ≤ 256` байт), `Bytes<N>` и `BitPlane<N>`
  (`N/8 ∈ {1,2,4,8,16,32}`). Целочисленные векторы: `+ - & | ^ ~ == !=`;
  float-векторы: `+ - * / == !=`; упорядочивающие `<= < >= >` возвращают
  `bool`. SIMD builtin'ы: `simd_max`, `simd_cmpeq`, `simd_movemask`
  (`-> i64`), `simd_reduce_max` (скаляр элемента); ошибки `E0302`,
  `E0303`, `E0305`, `E0306`, `E0329`. 16-байтовые операции — SSE2,
  32-байтовые — AVX2 при CPUID/XGETBV или 2×SSE2, остальные — скалярный
  лейн-путь.
- SIMD-поиск и контрольные суммы (`mem_find_pattern`, `mem_find_byte`,
  `mem_checksum32`, `find_header_end`, `internet_checksum`, `crc32c`,
  `monotonic_ms`) с runtime CPUID/XGETBV-dispatch AVX2/SSE2/SSE4.2/scalar
  (`VPTEST`, `vzeroupper`; `bpc-sys::simd`, полином CRC32C `0x82F6_3B78`);
  сканерные builtin'ы `scan_eq` (маска совпадений `u32`) и `shuffle_lut`
  (перестановка байт по таблице) для `[16]u8`/`[32]u8` и
  `BitPlane<128>`/`BitPlane<256>`: VM/native используют
  `PMOVMSKB`/`VPMOVMSKB` и `PSHUFB`/`VPSHUFB`, LLVM — векторный `icmp eq` +
  `bitcast`/`zext` и `llvm.x86.{avx2,ssse3}.pshuf.b` (снижается до
  `VPSHUFB`); прямой вызов `.scan_eq()`/`.shuffle_lut()` на
  `u8x16`/`u8x32` без промежуточных приведений проверен дифференциальным
  тестом; срезы `[]u8` пока не поддержаны. Обычные структуры (без
  `#[repr(C)]`, `#[packed]`, явных `@ offset`, `#[align]` и `Bytes<N>`)
  раскладываются по размеру полей от больших к меньшим в `LayoutEngine`;
  логические индексы полей в HIR/MIR не меняются.
- GPU builtin'ы (`gpu_global_id`, `gpu_thread_x/y/z`, `gpu_block_*`,
  `gpu_grid_dim_*`, `gpu_shared_base`, `gpu_clock`, `gpu_barrier`,
  `gpu_sqrt/rsqrt/exp2/log2/sin/cos/tanh/rcp/floor/abs/min/max/fma`,
  `gpu_popc`, `gpu_dp4a`, `gpu_atomic_add_i64/f32`, `gpu_atomic_cas_i64`,
  `parallel_batch`); GPU-структуры: `#[repr(C)]` обязателен, `#[packed]` —
  `E0325`, `#[align]`/несовпадение natural/HLSL/размер не кратен 16 —
  `E0327`; big-endian поля запрещены. PTX 8.8 / `sm_120` по умолчанию,
  SPIR-V 1.5 / `LocalSize [64,1,1]`, HLSL из `pipeline`.
- CMOV для простых select; `~>` (`lhs ~> f(args)` → `f(lhs, args)`, только
  синтаксический сахар парсера `parser/pipe.rs`); `asm!` и
  привилегированные интринсики; типизированный MMIO (`std/mmio.bplus`);
  freestanding `x86_64-none`.
- `std/`: `iter`, `string`, `vec`, `arena`, `sync`, `mmio`, `crypto`
  (SHA-256, HMAC, base64, ChaCha20-Poly1305, X25519), `json`, `http`,
  `redis`, `pg`, `auth`, `tls`, `net`, `raw_net`, `packet`.
- `dll_open`/`dll_sym`/`c_call` запрещены (`E0450`).

## 5. Диагностика и документация

- `bpc explain` содержит 187 кодов `E0001`…`E0702`. Выведены из активного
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
3. **Импорты PE.** `kernel32.dll` (38), `kernelbase.dll` (3), `ws2_32.dll`
   (19); всего 60 слотов, `DESCRIPTOR_SIZE=80`, `IAT_SIZE=480`.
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
   аппаратный SLP-векторный кодогенератор не заявляется). Позже добавлены
   ограниченные проходы: 7-осевая модель и каскад 3D→5D→7D с шириной SIMD из
   runtime-детекта (AVX-512F/AVX2/AVX/SSE2), потоками из `available_parallelism`,
   остальными параметрами CPU по умолчанию и локальным поиском вместо
   симплекса/градиента, wavefront-skew только для 2D-гнёзд, multi-versioning
   с развёрткой главного цикла и исходным хвостом, contraction временных
   массивов без алиасов, Gosper-формулы только для распознанных
   геометрических/аффинных рекуррент с guard-откатом. Квалификаторы:
   `Aligned<N, T>` реально задаёт `align` поля структуры, `MirSlot.align`
   локального буфера и агрегатного параметра (LLVM получает `alloca align`; нативный фрейм гарантирует
   только 16-байтовую базу); `Idx`/`Index` отображаются в целые; `Own`/`Unique`
   доносятся до `MirSlot`/`MirVReg` и переиспользуют мёртвые неэкранирующие слоты
   одного блока in-place (с проверкой размера и выравнивания); `Disjoint`
   учитывается в `opt_qualifier_facts`, `opt_contraction` и полиэдральном
   анализе зависимостей, но не в `opt_bce` (там только диапазоны, alias-проверок
   нет). `opt_if_convert` конвертирует чистые `if/else` внутри циклов в `Select`
   (стоимость/дисбаланс до 16 инструкций), `opt_parity` заменяет
   `x % 2^k == 0`/`!= 0` на `x & (2^k-1)`. `HwModel::detect()` читает размеры
   L1d/L2/L3 через CPUID (AMD extended leaves / Intel leaf 4) с fallback;
   `std/arena.bplus` объединяет stamps и links в один массив `meta` (8 байт на
   слот вместо 16). Физическая SoA-раскладка реализована ограниченным
   MIR-проходом (`opt_soa_*.rs`): единый масштаб индекса, скалярные поля,
   `count ≥ 2`, доказанный нулевой пролог в одном доминирующем блоке и
   неэкранирующий слот; `Soa<T,N>`/`SoA` как языковой колоночный тип и
   bit-packing остаются не реализованными. Гетерогенный план — модель
   стоимости и разбиение работы (CPU/SIMD/GPU-профили, `BPC_GPU_LANES`);
   физический кодоген для явных `Simd<T,N>` (SSE2/AVX2), PTX/SPIR-V/HLSL и
   `nvcuda`/`gpu_exec`, а также `bpc-neuro` (`wgpu`/WGSL) реализованы
   отдельно (см. [../docs/RUNTIME.md](../docs/RUNTIME.md) §8 и
   [../docs/NEURO.md](../docs/NEURO.md)). Также не реализованы: полноценные
   линейные in-place типы, арена-индексные операции, полный
   Gosper/Zeilberger, автоматический SLP-векторный кодогенератор,
   отдельные типовые слои `Semiring`/`Dual<T>`/Einsum/effect
   rows/defunctionalization/session types/общий NTT/FFT для `N > 64`
   (`opt_conv_fft*` — только фиксированная 4-точечная свёртка), отдельный
   AVX2/AVX-512F aligned SLP-кодоген (векторные загрузки/записи остаются
   `align 16`), октагональный домен в `opt_slot_range`. Также не реализованы:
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
   вызовов `mem_read_i64`/`mem_write_i64` в теле. Бенчмарков 34 пары: `regex_dfa`, `raytrace_bvh`, `sobel_blur_simd`, `astar_grid`,
   `sha256_blocks`, `mpmc_pipeline`, `branch_heavy`, `branchless_filter`,
   `byte_scan`, `const_modulo`, `mixed_pipeline`, `sum_xorshift`,
   `xorshift_chain`; `base64_avx2` не выражается текущими векторными
   операциями B-Plus и заменён на
   `sha256_blocks`. `collatz` остаётся около 1.0x (ctz-батчинг не
   реализован). Фиктивных бенчмарков и непроверенных ускорений нет.

- `benchmarks/RESULTS.md` обновлён; release-компилятор
  (`cargo build -p bpc-cli --release`) собирает `examples/tls.bplus`
  (`--backend llvm`) и печатает эталон за ~12 с; debug-компилятор ~20 с.
  Ограничения тяжёлых MIR-проходов: polyhedral bailout при >2048 инструкций
  или >256 обращений к памяти, core/ANF/superopt/egraph/string-free
  пропускают функции >300–800 инструкций; inline не встраивает callee >150
  инструкций; SSA отключается при >96 блоков или >16384 блок·vreg.

8. **GPU и нейро-оракулы.** PTX-генератор выдаёт `.version 8.8` и
   `.target sm_120` (флаг `--sm`), SPIR-V-генератор — версию 1.5,
   `Shader`/`GLCompute`/`LocalSize` (по умолчанию `[64,1,1]`, флаг
   `--local-size`), HLSL-генератор — `Texture2D`/`RWTexture2D`/`StructuredBuffer`
   из `pipeline`; GPU-раскладка проверяется (`E0325`/`E0327`). `bpc gpu-bench`
   и `gpu_exec` (ядра `std/neuro_7d.bplus`) используют динамический
   `nvcuda`; при отсутствии драйвера/устройства или несовпадении контрольной
   суммы предусмотрен детерминированный откат (`unavailable`/`cpu-parallel`).
   `bpc-neuro` — сеть **Anastasia** (1.07 млрд параметров,
   `NEURAL_ENTITY_NAME`; дневник [../docs/ANASTASIA.md](../docs/ANASTASIA.md),
   внесена в 7D-память) — использует `wgpu`/WGSL (`gpu_snn`, `gpu_brain`)
   с CPU-эталоном;
   оракулы (`verify_pool`, `iron_oracle`, `verify_rust_oracle`,
   `verify_bplus_oracle`, `verify_rust_quality`, `compiler_repair`) проверяют
   кандидатов до записи. В `typed_synth.rs` намеренно нет шаблонных решений;
   `tests/hard_v2.rs` содержит 6 процедурных fuzz-задач, `tests/hard_benchmark.rs`
   — 8 задач `pass@1`/`pass@8`. Детали — [../docs/NEURO.md](../docs/NEURO.md).

## 7. Бенчмарки (эмпирические)

`benchmarks/RESULTS.md` — генерация 2027-01-02 15:18, B-Plus (`bpc-llvm`,
`clang -O3 -march=native`) против Rust (`rustc -C opt-level=3
-C target-cpu=native`), одинаковые алгоритмы, 2 прогрева + 5 измерений,
`min`/`median` в мс, 34 задачи, расхождений контрольных сумм нет; полная
таблица с пиком RSS и условиями — в [docs/BENCHMARKS.md](../docs/BENCHMARKS.md):

| Задача | B-Plus min | B-Plus median | Rust min | Rust median | B-Plus/Rust (min) | Память B-Plus/Rust |
|--------|--------|-----------|----------|-------------|---------------|----------------|
| `arena_tree` | 21.39 | 22.31 | 22.75 | 23.43 | 0.94 | 0.95 |
| `astar_grid` | 142.04 | 143.39 | 127.39 | 129.96 | 1.12 | 0.75 |
| `branch_heavy` | 1,417.80 | 1,552.66 | 1,437.52 | 1,521.85 | 0.99 | 0.70 |
| `branchless_filter` | 558.84 | 597.05 | 565.60 | 590.83 | 0.99 | 0.70 |
| `byte_scan` | 33.70 | 34.90 | 37.89 | 37.95 | 0.89 | 0.78 |
| `chacha20` | 64.94 | 65.37 | 96.88 | 97.62 | 0.67 | 0.70 |
| `collatz` | 156.41 | 167.51 | 161.04 | 164.28 | 0.97 | 0.70 |
| `const_modulo` | 137.54 | 143.55 | 302.49 | 310.18 | 0.45 | 0.70 |
| `conv2d_stencil` | 32.31 | 33.95 | 34.68 | 35.12 | 0.93 | 0.73 |
| `fib` | 3.60 | 3.63 | 5.86 | 6.15 | 0.61 | 0.70 |
| `field_stream` | 133.78 | 136.51 | 38.30 | 39.07 | 3.49 | 0.70 |
| `hash_probe` | 62.61 | 62.86 | 69.84 | 72.40 | 0.90 | 0.91 |
| `http_json_serde` | 40.49 | 41.86 | 44.18 | 44.56 | 0.92 | 0.71 |
| `json_scan` | 99.66 | 105.46 | 61.55 | 63.53 | 1.62 | 0.70 |
| `loop_sum` | 24.56 | 25.45 | 43.03 | 43.51 | 0.57 | 0.70 |
| `lz_compress` | 71.18 | 74.92 | 102.18 | 105.79 | 0.70 | 0.88 |
| `matmul` | 3.66 | 3.88 | 5.82 | 5.88 | 0.63 | 0.71 |
| `matmul_large` | 396.37 | 398.66 | 398.81 | 407.28 | 0.99 | 0.90 |
| `mixed_pipeline` | 325.78 | 333.25 | 303.32 | 306.21 | 1.07 | 0.70 |
| `mpmc_pipeline` | 3.75 | 4.26 | 6.34 | 6.65 | 0.59 | 0.70 |
| `nbody` | 4.02 | 4.83 | 6.46 | 7.06 | 0.62 | 0.71 |
| `neuro_tokens` | 139.44 | 141.19 | 21.29 | 22.41 | 6.55 | 0.90 |
| `parallel_reduce` | 19.39 | 19.87 | 21.41 | 21.52 | 0.91 | 0.70 |
| `raytrace_bvh` | 132.44 | 136.53 | 134.72 | 136.64 | 0.98 | 0.78 |
| `regex_dfa` | 50.99 | 54.67 | 83.73 | 84.55 | 0.61 | 0.92 |
| `sha256_blocks` | 47.78 | 49.08 | 34.02 | 34.38 | 1.40 | 0.70 |
| `sieve` | 3.90 | 4.06 | 5.41 | 6.53 | 0.72 | 0.80 |
| `simd_hashmap` | 171.19 | 180.24 | 308.71 | 314.80 | 0.55 | 0.93 |
| `sobel_blur_simd` | 15.62 | 16.21 | 18.50 | 19.59 | 0.84 | 0.94 |
| `sort` | 7.05 | 7.21 | 9.60 | 9.73 | 0.73 | 0.71 |
| `sum_xorshift` | 517.58 | 520.04 | 526.34 | 547.48 | 0.98 | 0.70 |
| `varint_decode` | 5.25 | 5.37 | 7.30 | 7.76 | 0.72 | 0.85 |
| `work_stealing_queue` | 119.73 | 122.47 | 145.70 | 145.86 | 0.82 | 0.70 |
| `xorshift_chain` | 400.38 | 434.98 | 449.74 | 470.97 | 0.89 | 0.70 |

`benchmarks/RESULTS.md` также содержит latency/throughput-таблицу
(`ns/unit`, `MB/s` по median и метаданным workload) и таблицу метаданных
(`Unit`, `Units`, `Bytes`); пик RSS — максимум working set за измеренные
прогоны. Быстрее Rust 28 задач из 34; медленнее на 6: `neuro_tokens` 6.55x,
`field_stream` 3.49x, `json_scan` 1.62x, `sha256_blocks` 1.40x,
`astar_grid` 1.12x, `mixed_pipeline` 1.07x. Пик памяти B-Plus ниже Rust
на всех 34 задачах (0.70–0.95x). Все пары переведены на честный паритет:
одинаковые алгоритмы, размеры входа, итерации и доступ к памяти; 16
буферных пар — ровно 1 аллокация и 0 релокаций на сторону, 18 compute-only
пар — 0 аллокаций; единые байтовые арены/стековый layout (`arena_tree`,
`neuro_tokens`, `sobel_blur_simd`, `regex_dfa`, `simd_hashmap`,
`lz_compress`, `http_json_serde`, `raytrace_bvh`, `astar_grid`, `matmul*`).
`mpmc_pipeline`, `parallel_reduce`, `work_stealing_queue` — однопоточные
последовательные версии без thread/String-асимметрии; `mixed_pipeline`
печатает три контрольных значения (`1193249301`, `650648`, `458357`).
GPU-строка `neuro_tokens` — unavailable (checksum mismatch `90239850`
против `4097375674`), CPU-пара совпадает. Независимый набор
`benchmarks/fair_bench.rs` (15 std-only тестов, argv, `black_box`, один
арена-буфер 16 MiB) описан в [docs/BENCHMARKS.md](../docs/BENCHMARKS.md).
Отношение — по min, `ns/unit` и `MB/s` — по median.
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
