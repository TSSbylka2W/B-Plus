# Журнал изменений

Формат — [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), версии —
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

> Исторический контекст. Записи `0.1.0`–`0.2.2` описывают состояние на момент
> выпуска. Упомянутые там Zig-инструментарий, `lld-link` и сторонний FFI
> (`dll_open`/`c_call`) впоследствии удалены или запрещены: единственная
> реализация компилятора — Rust-workspace `crates/`, Zig-ветка —
> `archive/zig-legacy` (`8fe12a2`), FFI отклоняется строгим чекером (`E0450`).

## [Unreleased]

### Добавлено

- `bpc verify <file>` — 7-осевая проверка компилятора (`crates/bpc-mir/src/verify_*`,
  `crates/bpc-backend/src/verify_clobber.rs`, `crates/bpc-verify`): абстрактный
  X-ray Interval × KnownBits, taint/clobber-матрица `[u64; 4]` с проверкой
  вызываемых регистров, полиэдральная геометрия памяти с 64-байтовыми линиями,
  правила дуальных чисел/e-graph, CFG-завершаемость и циклы, Roofline/zero-alloc
  и дифференциальный суд VM/native x64/LLVM/GPU с генератором, мутатором,
  кампанией и шаринкером контрпримеров. Отчёт печатает оси 1–7, находки
  `V1-*`…`V7-*`, `result` и `engines`; при находках код возврата 1. GPU
  выполняется только внешним валидатором `BPC_GPU_VALIDATOR`, иначе честно
  помечается `unavailable`/`skipped`. `bpc verify` понижает исходник через
  `bpc_verify::lower_source`, чтобы строгие hard-style отказы не скрывали
  находки осей (например, `V1-CAST-LOSS` на сужающем приведении).
- Ограниченные проходы MIR для 7-осевого планирования:
  `opt_hw_model.rs`/`opt_hw_plan.rs` (каскад 3D→5D→7D, бюджет локального
  поиска `10_000`; число потоков берётся из `available_parallelism`, ширина SIMD
  определяется runtime-детектом AVX-512F/AVX2/AVX/SSE2, размеры L1d/L2/L3 —
  через CPUID с fallback, число регистров, глубина конвейера и размер банка —
  фиксированные значения по умолчанию),
  `opt_polyhedral_wavefront*.rs` (skew 2D-гнезда с проверкой легальности
  зависимостей и live-анализом), `opt_multiversion*.rs` (главный цикл с
  развёрткой на ширину регистрового блока и исходный цикл как хвост; только
  циклы с доказанным диапазоном числа итераций и разрешённым набором
  инструкций), `opt_contraction*.rs` (удаление временного массива при
  загрузках из одного блока без алиасящих записей), `opt_gosper*.rs`
  (замкнутые формулы для геометрических/аффинных рекуррент с проверяемыми
  границами и откатом на исходный цикл). Это не полные Symbolic Summation,
  SoA/bit-packing, линейные in-place типы и не авто-параллельный кодоген;
  ограничения зафиксированы в `AGENTS/STATUS.md` и `docs/FORMAL.md`.
- Квалификаторы типов во фронтенде (`qualifiers.rs`/`qualifiers_types.rs`,
  `bpc-typecheck/src/qualifiers.rs`): `Aligned<N, T>` у поля структуры
  превращается в атрибут `align` и реально учитывается раскладкой; локальный
  `Aligned<N, T>` и агрегатный параметр `Aligned<N, T>` доносятся через
  HIR/BIR до `MirSlot.align` (в LLVM — `alloca` с указанным выравниванием; нативный фрейм гарантирует только 16-байтовую базу,
  поэтому для него выравнивание слота влияет на раскладку, но >16 не гарантируется);
  `Idx<N>`/`Index<N>` отображаются в `u8/u16/u32/u64`; `Own`/`Unique`/`Disjoint`
  доносятся до `MirSlot`/`MirVReg`: мёртвые неэкранирующие `Unique`/`Own`
  слоты переиспользуются in-place в пределах одного блока (с проверкой размера
  и выравнивания), `Disjoint` учитывается в `opt_qualifier_facts` и при
  контракции/полиэдральном анализе зависимостей (но не в BCE, где нет
  alias-проверок). `Soa`/`SoA` пока остаются прозрачной обёрткой без физической
  колоночной раскладки; `opt_bce` по-прежнему доказывает только границы по
  диапазонам. `HwModel::detect()` теперь читает размеры L1d/L2/L3 через CPUID
  (AMD extended leaves и Intel leaf 4) с разумным fallback; `std/arena.bplus`
  объединяет stamps и links в один массив метаданных (8 байт на слот вместо
  16), сохраняя поколения и free-list.
- `opt_if_convert.rs` конвертирует чистые `if/else` в `Select` внутри циклов
  (стоимость и дисбаланс ветвей до 16 инструкций), а `opt_parity.rs` заменяет
  `x % 2^k == 0`/`!= 0` на `x & (2^k-1)` для `i64`; исправлен пропуск
  `ScanEq`/`ShuffleLut` в `collect_uses` (`json_scan` снова даёт
  `299812917645950`).
- Polyhedral-проход в MIR (`opt_polyhedral*.rs`): анализ аффинных гнёзд и
  зависимостей (включая исключение Фурье–Моцкина), fusion соседних гнёзд,
  tiling 2D/3D, interchange и skew треугольных циклов; каждое преобразование
  применяется только после проверки легальности, неиспользуемые блоки
  удаляются. Тесты проверяют структурные условия и равенство результатов на
  граничных размерах; старый 1D tiler остаётся `cfg(test)`.
- Произведение абстрактных доменов в MIR (`opt_lattice*.rs`): интервал ×
  сравнение по модулю × KnownBits с передачей фактов по потоку управления и
  свёрткой ветвей по доказанным предикатам после `opt_branch`.
- Закрытые формулы в MIR (`opt_closed_form*.rs`) расширены квадратичными
  суммами `s = s + c2*i*i + c1*i + c0` по символьным границам с
  overflow-безопасными select-формулами; квадратичный путь ограничен
  `count > 0 && count <= 1_000_000_000` и шагом 1.
- Расщепление моноидных циклов (`opt_monoid*.rs`): циклы с загрузками и
  моноидными аккумуляторами разворачиваются в 4 скалярные независимые
  полосы, сливаются после цикла, исходный скалярный хвост сохраняется.
- `std/sync.bplus`: каналы получили выровненный заголовок, вынесенный TTAS
  lock со спином 256 `cpu_pause()` и блокирующим `futex_wait`, пробуждение
  только при наличии ожидающих, одно-блочные быстрые пути и маску для
  степеней двойки.
