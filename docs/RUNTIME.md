# Рантайм, бэкенды и платформы B-Plus

Документ описывает исполнение программы после MIR: нативный x64-бэкенд
(`bpc-backend`), LLVM-путь (`bpc-llvm`), байткод-VM (`bpc-vm`), сервисный
слой тестируемости (`bpc-services`), системный слой (`bpc-sys`), сетевые
протоколы (`bpc-proto`) и GPU-путь (`PTX`, `SPIR-V`, `HLSL`, `nvcuda`,
`wgpu`).

## 1. Маршруты исполнения

```text
Исходник .bplus
  → lexer → parser → resolver → typecheck → strict
  → HIR → BIR → MIR → optimize → verify
  → native x64 (PE32+ / ELF64 / DLL / freestanding)
  → LLVM IR (clang)  или  байткод VM
  → GPU: PTX (NVIDIA), SPIR-V (Vulkan/OpenCL), HLSL (pipeline),
         WGSL (bpc-neuro, wgpu)
```

| Бэкенд | Крейт | Выход | Когда используется |
|--------|-------|-------|--------------------|
| VM | `bpc-vm` | исполнение семантики | `bpc run --backend vm`, `bpc test` |
| native | `bpc-backend` | PE32+ / ELF64 / DLL / flat | `bpc build/run --backend native` |
| LLVM | `bpc-llvm` | LLVM IR → clang | `bpc build/run --backend llvm`, `emit-llvm` |
| GPU | `bpc-backend` (`ptx`, `spirv`) + `nvcuda` + `bpc-cli` | PTX / SPIR-V / HLSL | `#[gpu]`, `bpc ptx/spirv/hlsl/gpu-bench` |
| WGSL | `bpc-neuro` (`gpu_snn`, `gpu_brain`) | compute-шейдеры `wgpu` | `bpc neuro *` при наличии GPU |

Ни один из CPU-путей не требует внешнего линкера, libc или CRT: заголовки и
таблицы образов пишутся байтами в `bpc-backend` (`pe.rs`, `elf.rs`). GPU-путь
тоже не требует CUDA Toolkit на этапе компиляции: PTX и SPIR-V печатаются
текстом/словами из MIR, а `nvcuda` загружает драйвер динамически.

## 2. Нативный x64-бэкенд

### 2.1. Карта модулей

