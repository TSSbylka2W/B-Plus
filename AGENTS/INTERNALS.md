# Внутреннее устройство компилятора

Карта исходников и инварианты проходов от `.bplus` до PE/ELF/LLVM IR.
Формальные определения и доказательства — в
[../docs/FORMAL.md](../docs/FORMAL.md).

## 1. Граф зависимостей крейтов

```text
bpc-diagnostics ◀── source, lexer, parser, resolver, typecheck, strict,
                    hir, bir, mir, backend, llvm, cli
bpc-source ─▶ bpc-lexer ─▶ bpc-parser
bpc-parser ─▶ bpc-resolver ─▶ bpc-typecheck ─▶ bpc-strict ─▶ bpc-hir
bpc-hir ─▶ bpc-bir ─▶ bpc-mir ─▶ bpc-backend
bpc-mir ─▶ bpc-llvm
bpc-cli ─▶ {все перечисленные}
bpc-sys, bpc-proto, bpc-vm — независимые библиотеки
```

Граф ацикличен. Ядро компилятора не использует внешних крейтов;
`bpc-neuro` (и транзитивно `bpc-cli`) подключает `wgpu`/`pollster` для
WebGPU/WGSL (`gpu_snn`, `gpu_brain`), остальные крейты — только `std`.

## 2. Frontend

### 2.1. Загрузка модулей

`bpc-parser::load_program(source, file)` (`module_loader.rs`) строит
множество файлов `Files`:

```text
load(f) = { canon(f) } ∪ ⋃ { load(g) | import g ∈ ast(f), canon(g) ∉ seen }
```

Файлы дедуплицируются по каноническому пути; цикл `g ∈ closure(f)`
обрывается сравнением с `seen`. Спаны импортированных файлов сдвигаются в
непересекающиеся интервалы (`span_shift.rs`), поэтому

```text
file₁ ≠ file₂ ⇒ span_range(file₁) ∩ span_range(file₂) = ∅
```

Ошибки парсинга и загрузки накапливаются в `Vec<Diagnostic>`.

### 2.2. Преобразования AST

После `parser_entry::parse_program` выполняются десугаринги; каждый —
частичная функция `AST ⇀ AST` с сохранением семантики:

| Файл/каталог | Преобразование |
|--------------|----------------|
| `closures/` | замыкания → функции + среда; `move`-захват без кучи |
| `mono*.rs` | мономорфизация `fn`/`struct`/`enum` по типам и `const`-параметрам |
| `derive/` | генерация `Clone`, `Eq`, `Debug` для `struct`/`enum` |
| `comptime*.rs` | вычисление `comptime`-выражений |
| `traits/` | проверка/десугаринг трейтов и inline-ограничений |
| `try_*.rs` | `?` → `match` по `Result`/`Option` |
| `defer.rs` | `defer { s }` → вызов в конце области (включая ранние выходы) |
| `raii*.rs` | вставка очистки владеющих ресурсов |

`load_program_with_tests` дополнительно возвращает `test`-блоки;
`load_program` их отбрасывает (они нужны только `bpc test`).

### 2.3. Семантические проходы

- `bpc-resolver::resolve_program(&program, file) → Resolution`.
  Строит области `ScopeId`, определения `Def`/`DefId`, разрешает импорты.