- Шесть новых пар бенчмарков (`regex_dfa`, `raytrace_bvh`,
  `sobel_blur_simd`, `astar_grid`, `sha256_blocks`, `mpmc_pipeline`) — всего
  26 пар с одинаковыми контрольными суммами; `base64_avx2` заменён на
  `sha256_blocks`, так как текущие векторные операции B-Plus не выражают
  `VPSHUFB`-поиск честно. `benchmarks/compare.ps1` и `benchmarks/RESULTS.md`
  добавлены latency/throughput (`ns/unit`, `MB/s`) и метаданные workload;
  пик RSS — максимум за измеренные прогоны.
- Повторение массивов `[expr; N]` (`ExprKind::ArrayRepeat`) в парсере,
  тайпчеке, строгом чекере, HIR/BIR/MIR: повторяемые ресурсы отклоняются
  (`E0429`), нулевой элемент понижается в `llvm.memset`, нелинейный проход
  анализа не разворачивает `N` элементов.
- Строковые операторы `==`, `!=`, `+` для `string` в тайпчеке и HIR:
  понижаются в те же `strcmp`/`str_concat`, что и ручные вызовы; для LLVM
  добавлены `bpc_rt_str_concat` (одна аллокация, `memcpy` двух частей) и
  `bpc_rt_i64_to_string`, так что `--backend llvm --release` собирает
  программы со строками и ATM.
- `read_line()`, `std/option.bplus` (`Option<T>`, `parse_i64`,
  `try_read_i64`) и безопасные `vec_try_get`/`vec_try_pop` в `std/vec.bplus`;
  исправлена утечка старого буфера при росте `Vec`.
- LLVM-эмиттер: SSA по Брауну с `phi` для изменяемых локальных переменных и
  циклов (`ssa.rs`, `ssa_cfg.rs`), без `alloca` для определённых vreg'ов;
  `noundef`/`nonnull`/`dereferenceable(min)` для аргументов и возвратов,
  `!prof` с весами 2000:1 на аварийных ветках границ и деления, пропуск
  тривиальных `llvm.assume`; ограниченные срезы `Bytes<min..>` с удалением
  `BoundsCheck` по константному индексу и `param_min_lengths` в MIR.
- Раскладка обычных структур в `LayoutEngine` (`layout/reorder.rs`):
  для структур без `#[repr(C)]`, `#[packed]`, `#[align]`, `Bytes<N>`,
  явных `@ offset` и атрибутов полей смещения назначаются в порядке
  убывания размера (при равенстве — по объявлению), логические индексы
  полей в HIR/MIR не меняются; `view`/`field` и `#[repr(C)]` сохраняют
  объявленный порядок. `struct { u8, i64, u8, i32 }` сжалась с 24 до 16
  байт, `Mixed` — с 24 до 16; дифференциальный тест проверяет
  `sizeof(Mixed) == 16` и доступ к полям/элементам массива на VM/native/LLVM.
- Дифференциальный тест прямого вызова `.scan_eq()`/`.shuffle_lut()` на
  `u8x16`/`u8x32` без промежуточных приведений к `BitPlane`/массивам.
- LLVM-рантайм синхронизации для `std/sync.bplus`: `atomic_load/store/add/cas/
  fence` через `load atomic`/`store atomic`/`atomicrmw`/`cmpxchg`/`fence`,
  `mutex_lock/unlock` через `cmpxchg` + `llvm.x86.sse2.pause`, `futex_wait/wake`
  через `WaitOnAddress`/`WakeByAddress*` (Windows) и `syscall(202, ...)` (Linux),
  `thread_spawn/join` через `CreateThread`/`WaitForSingleObject`/`CloseHandle`
  (Windows, `-lsynchronization`) и `pthread_create`/`pthread_join` (Linux,
  `-pthread`); новый builtin `cpu_pause()` (LLVM — `llvm.x86.sse2.pause`, VM и
  нативный x64 — no-op). `examples/threads.bplus` и `examples/thread_pool.bplus`
  проходят под `--backend=llvm`; простой воркеров пула — спин 64 итерации
  `cpu_pause()` и блокирующий `futex_wait(..., -1)` (8 спящих воркеров:
  0.84 с CPU против 0.90 с wall при занятом main). Тесты `sync_tests`
  проверяют IR-интринсики и символы потокового рантайма Windows/Linux; на
  Linux-хосте запуск не выполнялся.
- Профили Cargo: `[profile.dev]` (`opt-level = 0`, `debug = "line-tables-only"`,
  `codegen-units = 16`, `incremental = true`), `[profile.test]`
  (`opt-level = 1`, `debug = "line-tables-only"`, `codegen-units = 16`),
  `[profile.release]` (`lto = "thin"`, `codegen-units = 16`). Чистая
  release-сборка ускорилась со 130.9 с до 41.5 с; сгенерированный код
  `matmul_large` не изменился по контрольной сумме и скорости в пределах шума
  (61.16/62.53 мс против 60.07/61.58 мс).
- Scanner builtin'ы `scan_eq` (возвращает `u32`-маску совпадений байт) и
  `shuffle_lut` (байтовая перестановка по таблице) для `[16]u8`/`[32]u8` и
  `BitPlane<128>`/`BitPlane<256>`: типизация в `bpc-typecheck`, десугаринг в
  `bpc-hir`, MIR-инструкции, реализация в VM/native (`PMOVMSKB`/`VPMOVMSKB`,
  `PSHUFB`/`VPSHUFB`) и LLVM (векторный `icmp eq` + `llvm.x86.*.pshuf.b`);
  дифференциальный тест VM/native/LLVM и unit-тест энкодера.
- Loop tiling в MIR (`opt_tiling.rs`, `opt_tiling_loops.rs`): strip-mining
  counted- и `while`-циклов с телом ≥ 4 инструкций и memory/call-операцией,
  включая много-блочные тела с внутренними ветвлениями; tile size 64, не более
  8 циклов на функцию, после `fold_constant_loops`. Граница цикла должна
  доминировать над preheader либо быть `Const` в заголовке (поднимается в
  preheader); регрессия на `while i < const` закрыта тестом. BCE/range-анализ
  уточняет границы по `LogicalAnd`. Тесты семантического равенства на граничных
  размерах и проверка нетронутых лёгких циклов. Честный замер: на cache-heavy
  `matmul_large` (512×512) чередующийся A/B ON/OFF дал median 63.76 против
  58.94 мс, то есть tiling пока медленнее примерно на 8%.