| Модуль | Назначение |
|--------|------------|
| `codegen.rs`, `codegen_pe.rs`, `codegen_dll.rs`, `codegen_free.rs` | сборка функций под PE/ELF/DLL/freestanding |
| `emit*.rs` | понижение MIR-инструкций и терминаторов в x64 |
| `emit_vector*.rs`, `emit_vector_simd*.rs` | векторные операции, SIMD-builtin'ы, насыщение и скаляризация |
| `regalloc*.rs` | распределение регистров |
| `x64/` | ассемблер-эмиттер (ALU, память, SSE, AVX2, векторы, привилегированные инструкции) |
| `layout.rs`, `magic.rs` | раскладка данных, деление на константы (Granlund) |
| `pe.rs`, `elf.rs` | заголовки и таблицы образов |
| `imports.rs`, `imports_table.rs`, `exports.rs` | импорт/экспорт, IAT |
| `runtime*.rs`, `win_runtime.rs`, `linux_*.rs` | рантайм-хелперы (печать, аллокатор, паника), платформенные вызовы |
| `simd_runtime.rs`, `cpu_features.rs` | SSE2-поиск конца заголовка, CPUID/XGETBV-детект AVX2 |
| `perf_find.rs`, `perf_find_byte.rs`, `perf_checksum.rs`, `perf_runtime.rs` | рантайм-диспетчеризация поиска и контрольных сумм AVX2/SSE2/scalar |
| `aosoa.rs`, `bsp_runtime.rs`, `bitmask_ring.rs` | AoSoA-раскладка, BSP-параллелизм, кольцевые маски |
| `gpu_fma.rs`, `gpu_inline.rs`, `gpu_inline_remap.rs` | FMA-план и инлайн `#[gpu]`-функций для GPU-бэкендов |
| `ptx/`, `spirv/` | генераторы PTX и SPIR-V (операции, SIMD, warp/subgroup, builtin'ы, валидатор) |
| `metal_transport.rs` | UDP-транспорт кадров `MetalFrame` (`BitPlane256`) |
| `micro_jit.rs` | микро-JIT исполнения горячих функций |
| `verify_clobber.rs` | проверка clobber-масок ABI |

### 2.2. Образ PE32+

`imports_table.rs` задаёт таблицу импортов:

```text
KERNEL32_COUNT = 38
KERNELBASE_COUNT = 3   (KERNELBASE_END = 38 + 3 = 41)
TOTAL = 60             (38 kernel32 + 3 kernelbase + 19 ws2_32)
DESCRIPTOR_SIZE = 80
IAT_SIZE = TOTAL · 8 = 60 · 8 = 480 байт
```

Слоты WS2_32 обнуляются, если программа не использует сеть
(`imports::network::uses_network`). Почему так: образ Windows содержит
только те DLL, которые реально нужны программе; тянуть `ws2_32.dll`
всегда — лишняя зависимость для консольных утилит.

Заголовки PE32+ и таблицы импорта пишутся без libc; точка входа и
база образа задаются флагами `--entry`, `--base`, `--flat` (плоский
freestanding-образ без PE-обёртки).

### 2.3. Образ ELF64

`elf.rs` формирует ELF64 x86-64: заголовок, программные заголовки,
секции, таблицы символов/строк, при необходимости — динамические
импорты. Linux-рантайм (`linux_*.rs`) использует прямые syscall-обёртки,
а не glibc.

### 2.4. ABI и clobber-маски

Windows x64 (`RCX, RDX, R8, R9`, теневой стек 32 байта) и System V AMD64
(`RDI, RSI, RDX, RCX, R8, R9`) различаются вызывающими регистрами и
составом callee-saved (`RBX, RBP, RDI, RSI, R12–R15` против `RBX, RBP,
R12–R15`). `verify_clobber`:

```text
ClobberMask ⊆ {rax, rcx, rdx, rbx, rsp, rbp, rsi, rdi, r8..r15, xmm0..15}
safe(call) ⟺ живая_после(call) ∩ clobber(call) = ∅
```

`verify_function_clobbers` / `verify_program_clobbers` проверяют каждую
функцию и программу до записи образа; нарушение — ошибка бэкенда, а не
порча стека в рантайме. Почему так: без ассемблера и внешнего линкера
единственный способ поймать несовпадение соглашений — статическая
проверка масок.

### 2.5. SIMD в нативном бэкенде

Векторный тип — `Simd<T, N>` или `TxN` (`u8x16`, `i32x8`, `f32x4`, …),
где `T ∈ {i8,u8,i16,u16,i32,u32,i64,u64,f32,f64}`, `1 ≤ N ≤ 64`,
`N · size(T) ≤ 256` байт; `Bytes<N>` требует `N > 0`, `BitPlane<N>` —
кратность 8 и `N/8 ∈ {1,2,4,8,16,32}`.

```text
vector<len> = element.size · lanes          (ширина одного значения)
VectorOp ∈ {Add, Subtract, Xor, And, Or,
            SaturatingAdd, SaturatingSubtract,
            FloatAdd, FloatSubtract, FloatMultiply, FloatDivide}
```

- 16 байт: SSE2 (`movdqu`, `padd*`, `pxor`, `pand`, `por`, `psub*`,
  `addps/addpd` и т.д.);
- 32 байта: AVX2 (`yp*`/`v*p*`) при подтверждённых CPUID+XGETBV, иначе
  два последовательных 16-байтовых прохода SSE2 — результат побитово
  одинаков;
- `cpu_features.rs` читает CPUID (`leaf 1` OSXSAVE, `leaf 7` AVX2) и
  `XGETBV` (XMM/YMM-состояние включено ОС);
- скалярные SIMD builtin'ы (`simd_max`, `simd_cmpeq`, `simd_movemask`,
  `simd_reduce_max`) понижаются в `emit_vector_simd*.rs` с векторным
  путём и поэлементным скалярным фолбэком;