- `bpc-typecheck::check_program(&program, &resolution, file) → CheckedProgram`.
  Отвечает за: вывод и проверку типов; вызовы; `match`; borrow checker
  (`borrow.rs`, `borrow_lifetime.rs`, `borrow_path.rs`, `borrow_scan.rs`,
  коды `E0333`/`E0334`); `view struct` (`view.rs`); раскладку
  (`layout.rs`, `layout/attrs.rs`, `layout/builder.rs`, `layout/gpu.rs` —
  natural/HLSL-раскладка GPU-структур, `E0325`/`E0327`); SIMD-операции и
  builtin'ы (`checker/ops.rs`, `checker/builtins_simd.rs`: `simd_max`,
  `simd_cmpeq`, `simd_movemask`, `simd_reduce_max`, `E0302`/`E0305`/
  `E0306`/`E0329`); GPU builtin'ы и `parallel_batch`
  (`checker/gpu_builtins.rs`); const-eval (`const_eval.rs`); `try`.
  Типы `Simd<T,N>`/`TxN` проверяются в `bpc-resolver`/`parser::mono_names`:
  `1 ≤ N ≤ 64`, `N · sizeof(T) ≤ 256` байт; `Bytes<N>`, `BitPlane<N>`
  (`N/8 ∈ {1,2,4,8,16,32}`).
- `bpc-strict::check_strict_with_analysis(&program, &resolution, &checked, file)`
  возвращает `StrictAnalysis` с множеством доказанных индексов
  `proven_indices()`. `check_strict` — вариант без анализа для `bpc strict`.

Все проходы возвращают `Result<T, Vec<Diagnostic>>`. Диагностики
сортируются по `(file ?? "", span.start ?? 0, id)`; печать отсутствует.

## 3. IR

### 3.1. HIR

`bpc_hir::lower_program_with_proven_indices(parsed, resolution, checked,
file, analysis.proven_indices())` строит `HirProgram`: типизированные
функции, локали, структуры, enum'ы, состояния/переходы/`fire`, а также
`HirPipeline` (ресурсы и проходы для HLSL). `lower_program` — вариант без
доказанных индексов.

### 3.2. BIR

`bpc_bir::lower_program(&hir, file)` строит базовые блоки, регистры,
инструкции, терминаторы и PLAN-машину. `bpc_bir::verify_program`
проверяет корректность IR; в CLI не вызывается.

### 3.3. MIR

`bpc_mir::lower_program(&hir, &bir, file)` даёт `MirProgram`: функции,
виртуальные регистры, слоты, глобалы, терминаторы. Затем:

```text
optimize_program : MIR → MIR
verify_program   : MIR ⇀ {ok} ∪ {E0701, E0702}
```

Оптимизации (`opt*.rs`): inline, свёртка констант, алгебраические
упрощения, DCE, copy/slot forwarding, LICM, BCE по доказанным индексам и
диапазонам, strength reduction степеней двойки, range-анализ, общий
if-conversion коротких ромбов в Select (многозаписные ветви и условные обмены;
память/вызовы не спекулируются), Loop/Stream Fusion для counted-циклов
`for i in S..E` с независимыми телами. Whole-program dataflow (`opt_whole_*.rs`)
считает константы и специализирует вызовы в клоны `f__spec_*`;
data-oriented synthesis (`opt_soa_*.rs`) перекладывает индексированные слоты в
SoA при доказанном нулевом прологе; `opt_hetero*.rs` строит
CPU/SIMD/GPU-план с NUMA-чанками и BSP-фазами по `bpc_sys::detect_topology()`;
`opt_synth_*.rs` переписывает срезы выражений через `bpc-synth` при строгом
снижении цены; `opt_cfg_thread::simplify_gotos` сворачивает пустые `Goto`.
Для GPU-целей (`ptx/`, `spirv/`) перед кодогенерацией дополнительно идут
`gpu_fma.rs` (слияние `a*b+c` в `fma`) и `gpu_inline.rs`/`gpu_inline_remap.rs`
(инлайн пользовательских вызовов в ядро, `MAX_ROUNDS = 2048`,
`MAX_VREGS = 262_144`). MIR хранит векторные операции (`VectorBinary`,
`VectorSimd`, `VectorSimdKind::{Max, SaturatingAdd, SaturatingSubtract,
GaloisAdd, GaloisSubtract, Cmpeq, Movemask, ReduceMax}`). Не-степенные
делители на LLVM-пути оптимизирует `clang -O3`, на нативном — `magic.rs`.