- Бенчмарк `matmul_large` (`benchmarks/matmul_large.bplus` и
  `benchmarks/rust/matmul_large.rs`, 512×512 плоские массивы `i64`, контрольная
  сумма `805300217`): B-Plus 60.07/61.58 мс (min/median) против Rust
  108.13/110.31 мс, пик памяти 8.76 против 9.43 MiB.
- SSA-промоушен (Mem2Reg) в LLVM-эмиттере: параметры, `sret` и vreg'ы с
  единственным определением во входном блоке заменяются SSA-значениями без
  `alloca`/`store`/`load`.
- Стековые аргументы нативного ABI: вызовы с числом аргументов больше регистровых
  слотов Win64 (4) или SysV (6), а также `sret` за пределами регистрового окна,
  выносят лишние аргументы в стековый регион вызывающего и читают их из кадра
  вызываемого. Дифференциальные тесты VM/native/LLVM покрывают вызовы с 10
  аргументами, spill, деления, массивы/указатели и PLAN-машины.
- Диспетчеризация состояний PLAN — сбалансированное дерево сравнений на фазу
  вместо линейной цепочки состояний; переходы `timeout(ms) -> State` с
  необязательными guard и телом проверяются на settle и перезапускаются при
  входе в состояние или `Self`. Строгий чекер проверяет диапазон литерала
  `1..=600000` (`E0467`), учитывает рёбра таймаутов в проверках графа и
  достижимости, а также в выводе `bpc graph`; `examples/plan_timeout.bplus`
  покрыт E2E.
- `view struct` и view-указатели `*View`: view использует раскладку обычной
  структуры, доступен только через указатель, коренящийся в одном владельце
  (`(&mut owner) as *View`), замораживает прямое изменение источника, отклоняет
  копирование/хранение/возврат/второй view как `E0333` и разрешает чтение
  источника. Покрыто `examples/view_structs.bplus`, E2E и тестами typecheck.
- Расширение стандартной библиотеки: `std/json.bplus` (валидация, поиск ключа,
  типизированные геттеры, экранирование), `std/http.bplus` (HTTP/1.1
  запрос/ответ и хелперы заголовков), `std/redis.bplus` (команды RESP и разбор
  ответов), `std/pg.bplus` (hex-кодированные сообщения PostgreSQL wire),
  `std/auth.bplus` (HMAC-токены, bearer-заголовки, хеширование паролей),
  `std/tls.bplus` (записи TLS 1.3/ClientHello и хелперы HKDF/expand-label),
  `std/crypto.bplus` — ChaCha20-Poly1305 и X25519 RFC 7748. Новые примеры
  (`json`, `http`, `redis`, `pg`, `auth`, `tls`, расширенный `crypto`) идут
  в E2E.
- Безопасность PLAN/GPU/E2E/strict, hot-path CPU/SIMD и kernel-bypass сеть:
  `#[hot_path]` (влечёт `no_alloc`, стековый бюджет 4096 байт и
  `#[pin_core(0)]`), `#[pin_core(N)]` с `SetThreadAffinityMask`/
  `sched_setaffinity`; SIMD-рантайм `mem_find_pattern`/`mem_checksum32` и
  `monotonic_ms()`; kernel-bypass builtin'ы `af_xdp_*` и `rio_*` с
  capability-гейтом `NetRaw`, ограниченными буферами/таймаутами, защитой
  in-flight `E0423`/`E0428` и grace-откатом `-1`; `std/net.bplus`,
  `std/raw_net.bplus`, `std/packet.bplus` — deadline/address/zero-copy хелперы
  пакетов; полные правила taint/secret/nonce (`E0460`–`E0466`) и
  `examples/net_helpers.bplus` в E2E.
- LLM/tooling-команды: `bpc llms` печатает встроенный `llms.txt`; `bpc init [dir]`
  создаёт `main.bplus` и `llms.txt`, не перезаписывая существующий проект;
  `bpc mcp` обслуживает JSON-RPC 2.0 через stdio с инструментами `bpc_check`,
  `bpc_explain`, `bpc_guide`. Интеграционные тесты —
  `crates/bpc-cli/tests/tooling.rs`.
- Bare-metal цель и интринсики: `--freestanding`/`--target x86_64-none` собирает
  автономный ELF64 или плоский бинарник (`--flat`, `--base`, `--entry`) без
  сисколлов, импортов и runtime-стартапа, отклоняя сисколл-зависимые builtin'ы и
  LLVM; `asm!("...")` и встроенные интринсики покрывают `cli`, `sti`, `hlt`,
  `iretq`, `inb`, `outb`, `lgdt`, `lidt`, `read_cr0/3/4`, `write_cr0/3/4`,
  плюс типизированный MMIO `mmio_read_u8/u16/u32/u64` и `mmio_write_*` с
  обёртками `std/mmio.bplus` (`MmioU8`/`U16`/`U32`/`U64`, проверки выравнивания
  и диапазона); `#[stack_limit(N)]` (`1 <= N <= 65536`, `E0452`) ограничивает
  стековый кадр функции (`E0426` при превышении). `examples/freestanding_kernel.bplus`
  покрыт E2E.
- Усиление безопасности (пункт 4): `#[depth(N)]` (`1 <= N <= 4096`) допускает
  ограниченную рекурсию и отклоняет отсутствующую/некорректную границу с
  `E0425`; строгий анализ диапазонов отслеживает битовые интервалы
  (`x & mask`, `|`, `^`, сдвиги) и уточняет переменные под guard'ами вроде
  `if (x & 63) < 8`; `std/arena.bplus` добавляет обобщённые `Arena<T>`/`Handle<T>`
  с проверкой поколения; MIR `bit_and_range` понимает константные маски.
  `examples/stage10_safety.bplus` и `examples/arena_handles.bplus` покрывают
  возможности в E2E.
- Повторный `mutex_lock` того же мьютекса, уже удерживаемого в области видимости,
  отклоняется с `E0451`.
- Запрет нативного FFI: `dll_open`, `dll_sym`, `c_call` отклоняются строгим
  чекером с `E0450`; таблица импорта Windows PE теряет
  `LoadLibraryA`/`GetProcAddress`, а VM/бэкенд не диспетчеризуют FFI-builtin'ы.
  Доступ к ОС/железу — только через проверенные сисколлы и встроенные драйверы.
- Нативный Linux-рантайм `io_uring_*`: `bpc-sys` оборачивает `io_uring_setup`
  (425), `io_uring_enter` (426), `io_uring_register` (427), `mmap` (9) и
  `munmap` (11) через raw syscall без libc; ELF-бэкенд строит реальные кольца
  SQ/CQ и держит безопасность in-flight буферов (`E0423`/`E0428`); VM эмулирует
  кольца поверх удерживаемых сокетов.