- `perf_find.rs`, `perf_find_byte.rs`, `perf_checksum.rs` выбирают
  AVX2/SSE2/scalar по `perf_runtime`; `simd_runtime.rs::find_header_end`
  ищет `\r\n\r\n` 16-байтовыми блоками `movdqu/pcmpeqb/pmovmskb/bsf`;
- `bpc-sys::simd` даёт `CpuFeatures { sse2, avx2, sse42 }`,
  `internet_checksum` (RFC 1071, AVX2→SSE2→scalar), `crc32c` (SSE4.2
  `_mm_crc32_u64/u8`, полином `0x82F6_3B78`, иначе scalar) и
  `fold32`/`fold_wide`.

Почему так: явные `Simd<T,N>` дают детерминированную ширину и
переносимый результат (SSE2-фолбэк = AVX2 = VM = LLVM), а CPUID/XGETBV
не дают упасть на процессоре без AVX2 или с выключенным ОС-контекстом.

## 3. Раскладка памяти и zero-copy

Соглашения раскладки (подробно — [ZERO_COPY.md](ZERO_COPY.md)):

```text
align_up(x, a) = ⌈x / a⌉ · a
offset(f_0) = 0
offset(f_i) = align_up(offset(f_{i-1}) + size(f_{i-1}), align(f_i))
size(S)     = align_up(offset(last) + size(last), align(S))
```

Порядок байт — little-endian на всех платформах; `view`-структуры
`field Name : Bytes<N>` читают байты без копирования и без сериализации.
Векторы `Simd<T,N>`/`TxN`, `Bytes<N>`, `BitPlane<N>` раскладываются в
SIMD-регистры или 64-байтные выровненные блоки. `aosoa.rs` перекладывает
массив структур в AoSoA для векторного доступа. GPU-структуры
(`layout/gpu.rs`) требуют `#[repr(C)]`, запрещают `#[packed]` и `#[align]`
и проверяют natural/HLSL-раскладку (`E0325`/`E0327`).

Память: без GC; bump-аллокатор `mem_alloc` / `mem_free` (no-op);
`defer` выполняет освобождение/очистку на выходе из области. Почему так:
предсказуемые адреса и выравнивание — условие zero-copy `view`,
векторных операций и прямого маппинга GPU-буферов.

## 4. Виртуальная машина (`bpc-vm`)

| Модуль | Назначение |
|--------|------------|
| `value`, `frame`, `memory`, `builtins` | значения, кадры вызова, память, встроенные функции |
| `exec`, `exec_mem`, `exec_ops`, `exec_scan`, `exec_simd`, `exec_vector` | исполнение инструкций и SIMD/векторных операций |
| `f32_bits`, `float` | точная битовая семантика `f32`/`f64` (детерминизм) |
| `services`, `services_fs` | подмена часов, ФС, RNG, сети, stdio |
| `stdlib`, `stdlib_*` | стандартная библиотека |
| `hardware`, `system`, `threads`, `net`, `uring` | системные и сетевые встроенные функции |
| `run_program*`, `run_function_with_services` | точки входа исполнения |

VM — эталон семантики: тесты и 7-осевая верификация сравнивают с ней
нативный и LLVM-бэкенды. Плавающая точка реализована битово, чтобы
результат не зависел от хостового FPU; `exec_simd` задаёт эталон
`simd_max`/`simd_cmpeq`/`simd_movemask`/`simd_reduce_max` и насыщенной
арифметики векторов.

## 5. Сервисы и детерминированное тестирование

`bpc-services` описывает абстрактные `Service`:

```text
Service ∈ {Clock, Fs, Net, Random, Stdio}
ProviderSpec ∈ {ClockFixed(ms), ClockManual, FsMem, LegacyCapability,
                NetMock, RandomFixed(seed), StdioCapture}
ProviderCatalog::NAMES = ["Clock.Manual", "Clock.Fixed(ms)", "Fs.Mem",
                          "Random.Fixed(seed)", "Net.Mock", "Stdio.Capture"]
```