`verify_program` проверяет структуру: `entry` и цели переходов в границах
`blocks`, все `vreg` в границах `vregs`, слоты в границах `slots`, наличие
терминатора у каждого блока. Он не проверяет типы и семантику инструкций.
Подробности — `crates/bpc-mir/src/verify.rs`.

Дампы: `bpc hir` — HIR, `bpc bir`/`bpc bpl` — BIR, `bpc ir` — MIR,
`bpc cfg`/`dom`/`loops` — графы MIR (`bpc-cli/src/graph.rs`).

## 4. Нативный бэкенд (`bpc-backend`)

Вход — `MirProgram`. Кодоген пишет байты x64 самостоятельно; внешний
ассемблер не используется.

| Файл/каталог | Назначение |
|--------------|------------|
| `codegen.rs`, `codegen_pe.rs`, `codegen_dll.rs`, `codegen_free.rs` | сборка функций под PE/ELF/DLL/freestanding |
| `emit*.rs` | понижение MIR-инструкций и терминаторов в x64 |
| `emit_vector*.rs`, `emit_vector_simd*.rs` | векторные операции `VectorOp`, SIMD builtin'ы (`simd_max`, `simd_cmpeq`, `simd_movemask`, `simd_reduce_max`), насыщение и скаляризация |
| `simd_runtime.rs`, `cpu_features.rs` | SSE2-поиск конца заголовка (`find_header_end`), CPUID+XGETBV-детект AVX2/SSE4.2 |
| `perf_find.rs`, `perf_find_byte.rs`, `perf_checksum.rs`, `perf_runtime.rs` | runtime-диспетчеризация AVX2/SSE2/scalar: `mem_find_pattern`, `mem_find_byte`, `mem_checksum32`, `monotonic_ms`/`pin_current_thread` |
| `gpu_fma.rs`, `gpu_inline.rs`, `gpu_inline_remap.rs` | FMA-план и инлайн `#[gpu]`-функций для PTX/SPIR-V |
| `ptx/`, `spirv/` | PTX- и SPIR-V-генераторы (`#[gpu]`: `uni_warp`, `vec_simd`, `subgroup`, `opcodes`, `validate`) |
| `metal_transport.rs` | UDP-кадр `MetalFrame { plane: BitPlane256 }` (`FRAME_BYTES = 32`) |
| `regalloc*.rs` | распределение регистров |
| `x64/` | ассемблер-эмиттер (ALU, память, SSE, AVX2, векторы, привилегированные инструкции) |
| `layout.rs`, `magic.rs` | раскладка данных, деление на константы |
| `pe.rs`, `elf.rs` | заголовки и таблицы образов |
| `imports.rs`, `exports.rs` | импорт/экспорт |
| `runtime.rs`, `*_runtime.rs` | встроенные функции: печать, память, строки, файлы, сеть, stdin, атомики, потоки, assert; `bsp_runtime.rs` — BSP-планировщик с `with_workers` и барьерами |
| `bpc-sys/src/topology.rs` | `Topology`/`detect_topology()`: NUMA-узлы и процессоры через ОС, fallback `single(available)` |
| `bpc-sys/src/simd.rs`, `nvcuda*.rs` | `CpuFeatures`/`internet_checksum`/`crc32c`; динамическая загрузка CUDA Driver API (`nvcuda.dll`/`libcuda.so`, `NvCuda`, `CudaModule`, `DeviceBuffer`) |

### ABI

| Цель | Соглашение | Целочисленные параметры |
|------|------------|-------------------------|
| Windows (PE/DLL) | Win64 | `rcx`, `rdx`, `r8`, `r9`, далее стек + shadow space |
| Linux (ELF) | SysV | `rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9`, далее стек |

### PE32+

- Один раздел `.text` (RVA `0x1000`), file alignment `0x200`, section
  alignment `0x1000`, headers `0x200`, база `0x140000000`, PE32+ x64,
  консольная подсистема (3), `DYNAMIC_BASE` выключен, релокаций нет.