- Linux `thread_spawn`/`thread_join` через анонимный `mmap`-стек/контекст,
  `clone` (56) и `wait4` (61); VM кеширует изолированные результаты функций по
  хэндлу.
- Scope-проверки жизненного цикла/Drop: лексический стек разматывает ресурсы,
  мьютексы, задачи, непроверенные статусы, ожидающие отправки и in-flight
  буферы на каждом выходе, ветви `match`, `break`/`continue` цикла и пути `?`
  (`E0413`/`E0420`/`E0416`/`E0419`/`E0423`/`E0428`); RAII парсера закрывает
  хэндлы `io_uring` через `io_uring_close`.
- Stage 9 unified core: `state`/`pipeline` проходят через `bpc-strict` (проходы
  pipeline по умолчанию `no_alloc`, `E0513`; ресурсы/проходы проверяют стековый
  бюджет, `E0426`; переменные `state` проверяют объявленные статические
  диапазоны, `E0445`, с уточнением по guard'у), реляционные ограничения
  диапазонов (`if a < b` доказывает границы `b - a` и сбрасывается при
  присваивании); `examples/stage9_unified.bplus` покрывает pipeline + state +
  `#[total]`/`decreases` в native и `emit-llvm` E2E.
- Расширение исходников мигрировало с `.b+` на `.bplus` по путям компилятора,
  CLI-скриптам, примерам, стандартной библиотеке, урокам, документации и
  E2E-кейсам.
- Циклы `#[total]` автоматически выводят линейные меры `decreases` для счётных
  циклов (`while i > 0 { i -= 1 }`, `while i < n { i += 1 }`) без явной
  аннотации; рекурсивные `#[total]`-функции по-прежнему требуют явного
  `decreases`.
- Единый синтаксис sync/async I/O: `async fn`, префиксный `await expr` и
  постфиксный `expr.await` понижаются в одни и те же проверяемые нативные вызовы
  с одними правилами capabilities/таймаутов; `examples/async_io.bplus` и E2E
  покрывают это.
- Compile-time вычисление: целочисленные `comptime fn` интерпретируются на
  этапе компиляции при константных аргументах (циклы, ветвления, локальные
  переменные, вызовы `comptime`, рефлексия `sizeof`/`alignof`);
  `examples/comptime.bplus` и E2E покрывают это.
- Stage 7.3 zero-overhead ленивые итераторы: `std/iter.bplus` даёт `Iterator` со
  связанным типом `Item`, `RangeIter`, `SliceIter<T>`, `MapIter<T>`,
  `FilterIter<T>` и обобщённые `map_iter`/`filter_iter`/`fold<I: Iterator>`;
  `examples/stage7_iter.bplus` и E2E покрывают конвейер.
- Расширенная строгая безопасность: `E0510`–`E0515` задокументированы и покрыты
  unit-тестами; новый `E0436` отклоняет не-`Send`/`Sync` или секретные значения,
  передаваемые в `thread_spawn`.
- Обучающий регрессионный набор `tests/lessons/` (манифест `cases.txt` и
  программы) исполняется интеграционным тестом `lessons` в `bpc-cli`: один урок
  на каждую диагностику strict/common.
- `BPC_DIAG_LOG=<path>` дописывает best-effort JSONL-конверты диагностик на
  каждый неуспешный вызов CLI — пост-мортем без изменения кодов возврата.
- Контракты, эффекты и строгая безопасность: клаузы функций
  `requires(...)`/`ensures(...)`/`decreases(...)`, `pure fn` и атрибуты
  `#[pure]`/`#[no_alloc]`/`#[no_io]`/`#[must_use]`, внутренние атрибуты
  `#![forbid(unsafe)]`/`#![forbid(unsafe_code)]`. Новые строгие диагностики:
  `E0510` исчерпываемость (bool, enum, статические диапазоны), `E0511` —
  доказательство `decreases` для циклов/рекурсии `#[total]` линейной мерой,
  `E0512` — предусловия в точке вызова и постусловия в точке возврата,
  `E0513` — обещания эффектов (аллокация, I/O, глобалы, FFI), `E0514` —
  игнорируемые must-use/Result/Option/status значения, `E0515` — сырые
  указатели или `unsafe`-идентификаторы под `forbid(unsafe)`.
- Захватывающие `move`-замыкания `move |x: i64| x + offset`, понижаемые
  AST-проходом парсера в обычные стековые функции: захваченные локальные
  переменные снимаются при создании и передаются доп. параметрами. Поддержаны
  прямые вызовы, `let`-псевдонимы, немедленные вызовы и передача в
  не-обобщённые пользовательские функции через сгенерированные специализации;
  утекающие замыкания, обобщённые/builtin-цели и не-вызовные использования
  дают `E0001`, не-`move` захваты по-прежнему отклоняются resolver'ом. Добавлены
  `examples/stage7_closures.bplus`, E2E и unit-покрытие парсера.
- Встроенный `#[derive(Clone, Eq, Debug)]` для структур и перечислений (включая
  обобщённые после мономорфизации), разворачиваемый AST-проходом парсера в
  обычные объявления трейтов, `impl` и хелперы. Поддержаны целочисленные,
  `bool`, `string`, фиксированные массивы и вложенные derived-поля; float-поля
  работают для `Clone`/`Eq`, а `Debug` на float, неподдерживаемые типы полей и
  отсутствующие вложенные derive дают `E0001`. Добавлены
  `examples/stage7_derive.bplus`, E2E, а также правки strict/resolver для
  инициализации структур/массивов, привязок шаблонов `match` и tail-boolean, и
  аллокация кадра VM больше не пересекается с heap-строками.
- Сетевые builtin'ы Windows IOCP (`net_iocp_create`, `net_iocp_associate`,
  `net_iocp_recv`, `net_iocp_send`, `net_iocp_wait`) на
  `CreateIoCompletionPort`, `GetQueuedCompletionStatus`, `WSARecv` и `WSASend`
  (VM сообщает IOCP как недоступный); SSE2 `mem_find_header_end(ptr, len)` ищет
  `\r\n\r\n` по 16 байт через `pcmpeqb` + `pmovmskb` в x64-бэкенде; линейный
  scan-аллокатор регистров держит до пяти живых vreg на функцию в
  callee-saved `rbx`/`r12`–`r15` с интервалами, продлёнными циклами, и
  save/restore в прологе/эпилоге.