`ProviderPlan` превращается в `VmServices` (`vm/src/services.rs`):
виртуальная ФС в памяти (`files`, `open_files`, `directories`), ручные
или фиксированные часы, детерминированный ГПСЧ, mock-сеть, перехват
stdio. Дескрипторы начинаются с `3` (0/1/2 — stdin/stdout/stderr).

### 5.1. Детерминированный ГПСЧ

`FixedRng` — xorshift64* (`rng.rs`):

```text
state₀ = seed, если seed ≠ 0, иначе 0x9E3779B97F4A7C15
x = state
x ^= x >> 12
x ^= x << 25
x ^= x >> 27
state = x
next_u64 = x · 0x2545F4914F6CDD1D  (mod 2^64)
```

`next_in_range(lo, hi)` берёт `lo + u64 % (hi − lo)` в `i128`;
`fill(&mut [u8])` пишет `to_le_bytes()` блоками по 8 байт. Почему так:
заданный seed даёт воспроизводимый `snapshot`-тест между прогонами и
платформами, а нулевой seed документированно заменяется на ненулевой
(у xorshift нулевое состояние — неподвижная точка).

## 6. Системный слой (`bpc-sys`)

Модули: `abi`, `nvcuda`, `simd`, `topology`, `uring`, `raw`, `socket`,
`udp`, `jit`, `u4`, `random`, `event`. Экспорты: `Topology`,
`detect_topology`, `run_workers`, `available_parallelism`, `EventLoop`,
`TcpListener`, `TcpStream`, `UdpSocket`, `RawSocket`, `MappedFile`,
`IoUring`, `EventBackend`, `preferred_backend`.

- **Топология** (`detect_topology`): число NUMA-узлов, групп, логических
  процессоров; `run_workers` распределяет задачи по узлам. Событийный
  слой выбирает лучший доступный бэкенд: `IoUring` на Linux, IOCP на
  Windows, fallback на опрос.
- **SIMD** (`simd.rs`): `cpu_features()` → `CpuFeatures { sse2, avx2,
  sse42 }`; `internet_checksum` (AVX2 `vpadd*` → SSE2 `padd*` → scalar,
  затем `!fold_checksum`), `crc32c` (SSE4.2 → scalar), `fold32`/`fold_wide`.
  Единственный `unsafe`-участок крейта — эти интринсики.
- **CUDA** (`nvcuda.rs`, `nvcuda/nvcuda_part1.rs`, `nvcuda/nvcuda_part2.rs`):
  динамическая загрузка `nvcuda.dll` (`LoadLibraryA`/`GetProcAddress`) или
  `libcuda.so.1`/`libcuda.so` (`dlopen`/`dlsym`), без линковки с CUDA.
  `NvCuda::{load, init, device_count, device_info, first_device,
  activate_device, ...}`; `CudaDeviceInfo { index, name, major, minor }`;
  `CudaModule`, `CudaFunction`, `KernelArgument { U32, I32, U64, I64, F32,
  F64, DevicePtr }`, `DeviceBuffer` (`new`, `from_bytes`, `pointer`, `len`,
  `is_empty`, `write`, `read`), `CudaEvent` (`new`, `record`,
  `synchronize`, `elapsed_ms`). Driver API: `cuInit`, `cuDeviceGet*`,
  `cuDeviceComputeCapability`, `cuDevicePrimaryCtxRetain/Release(_v2)`,
  `cuCtxSetCurrent`, `cuCtxSynchronize`, `cuModuleLoadData/Unload`,
  `cuModuleGetFunction`, `cuMemAlloc/Free(_v2)`, `cuMemcpyHtoD/DtoH(_v2)`,
  `cuLaunchKernel`, `cuEvent*`. Почему так: один бинарник `bpc` работает
  на машине без NVIDIA-драйвера — `gpu-bench` честно печатает
  `unavailable` и возвращает 0.

## 7. Сеть и протоколы (`bpc-proto`)

Модули: `checksum`, `http`, `packet`, `websocket`. Ошибки:

```text
ProtoError ∈ {Incomplete, Invalid, Unsupported, BufferTooSmall, HeaderLimit}
```