- Импорт: `kernel32.dll` (38 функций), `kernelbase.dll` (3 функции:
  `WaitOnAddress`, `WakeByAddressSingle`, `WakeByAddressAll`) и
  `ws2_32.dll` (19 функций) через IAT; всего 60 слотов, `DESCRIPTOR_SIZE = 80`,
  `IAT_SIZE = 480` (`crates/bpc-backend/src/imports.rs`).
- Точка входа exe: выравнивание стека, `SetConsoleOutputCP(65001)`,
  `WSAStartup(0x0202)`, вызов `__bpc_main` или `main`, затем
  `ExitProcess(0)`.
- DLL: characteristics `0x2022` (exe `0x0022`), stub `DllMain` возвращает
  1, экспорты — `export fn` плюс `-exports`/`--exports`, имя модуля — имя
  выходного файла.

### ELF64

- Статический `ET_EXEC`, x86-64, ровно один `PT_LOAD` с `p_flags = R|W|X`
  (`7`), `p_offset = 0x100`, `p_vaddr = p_paddr = 0x400000`,
  `p_align = 0x1000`.
- Заголовок: ELF64 header 64 байта + один program header 56 байт = 120
  байт; код начинается с offset `0x100`.
- Нет `PT_INTERP`, libc, CRT и динамического линкера; рантайм использует
  raw syscall'ы. Точка входа = `base + 0x100 + entry_offset`; стартер
  вызывает `__bpc_main`/`main` и выполняет `exit(60)`.
- На Linux-хосте `bpc run` создаёт временный файл, выставляет `0o755`,
  запускает и удаляет его.

### Сборка образов CLI

`bpc-cli/src/native.rs`:

```text
image(mir, target) : MIR × Target → Img     (compile_pe | compile_elf)
write_image(img, path) : Img × Path → Result
run_image(img) : Img → ExitCode              (только host-цель)
```

Для не-host цели `run` не запускает образ: при `-o` файл пишется, затем
возвращается ошибка `cannot run <Target> image on this host` (код 1); без
`-o` файл не пишется.

## 5. LLVM-путь (`bpc-llvm`)

`bpc_llvm::emit(&mir)` строит LLVM IR для host-триплета
(`x86_64-pc-windows-gnu` или `x86_64-unknown-linux-gnu`):

- `signatures.rs` — сигнатуры и атрибуты параметров/возврата/функций,
  анализ address-taken builtin'ов;
- `fast_functions.rs` — `fastcc` для внутренних функций, не взятых как
  значение;
- `analysis_origin.rs` — происхождение указателей слотов, `&mut`-параметров,
  `sret` и свежих `mem_alloc`/`mem_alloc_zeroed` (через `Copy`/`Offset`/`Index`/
  `Select`/address-preserving `Cast`); shared `&T` помечаются как способные
  алиасить; используется для `!alias.scope`/`!noalias`;
- `emit_proof.rs` — `@llvm.assume` для доказанных интервалов;
  `emit_fn.rs`/`runtime_alloc.rs`/`emit_targets.rs` — `align 16` для стековых
  слотов ≥ 32 байт и результатов `mem_alloc`/`mem_alloc_zeroed`
  (`malloc`/`calloc`/`free`), без принудительного `align 64`;
- `emit_bounds.rs` — проверки границ, кроме доказанных;
- `emit_division.rs` — деление с проверками нуля и переполнения;
- `runtime.rs`, `runtime_alloc.rs` — `fastcc`-обёртки `@bpc_rt_*` с
  `nounwind willreturn` и `"target-features"="+avx2,+bmi2,+popcnt,+aes"`;
  для address-taken builtin'ов соглашение остаётся default;
- `emit_with_triple` задаёт триплет явно.

Драйвер (`driver.rs`):