- Нативное x64 strength reduction деления и остатка на положительные константы
  (сдвиги для степеней двойки, magic-multiply со старшими 64 битами для прочих
  делителей; unit-тесты и сверка с аппаратным `idiv` на граничных и случайных
  значениях), а также `TCP_NODELAY` на TCP connect в Windows/Linux-рантаймах
  (принятые сокеты избегают лишнего `setsockopt` на запрос).
- Обобщения (мономорфизированные `fn f<T>`, `struct S<T>`, turbofish
  `f::<i64>(...)`, вложенные инстанциации, `sizeof(T)`), `defer { ... }` с
  обратным порядком на каждом возврате, встроенные блоки `test "..." { ... }`
  с `bpc test <file.bplus>` и builtin `assert(cond)`, обобщённые
  `std/vec.bplus` и `std/string.bplus`, примеры `generics.bplus`,
  `defer.bplus`, `inline_tests.bplus`, E2E-покрытие.
- Колбэки и атомики: `func_addr(fn)` возвращает вызываемый адрес кода для
  C-колбэков (`qsort` через `ucrtbase.dll`), а
  `atomic_load`/`atomic_store`/`atomic_add`/`atomic_cas`/`atomic_fence`
  используют аппаратные `lock`/`mfence` на Windows и Linux x64 (в VM —
  однонитевые эквиваленты); примеры `callbacks.bplus` и `atomics.bplus`,
  E2E-покрытие.
- FFI-builtin'ы `dll_open`, `dll_sym`, `c_call` (Windows x64:
  `LoadLibraryA`/`GetProcAddress`, до 6 аргументов Win64) и изолированные
  потоки `thread_spawn`/`thread_join` (`CreateThread`/`WaitForSingleObject`),
  примеры `ffi.bplus` и `threads.bplus`, E2E-покрытие. *(Историческая запись:
  FFI запрещён с `E0450`.)*
- Оптимизатор MIR включён в `lower_checked`: локальное распространение/свёртка
  констант (бинарные, унарные, касты с усечением), алгебраические упрощения,
  свёртка константных ветвей, удаление недостижимых блоков и мёртвых чистых
  инструкций; unit-тесты в `bpc-mir`.
- Borrow checker для безопасных ссылок: `E0333` при конфликтующих займах
  `&T`/`&mut T`, чтении/записи/присваивании через заимствованного владельца и
  двойном `&mut`; `E0334` при возврате ссылки на локальную переменную или
  переживании ссылкой владельца; займы заканчиваются на последнем
  использовании; возврат параметров-ссылок и ссылок на глобалы разрешён;
  тесты и `examples/borrow.bplus`.
- Индексация указателя `p[i]`: чтение/запись по `i * sizeof(T)` без проверки
  границ в HIR/BIR/MIR/VM/x64, `examples/pointers.bplus`.
- Сырые указатели `*T`: парсер, typechecker, `null` только для указателей,
  касты указатель/ссылка/целое, разыменование `*p`, авто-разыменование
  `p.field`, layout/sizeof = 8, VM/native-тесты и `examples/pointers.bplus`.
- `read_i64()` — stdin-builtin: строка с необязательным `-` и цифрами (`0` при
  EOF/ошибке).
- Windows PE-стартап выставляет кодовую страницу консоли UTF-8
  (`SetConsoleOutputCP(65001)`), чтобы кириллица отображалась корректно.
- Compile-time `sizeof`/`alignof` поверх `LayoutEngine` (структуры, enum,
  массивы, скаляры, ссылки, packed/aligned), `examples/sizeof.bplus`.
- Memory/string-builtin'ы `mem_alloc`..`mem_write_i64`, `str_concat`,
  `i64_to_string` в resolver, HIR, typechecker, VM и нативных рантаймах, плюс
  `examples/memory_strings.bplus` в E2E.
- Файловые builtin'ы `file_open`, `file_read`, `file_write`, `file_close`,
  `file_size`, `file_exists`, `file_remove`, `read_file`, `write_file`,
  `append_file` в resolver, HIR, typechecker, VM и нативных x64-рантаймах,
  `examples/file_io.bplus`.
- Исправления диагностик и `bpc fix <file> [-w|--write]`: безопасные правки
  ошибок парсера (пропущенные `)`/`]`/`}`), строгих `E0402`/`E0403`/`E0405` и
  `E0315`, многораундовое применение, вывод `fix [safe]`, тесты.
- Standard library lite: builtin'ы `print_bool`, `strlen`, `strcmp`,
  `abs_i64`, `min_i64`, `max_i64` в resolver, HIR, typechecker, VM и нативных
  x64-рантаймах (Windows и Linux) со статической проверкой типов аргументов;
  E2E-кейс `examples/stdlib.bplus`; пустые строковые литералы `""` больше не
  разбираются ошибочно как тройные кавычки.
- Поля структур любого скалярного/вложенного/массивного/ссылочного типа с
  естественной раскладкой (плюс `#[packed]`/`#[align]`), авто-разыменование
  полей/индексов через `&`/`&mut`, запрет записи через `&T`, f32-конверсия в
  native/VM и compile-time диагностики `E0328` (константный выход за границы
  массива), `E0329` (константное деление на ноль), `E0330` (дубликат поля
  структуры вместе с resolver `E0102`/`E0202`), `E0331` (переполнение
  константной арифметики любой ширины, включая унарный минус), `E0332`
  (константный сдвиг вне разрядности операнда); проверки `bpc-strict`
  (`E0401`–`E0406`) теперь идут автоматически в обычном конвейере; новый пример
  `examples/mixed_structs.bplus` с E2E-кейсом.
- Zero-copy фундамент M5: SIMD Internet checksum (SSE2/AVX2 с runtime-детекцией
  фич и скалярным фолбэком) и CRC32C (SSE4.2) в `bpc-sys::simd`, интегрированные
  в `bpc-proto`; zero-copy парсеры заголовков IPv4/UDP/TCP с расчётом
  контрольных сумм по псевдозаголовкам; `RawSocket` поверх raw FFI с
  привилегированно-независимым skip в тестах; Linux io_uring-probe
  (`IoUring`, `EventBackend`) с фолбэком на epoll; нативный бенчмарк
  `cargo bench -p bpc-proto` через `benchmarks/zero_copy.ps1`; детерминированный
  mutation-fuzz в `cargo test` и цели cargo-fuzz в `fuzz/`.
- Zero-copy фундамент M4: новый крейт `bpc-proto` с zero-copy парсерами
  HTTP/1.1 запроса/ответа, заимствующими срезы заголовков и тела,
  сборщиками запроса/ответа в фиксированный буфер с автоматическим
  `Content-Length` и опциональным `X-Checksum`, CRC32C/FNV1a32/FNV1a64/Internet
  checksums и парсером/сборщиком WebSocket-кадров с маскированием и длинами
  7/16/64 бита; unit-тесты контрольных сумм и фрейминга протоколов плюс
  loopback TCP round-trip тесты поверх `bpc-sys`.