`Incomplete` означает «нужно ещё байт», а не ошибку кадра: парсеры
работают с неполными буферами и не паникуют на границах пакетов.
Почему так: потоковый разбор без аллокаций на каждый кадр и
ограничение заголовка (`HeaderLimit`) защищают от переполнения буфера.

## 8. GPU-путь

### 8.1. Компиляция и цели

| Команда | Артефакт | Параметры по умолчанию |
|---------|----------|------------------------|
| `bpc ptx <file>` | текст PTX | `.version 8.8`, `.target sm_120`, `.address_size 64`; `--sm` + `PtxOptions::with_sm` (`normalize_sm`: `sm_<1..4 цифры>`) |
| `bpc spirv <file>` | бинарный SPIR-V (LE `u32`) | версия 1.5 (`0x0001_0500`), capability `Shader`, `MemoryModel Logical GLSL450`, `ExecutionMode GLCompute`, `LocalSize = [64,1,1]`; `--local-size X,Y,Z` (разделители `,`/`x`/`X`) |
| `bpc hlsl <file>` | HLSL из `pipeline` | ресурсы `tN`/`uN`, `StructuredBuffer`, `[numthreads]` |
| `bpc gpu-bench <file>` | отчёт запуска ядра | `--kernel run_token_kernel`, `--runs 10` |

PTX-генератор (`ptx/`): `#[gpu]`-функции, требование «есть хотя бы одна
`#[gpu]`-функция»; используются `lop3.b32`, `fma.rn.f32/f64`, `bar.sync 0`,
`atom.*.add.u64/f32`, `atom.*.cas.b64`, warp-инструкции `%laneid`,
`vote.ballot.b32`/`vote.sync.ballot.b32`, `shfl.sync.down.b32` (в
`uni_warp.rs` для `simd_movemask`/`simd_reduce_max`/`parallel_batch`).
Перед PTX/SPIR-V MIR проходит те же оптимизации, что и CPU-путь
(`opt_granlund`, `opt_dual_numbers`, `opt_egraph`/`opt_tropical`,
`opt_polyhedral_nd`, `opt_roofline`), а также `gpu_fma.rs` (слияние
`a*b+c` в FMA) и `gpu_inline.rs` (инлайн пользовательских вызовов в
ядро; предел `MAX_ROUNDS = 2048`, `MAX_VREGS = 262_144`, рекурсия —
ошибка).

SPIR-V-генератор (`spirv/`): `opcodes.rs`, `vec_ops.rs`/`vec_sat.rs`/
`vec_simd.rs` (векторные операции и SIMD), `subgroup.rs` (subgroup-путь
для `movemask`/`reduce_max`/`parallel_batch`, capability
`GroupNonUniform` = 61/62/64/65/66), дополнительно Int8/Int16/Int64/
Float64/Int64Atomics/Float16/StorageBuffer16/8, `DotProduct` (6019),
`ShaderClockKHR` (5055), `AtomicFloat32AddEXT` (6033), `OP_S_DOT = 4450`;
`validate.rs` проверяет поток слов.

HLSL-генератор (`bpc-cli/src/hlsl*.rs`): только при наличии `pipeline`;
шапка `#include "/Engine/Public/Platform.ush"`, ресурсы `input`/`texture*`
→ `Texture2D<float4> register(tN)`, `transient`/`output`/`rwtexture*` →
`RWTexture2D<float4> register(uN)`, `structured`/`rwstructured` →
`StructuredBuffer<T>`/`RWStructuredBuffer<T>`; структуры печатаются с
комментариями `// offset N, size M` и `// size, align`; `pass` с
`read`/`write` → `void <pass>(uint3 tid : SV_DispatchThreadID)` и
`[numthreads(...)]` из `dispatch` (по умолчанию `[1,1,1]`); запись в
read-only ресурс (`tN`), BIG-endian поля и рекурсивные GPU-структуры —
ошибки. Раскладка ресурсов проверяется `layout/gpu.rs`: `#[packed]` —
`E0325`, отсутствие `#[repr(C)]`, `#[align]`/несовпадение с natural
HLSL layout, размер 0 или не кратный 16 у top-level struct — `E0327`.