```text
clang_program : () ⇀ Path
clang_program = первый из BPC_CLANG, PATH, стандартных каталогов,
                для которого clang --version завершился успешно

compile_ir(ll, out) = clang -O3 -march=native -x ir <ll> -o <out>
```

При отсутствии `clang`:

```text
error = "LLVM backend requires `clang`, but it was not found on PATH
         or in standard locations; set BPC_CLANG"
```

`bpc-cli/src/compile.rs` (через `args_compile.rs`) обслуживает `run` и
`build`: debug всегда native; `--release` без `--backend` выбирает LLVM
для host-цели при доступном `clang`, иначе native; `--backend native` —
ручной выбор; `--backend llvm` для не-host/freestanding отклоняется.
`bpc-cli/src/hybrid.rs` реализует `emit-llvm`, `run_llvm`, `build_llvm`.
`bpc build --release` пишет образ прямо в выходной файл.

## 6. Сервисные модули CLI

| Файл | Задача |
|------|--------|
| `args.rs`, `args_compile.rs`, `args_extra.rs`, `args_free.rs` | разбор команд и флагов |
| `commands.rs`, `compile.rs` | диспетчер команд, выбор бэкенда, запись/запуск |
| `pipeline.rs` | конвейер до MIR |
| `render.rs`, `diag_log.rs` | вывод диагностик, `BPC_DIAG_LOG` |
| `fixer.rs` | только `safe`-правки frontend-диагностик, до 8 раундов |
| `formatter.rs` | форматирование по токенам/парсеру, `-w` |
| `tester.rs` | синтетический `main` для `test`-блоков, запуск на host |
| `hlsl.rs`, `hlsl_gpu.rs`, `hlsl_util.rs` | генерация HLSL из `HirPipeline` (`Texture2D`/`RWTexture2D`, `StructuredBuffer`, `[numthreads]`, `tN`/`uN`) |
| `gpu_cmd.rs` (+ `gpu_cmd/`), `gpu_exec.rs` (+ `gpu_exec/`) | `bpc ptx`/`spirv`/`gpu-bench`; запуск батчей `std/neuro_7d.bplus` через `nvcuda` с откатом на `cpu-parallel` |
| `neuro_cmd.rs`, `args_neuro.rs`, `neuro_train.rs`, `neuro_agent.rs`, `neuro_code_agent*.rs` | команды `bpc neuro *` (обучение, агент, сервер), `run_synapse_batch` |
| `explain*.rs`, `explain_tests.rs` | каталог кодов и `bpc explain` |
| `hybrid.rs` | `emit-llvm`, `run_llvm`, `build_llvm` |
| `doctor.rs` | сборка PE и ELF из встроенного примера, строка `llvm:` |
| `graph*.rs` | CFG/dominators/loops, Mermaid/HTML/SVG, PLAN/pipeline |
| `llms.rs`, `init.rs`, `mcp*.rs` | встроенный гайд, стартовый проект, MCP-сервер |

## 7. Инварианты

1. Все проходы до бэкенда работают с байтовыми спанами и не печатают
   ошибки; текст формируется рендером.
2. `Diagnostic::validate`: `span` у не-`internal`; `help` или `fix` у
   `error`; `trace_id` без `fixes` у `internal`.
3. MIR проходит `verify_program` до кодогенерации; BIR-верификатор в CLI
   не вызывается.
4. Каталог `bpc explain` и `ACTIVE_CODES` совпадают (187 кодов);
   `AGENTS/ERROR_CODES.md` и таблицы диагностик синхронизированы.
5. Нативный путь не вызывает внешних процессов; исключение — явный
   LLVM-режим с `clang`.
6. `bpc fix` применяет только `safe`-правки; `bpc fmt` проверяет синтаксис
   парсером до вывода.
7. `bpc test` без `test`-блоков возвращает `no inline tests found`; каждый
   тест печатает `test <имя> ... ok`.