- Zero-copy фундамент M3: новый крейт `bpc-sys` с безопасными обёртками
  `TcpListener`, `TcpStream`, `UdpSocket` и `EventLoop` над raw Windows
  `ws2_32`/`kernel32` и Linux libc FFI, циклами событий IOCP/epoll,
  неблокирующими сокетами и ошибками на `Result`; 11 сетевых builtin'ов
  (`net_tcp_listen`, `net_tcp_accept`, `net_tcp_connect`, `net_send`, `net_recv`,
  `net_close`, `net_udp_bind`, `net_local_port`, `net_udp_send_to`,
  `net_udp_recv_from`, `net_set_nonblocking`) в resolver, HIR, typechecker, VM и
  нативных Windows PE/Linux ELF бэкендах; loopback TCP/UDP echo E2E-кейсы
  `echo_tcp` и `echo_udp` (25 кейсов на цель).
- Zero-copy фундамент M2: валидатор GPU-раскладки структурированных ресурсов
  pipeline (`element = StructName`) проверяет естественные смещения
  `#[repr(C)]`, непересечение полей, шаг массива и 16-байтовый размер элемента,
  отклоняя `#[packed]` (`E0325`), big-endian поля (`E0326`) и невалидные
  GPU-раскладки (`E0327`); генератор HLSL печатает определения структур с
  комментариями смещений/размера из `LayoutEngine` и типизированные объявления
  `StructuredBuffer<T>`/`RWStructuredBuffer<T>`.
- Zero-copy фундамент M1: детерминированный `LayoutEngine`, общий для
  typecheck, HIR, MIR, x64 PE/ELF-бэкендов, VM и CLI; атрибуты структур
  `#[repr(C)]`, `#[packed]` и `#[align(N)]` с точными смещениями/размерами/
  выравниванием и диагностиками `E0320`–`E0323`; big-endian целые типы
  `be_u16`/`be_u32`/`be_u64` с MIR `LoadBe`/`StoreBe`, x64 `bswap`/`rol ax, 8`,
  VM `from_be_bytes`/`to_be_bytes`, принудительным явным кастом (`E0324`) и
  E2E-кейсом `endian` (23 кейса на цель).
- Rust-workspace переписывание компилятора: `bpc-lexer`, `bpc-parser`,
  `bpc-resolver`, `bpc-typecheck`, `bpc-strict`, `bpc-hir`, `bpc-bir`, `bpc-mir`,
  `bpc-vm`, `bpc-backend` и CLI `bpc`.
- Нативные x64-бэкенды Windows PE и Linux ELF64 со статическим рантаймом и
  `bpc run <file> [--target windows|linux] [-o <output>]`.
- Реальная семантика ссылок: типы `&T`/`&mut T` (`ref T`/`ref mut T`),
  взятие адреса `&expr`/`&mut expr`, чтение/запись `*p`, адреса полей структур и
  элементов массивов; запись через `&T` отклоняется (`E0315`), `&x` нельзя
  передать туда, где ожидается `&mut T` (`E0306`).
- Нативная поддержка события `fire stdin` на обеих целях PE и ELF.
- Настоящая арифметика `f64`/`f32`, сравнения, унарный минус и конверсии на
  SSE2-инструкциях в нативных бэкендах с совпадающей float-семантикой в VM;
  `%` на float отклоняется (`E0302`).
- E2E-кейсы `examples/references.bplus` и `examples/floats.bplus` (19 на цель).
- Восстановлены runtime-проверки границ фиксированных массивов `[N]T` в MIR,
  Windows PE и Linux ELF бэкендах и VM: выход за границы печатает
  `panic: index out of bounds` в stderr и завершает процесс с кодом `134`
  (E2E-кейс `bounds_fail`, 20 кейсов на цель).
- Диагностические команды CLI: `bpc ir <file>` печатает пониженный MIR с
  функциями, vreg, слотами, блоками и инструкциями; `bpc hir`/`bpc bir`
  печатают HIR и BIR; `bpc cfg`, `bpc dom`, `bpc loops` — CFG MIR, множества/
  дерево доминаторов и естественные циклы; `bpc strict` запускает строгий чекер;
  `bpc doctor` проводит frontend self-test и эмитит PE- и ELF-образы в памяти.
- Срезы `[]T` и builtin `len`: `[N]T` неявно коэрцируется в `[]T`, срез —
  агрегат `(pointer, length)` с чтением, записью, динамическими проверками
  границ, передачей и возвратом через функции; `len` сворачивается в `N` для
  `[N]T` и читает слово длины для срезов; агрегатные локальные переменные
  обнуляются на входе (E2E-кейс `slices`, 21 кейс на цель).
- Модули через `import "path"`: импорты верхнего уровня с путями в кавычках и
  необязательной точкой с запятой загружают файлы относительно импортирующего,
  поддерживают вложенные импорты и пропускают дубликаты/циклы по каноническому
  пути; отсутствующий файл даёт `E0104` на операторе импорта, все загруженные
  элементы входят в программу для resolve и lowering (E2E-кейс `imports`,
  22 кейса на цель).
- `bpc fmt <file> [-w|--write]`: токен-ориентированный форматтер B-Plus с отступом
  в 4 пробела, пробелами вокруг операторов, пустыми `{}`-блоками, цепочками
  `} else {`, однострочными заголовками `for` и сохранением комментариев;
  проверяет синтаксис перед форматированием, печатает в stdout по умолчанию,
  перезаписывает с `-w` и идемпотентен на всех примерах.
- `bpc bpl <file>` как псевдоним `bpc bir <file>` и
  `bpc explain <code> [--format=human|json|agent]`: выводит карточку кода
  (заголовок, слой, шаблон сообщения, подсказку, пример) для кодов Rust-
  компилятора `E0001`, `E0101`–`E0702`; принимает `E0301`, `e0301` или `301`,
  эмитит JSON (`bpc.explain/1`) для `json`/`agent` и отклоняет неизвестные/
  некорректные коды с кодом возврата 1.
- `bpc dll <file> [-o <output.dll>] [-exports a,b]`: эмитит Windows PE32+ DLL с
  `DllMain`, возвращающим `TRUE`, импортами и отсортированным каталогом
  экспортов; экспорты берутся из объявлений `export fn` и `-exports`, вывод по
  умолчанию — `<input>.dll`, неизвестные имена экспортов дают ошибку бэкенда.