### 8.2. GPU-builtin'ы

| Группа | Имена |
|--------|-------|
| Идентификаторы/синхронизация | `gpu_global_id`, `gpu_thread_x/y/z`, `gpu_block_x/y/z`, `gpu_block_dim_x/y/z`, `gpu_grid_dim_x/y/z`, `gpu_shared_base`, `gpu_clock`, `gpu_barrier` |
| Математика `f32` | `gpu_sqrt`, `gpu_rsqrt`, `gpu_exp2`, `gpu_log2`, `gpu_sin`, `gpu_cos`, `gpu_tanh`, `gpu_rcp`, `gpu_floor`, `gpu_abs`, `gpu_min`, `gpu_max`, `gpu_fma` |
| Бит/атомики | `gpu_popc`, `gpu_dp4a`, `gpu_atomic_add_i64`, `gpu_atomic_add_f32`, `gpu_atomic_cas_i64` |
| Пакетная работа | `parallel_batch(count, workers, shared, scratch_bytes, step)` |

Семантика `parallel_batch` на CPU-хосте — `bpc-vm`/нативный вызов шага с
изолированным `scratch`; на PTX/SPIR-V — warp/subgroup-полоса с
`shared`-буфером, на CPU-планировщике — `BpcSys` `run_workers`.

### 8.3. `gpu-bench` и `gpu_exec`

`bpc gpu-bench <file>` (`gpu_cmd.rs`) запускает ядро `run_token_kernel`
через `nvcuda`:

```text
TOKEN_COUNT = 100, BUFFER_BYTES = 16_384_000, OUTPUT_BYTES = 400
SCRATCH_BYTES = 12_800, EXPECTED_CHECKSUM = 4_097_375_674
token_buffer: 4 × 256_000 блоков × 16 лейнов
mixed = gid·2_654_435_761 + lane·2_246_822_519
token_checksum: checksum = (checksum·131 + contrib + token·17 + 5) & 0xFFFF_FFFF
```

При отсутствии драйвера/устройства печатается `gpu-bench: unavailable
(...)` с кодом 0; при несовпадении — `GPU checksum mismatch`.

`gpu_exec.rs` (используется `neuro_train.rs::run_synapse_batch`): грузит
`std/neuro_7d.bplus`, компилирует PTX под `sm_{major}{minor}` устройства,
загружает ядра `neuro_gpu_popc`, `neuro_tropical_max`, `neuro_dual_margin`,
`neuro_gf256_xtime`, кодирует `u64`/`i64`-буферы (`ELEMENT_BYTES = 8`),
запускает чанками по `LAUNCH_LANES = 64` лейна и сравнивает агрегат с
CPU-эталоном. Отчёт `GpuBatchReport` (`backend`, `device`, `target`,
`lanes`, `synapses`, `verified`, `popc`, `tropical`, `dual_margin`,
`dual_slope`, `gf`, `elapsed_ms`, `note`) печатается строкой
`gpu-batch: ...`. Backend — `gpu-ptx` при подтверждённом результате или
`cpu-parallel` (`parallel_cpu_aggregate`) при ошибке/несовпадении
(`gpu-verification-mismatch`).

Ядра в `std/neuro_7d.bplus` помечены `#[gpu]` и работают с `i64/u64`-
указателями; `Neuro7dState` — `#[repr(C)] #[align(64)]` из 8 полей
(`tropical_best`, `dual_value`, `dual_slope`, `popc`, `gf_low`,
`gf_word_one`, `gf_word_two`, `gf_high`), тропический ноль —
`0 − 2^61` (`-2305843009213693952`), редукция GF(256) — `0x425`, 4 слова
на блок.

### 8.4. `nvcuda`, Metal и верификация

- `nvcuda` — динамический Driver API (см. §6): устройства, контексты,
  модули, функции, буферы, события. Используется `gpu-bench`, `gpu_exec`
  и осью `Differential` в `bpc-verify` (через `BPC_GPU_VALIDATOR`).