- `bpc hlsl <file> [-o <output.hlsl>]`: генерирует HLSL из описаний pipeline с
  ресурсами `Texture2D`/`RWTexture2D`/`StructuredBuffer`/`RWStructuredBuffer`,
  раздельными регистрами `tN`/`uN`, по-проходными `#include`, `[numthreads]` и
  телами с `SV_DispatchThreadID`; валидирует типы ресурсов, запись в read-only
  и аргументы `dispatch`, печатает в stdout без `-o`.
- План zero-copy фундамента (`docs/ZERO_COPY.md`): `LayoutEngine` как
  единственный источник истины раскладки для typecheck/HIR/MIR/backend/HLSL,
  атрибуты `#[repr(C)]`, `#[packed]`, `#[align(N)]`, big-endian
  `be_u16`/`be_u32`/`be_u64` через MIR `LoadBe`/`StoreBe` и `bswap`, валидация
  GPU-раскладки и этапы M1–M5 для `std::net`, zero-copy HTTP/WebSocket, raw
  сокетов, SIMD и io_uring.

- Шесть новых парных бенчмарков (`benchmarks/*.bplus` + `benchmarks/rust/*.rs`):
  `conv2d_stencil` (3×3 Gaussian stencil, 160×160, 1024 итерации),
  `lz_compress` (LZ77 hash-chain, 32K корзин, 256 KiB × 4), `arena_tree`
  (500k узлов × 4 раунда: обход, удаление каждого 7-го, повторное
  использование слотов), `simd_hashmap` (SwissTable-подобная таблица, группы
  16 байт, `scan_eq`, 1M insert/lookup/delete + 200k), `http_json_serde`
  (50k циклов JSON + HTTP поверх `std/json.bplus` и `std/string.bplus`),
  `work_stealing_queue` (`thread_pool_new(1024, 8)`, 512 неравномерных
  задач через `atomic_add`). Карта бенчмарков — 20 задач в
  `benchmarks/RESULTS.md`, контрольные суммы B-Plus и Rust совпадают.
- LLVM-эмиттер (`emit_rotate.rs`): 32-битный поворот
  `((x << k) | (x >> (32 - k))) & 0xffffffff` (и обратный порядок операндов,
  `k` 1..31) понижается в `llvm.fshl.i32`; старшие 32 бита `i64` переносятся
  отдельно.
- BCE/range-анализ: уточнение границ по произведениям (`a * b <= k` сужает
  множители) и расширение диапазонов до порогов сравнений, чтобы снимать
  проверки границ в циклах со ступенчатым индексом; `isqrt` переписан на
  целочисленный двоичный поиск.
- `std/arena.bplus`: `Arena<T>` получила O(1) free-list и повторное
  использование удалённых слотов (`links`, `next_index`, `live`), ёмкость
  до 1 048 576 элементов в пределах лимита байт; API и e2e `arena_handles`
  сохранены.

### Изменено

- 1D loop tiling отключён в `bpc-mir::optimize_program` (модули
  `opt_tiling*` оставлены `cfg(test)` и вызываются только тестами):
  на `matmul_large` он давал около 8% регрессии (63.76 мс против 58.94 мс
  median в A/B); после отключения `matmul_large` — 55.91/59.33 мс
  (min/median, 15 прогонов). 2D/3D Tile + Loop Interchange не реализован.

### Исправлено

- `bpc-mir::opt_cast::noop_cast`: устранено удаление не-тождественных приведений
  к 64-битным целым (ранее любой каст в `i64`/`u64` становился `Copy` и терял
  тип-метаданные vreg после copy propagation); теперь устраняется только
  `source == target`. Это убрало расхождения VM/native, найденные осью 7
  (знаковые/беззнаковые деления и сдвиги после `as i64`).
- `bpc-llvm::analysis::compute_callees`: прямой вызов разрешался по `FuncAddr`/
  `Copy` без проверки единственности определения vreg, поэтому после
  переприсваивания локальной переменной-указателя на функцию (как `work` в
  `thread_pool_worker`) вызов заменялся на начальную функцию (`sync_noop`) и
  задачи пула не исполнялись. Теперь учитываются только vreg с единственным
  определением; регрессионный тест в `proof_tests`.

## [0.2.2] - 2026-11-13

### Добавлено

- Short-circuit вычисление `&&` и `||` с новыми блоками и phi в BIR.
- Бенчмарки шести задач (`fib`, `loop_sum`, `sieve`, `collatz`, `sort`, `matmul`)
  на шести языках: B-Plus, C, C++, Zig, Rust и Python (`benchmarks/`,
  `benchmarks/compare.ps1`). Раннер замеряет каждый язык, проверяет совпадение
  контрольной суммы и пишет [`benchmarks/RESULTS.md`](benchmarks/RESULTS.md).
- GitLab CI (`.gitlab-ci.yml`): `verify-linux`, `verify-windows`,
  `package-linux`, `package-windows` и ручной хелпер `toolchain-zig`.
- `tools/bootstrap.ps1` откатывается на PyPI-колесо `ziglang` (с проверкой
  sha256), если `ziglang.org` недоступен, чтобы чистая машина могла
  bootstrap'иться. *(Исторически: Zig-инструментарий удалён.)*
- Release-архивы в `releases/0.2.2/`: `bpc-0.2.2-windows-x64.zip`,
  `bpc-0.2.2-linux-x64.zip`, `SHA256SUMS.txt`.
- `releases/HISTORY.md` с полной историей версий плюс по-версионные `NOTES.md` и
  `TEST-REPORT.md` для 0.2.2, 0.2.1, 0.2.0 и 0.1.0.

### Изменено

- Документация приведена к текущему коду: упоминания `lld-link`,
  `BPC_USE_LLD`, `BPC_LLD` и `linker/windows.zig` удалены из README и
  `AGENTS/` (встроенный писатель COFF→PE — единственный путь Windows).
- `AGENTS/STATUS.md` перекодирован из битого double-UTF-8 в корректный UTF-8.

### Исправлено

- Раскладка стековых слотов: spill-слоты и области alloca больше не
  пересекаются. Смещения spill начинаются ниже области сохранённых
  callee-saved регистров, alloca — ниже spill-области, в соответствии с
  `FrameManager.computeLayout`.
- Аллокатор регистров больше не дробит live-диапазоны по vreg (карты split были
  глобальными и молча портили значения); теперь вытесняется жертва с более
  поздним концом или текущий интервал.
- Loop-carried значения больше не рематериализуются как константы:
  квалифицируются только значения, определённые ровно один раз `mov dst, imm`,
  поэтому счётчики циклов продвигаются.
- mem2reg сохраняет alloca с непромотируемыми использованиями и откатывается на
  alloca для phi-incoming.
- Корректный разбор `c * 31 + xs[i]` (индексация связывается после бинарных
  операторов, `findBinOp` учитывает вложенность `[]`/`{}`).
- Zero-initialisation массивов `[N]T` эмитится циклом, а не развёрнутыми
  store.
- `selectLea` поддерживает вытесненные base/index регистры через scratch-
  регистры.
- Проверки границ — один вызов `bpc_bounds_check(i, N)` без разбиения блоков
  (разбиение CFG ломало SSA).
- Размер стекового кадра: `total_frame` не покрывал самую низкую alloca, она
  оказывалась ниже `rsp`, и адрес возврата каждого вызова затирал локальные
  массивы (видное как неверные результаты `matmul`/`sort`). Кадр теперь
  покрывает xmm save-область, spill-область, локальную область и растёт ещё на
  8 байт с компенсацией чётности для сохранённых GPR.
- Число probe-ов `emitChkstk` теперь читает `[rsp]`, а не пишет в него; запись
  затирала первый элемент локального массива.
- Слоты spill xmm начинаются ниже области сохранённых регистров и больше её не
  перекрывают.
- SSE-кодировка: `MOVQ xmm,r64` — `66 REX.W 0F 6E`, `MOVQ r64,xmm` —
  `66 REX.W 0F 7E`; старые кодировки деградировали до 32-битных MOVD и портили
  каждое `f64`-значение, загруженное из регистра.
- `f64` `add/sub/mul/div` направлены на `fadd/fsub/fmul/fdiv`, а не на
  целочисленные инструкции по сырому битовому шаблону; узлы `phi` записывают
  тип результата, чтобы `f64`-аккумуляторы аллоцировались в xmm.
- `addr_fold` больше не паникует на immediate, не влезающих в `i32`.
- Удалено безусловное debug-логирование аллокатора регистров; трассы аллокации
  печатаются только при `BPC_RA_DEBUG`.

## [0.2.1] - 2026-11-13

### Добавлено

- Комментарии `--` принимаются на любой строке внутри тел функций, включая
  хвостовые, в соответствии с документированным синтаксисом комментариев.

## [0.2.0] - 2026-11-13

### Добавлено

- Переменные состояний PLAN переживают переходы: `main` аллоцирует скрытые
  слоты `*T`, передаваемые в хуки entry/exit/guard/переходов.
- PLAN `fire stdin`: события читаются построчно из stdin через `bpc_read_line`,
  сопоставляются с известными событиями, EOF завершает цикл.
- E2E-кейсы `statevar` и `stdin_events` (с поддержкой stdin-фикстур в
  раннере).
- Переходы PLAN `always` исполняются в рантайме: после `entry` и после каждого
  перехода, с цепочками guard'ов и обратными рёбрами циклов (`always.bplus`).
- PLAN-программы могут объявлять `entry main`; его тело исполняется до запуска
  машины (`prelude.bplus`).
- Несколько guard'ов `on` для одного события перебираются в порядке
  объявления; выигрывает первый прошедший guard (`guards_chain.bplus`).
- Проверки границ фиксированных массивов `[N]T`: каждый доступ проверяет
  `0 <= index < N`. Выход за границы печатает `panic: index out of bounds` и
  завершает процесс с кодом `134`.
- Runtime-хелпер `bpc_bounds_check` в Windows- и Linux-рантаймах.
- E2E-кейс `bounds` (`examples/bounds.bplus`).
- Литералы структур в объявлениях `var`/`let`: `var p = Point { x: 10, y: 20 }`.
  Поля перечисляются в любом порядке, пропущенные обнуляются, тип выводится из
  литерала без аннотации. Добавляет E2E-кейс `struct_literals`.
- Комментарии `//` принимаются на любой строке внутри тел функций, включая
  хвостовые и операторы после комментария.

### Изменено

- `__plan_event_dispatch` больше не заглушка: legacy MIR-путь читает числовой
  id события через `read_i64`.
- `bpc_read_line` возвращает длину строки без перевода строки или `-1` на EOF
  (побайтовое чтение в Windows- и Linux-рантаймах).
- `bpc run` наследует stdio, чтобы программы могли читать stdin.
- `bpc run` принимает перенаправленный/конвейерный stdin для интерактивных
  программ.

### Исправлено

- x64-кодоген `unreachable_op`/`trap`: `UD2` эмитится без операнда, поэтому
  x64-верификатор больше не отклоняет блок с `ExtraOperands`.

### Удалено

- Текстовый `bir_bplus_frontend` и его фолбэк. `.bplus` компилируется только
  через проверяемый конвейер; сбой конвейера — ошибка компиляции, а не тихий
  переход на legacy-путь.

## [0.1.0] - 2026-11-08

### Добавлено

- Самодостаточный компилятор `bpc` для программ B-Plus (`.bplus`).
- Frontend-конвейер: парсер, семантический анализ, HIR, THIR, BIR, MIR, x64.
- Проверяемый конвейер с верификаторами на слой и `bpc check`.
- Нативный x86-64 кодогенератор с аллокатором регистров и стековыми кадрами.
- Нативный писатель PE32+ для Windows и ELF64 для Linux.
- Встроенные рантаймы: `minrt` (Windows) и `linuxrt` (только сисколлы Linux).
- Статические Linux-образы без `PT_INTERP`, `DT_NEEDED` и libc.
- Машины состояний PLAN: `state`, `on`, `always`, `entry`, `exit`, guard'ы,
  тела переходов, `-> Self` и детерминированная диспетчеризация `fire`.
- Функции METAL, массивы, структуры, enum, `let`/`let mut` и `match`.
- Строгий чекер с машиночитаемым выводом `human`, `agent`, `json`, безопасные
  автоправки (`bpc fix`), baseline и объяснения ошибок.
- Проверка состояния `bpc doctor`.
- Справочник языка в `docs/language` (русский и английский).
- Документация для агентов в `AGENTS/`.

### Изменено

- Линковка Windows использует только встроенный писатель COFF→PE; внешний
  `lld-link`-фолбэк и `BPC_USE_LLD` удалены.
- CLI сообщает `bpc 0.1.0` через `bpc --version`; `bpc --help` завершается
  успешно.
- Неизвестные CLI-команды завершаются с кодом 2 вместо трактовки как входного
  файла.
- E2E-раннер определяет платформу хоста и валидирует оба образа — PE и ELF.
- `build.ps1` работает на Windows и Linux, добавлены цели `release` и
  `package`.

[Unreleased]: https://gitlab.com/bylka2W/B-Plus/-/commits/main