- `metal_transport.rs` — `FRAME_BYTES = 32`, кадр `MetalFrame { plane:
  BitPlane256 }`, `to_bytes`/`from_bytes`, UDP `send_to`/`recv_from`;
  неверная длина — `InvalidData`.
- `bpc-neuro` использует `wgpu` (WGSL): `snn_step.wgsl`,
  `snn_homeostasis.wgsl`, `snn_attention.wgsl`, `stdp_reward.wgsl`,
  `brain_train.wgsl` (подробно — [NEURO.md](NEURO.md)).
- GPU-путь верифицируется как ось `Differential` в `bpc-verify`: CPU-VM
  против GPU/нативного результата по контрольным суммам.

Почему так: без драйвера на этапе компиляции PTX/SPIR-V проверяются
статически (валидатор SPIR-V, синтаксис PTX, layout-чекер), а на запуске
сверяются контрольные суммы; любой сбой или mismatch откатывается на
детерминированный CPU-путь (`cpu-parallel`), поэтому нейро-обучение не
зависит от наличия GPU.

## 9. Формулы рантайма

```text
LE: word32(b0..b3) = b0 + 2^8·b1 + 2^16·b2 + 2^24·b3
выравнивание: align_up(x, a) = ((x + a − 1) / a) · a
IAT:          TOTAL · 8 = 60 · 8 = 480 байт
PE-дескриптор: DESCRIPTOR_SIZE = 80 байт
xorshift64*:  см. §5.1
clobber:      safe ⟺ live_after ∩ clobber = ∅
SIMD-ширина:  bytes = lanes · sizeof(T),  lanes ≤ 64, bytes ≤ 256
вектор:       (x op y)_i = wrap_w(x_i op y_i),  i ∈ 0..lanes−1
movemask:     mask = Σ_i bit_{w−1}(v_i) · 2^i
GPU-ячейка:   LAUNCH_LANES = 64, ELEMENT_BYTES = 8
GF(256):      GF_WORDS = 4, GF_REDUCTION = 0x425
```

## 10. Почему так

| Решение | Причина |
|---------|---------|
| нет libc/CRT/линкера | один и тот же исходник даёт автономный PE32+ и ELF64; нет скрытых зависимостей платформы |
| собственная таблица импортов | минимальный набор WinAPI; сеть подключается только при использовании |
| статическая проверка clobber | ошибки ABI ловятся на этапе сборки, а не падением |
| VM как эталон | дифференциальная верификация бэкендов по контрольным суммам |
| битовая `f32` | одинаковые результаты на Windows/Linux/GPU |
| сервисы-провайдеры | тесты без реальных часов, ФС, сети и ГСЧ |
| независимый бинарный индекс `BPV7` | см. [VAULT.md](VAULT.md): простой плоский формат без внешних зависимостей |
| zero-copy `view` | раскладка задаётся математически и проверяется паспортом раскладки |
| SSE2-фолбэк = AVX2 = VM | ширина SIMD не меняет наблюдаемый результат |
| PTX/SPIR-V без CUDA Toolkit | целевой код — текст/слова из MIR; драйвер грузится динамически |
| откат GPU на `cpu-parallel` | нейро-обучение воспроизводимо и без NVIDIA-устройства |

## 11. Ссылки

- [ZERO_COPY.md](ZERO_COPY.md) — раскладка, endian, GPU-раскладка, сеть;
- [FORMAL.md](FORMAL.md) — формальная семантика и верификация;
- [OPTIMIZATION.md](OPTIMIZATION.md) — проходы MIR и синтез;
- [NEURO.md](NEURO.md) — GPU SNN, WGSL и нейро-рантайм;
- [MATH.md](MATH.md) — сводка формул и констант;
- [../AGENTS/ARCHITECTURE.md](../AGENTS/ARCHITECTURE.md) — конвейер и крейты;
- [../AGENTS/PLATFORMS.md](../AGENTS/PLATFORMS.md) — PE32+ и ELF64;
- [../AGENTS/GOTCHAS.md](../AGENTS/GOTCHAS.md) — ловушки ABI и PE.
