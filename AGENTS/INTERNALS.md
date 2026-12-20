# Внутреннее устройство компилятора

Документ для тех, кто меняет код: путь `.bplus` от текста до PE/ELF/LLVM IR,
ответственные файлы и инварианты.

## 1. Раскладка крейтов

```text
bpc-source ──┐
bpc-lexer ───┼─ bpc-diagnostics (общие Diagnostic, ByteSpan, Fix, рендер)
bpc-parser ──┘        │
   ├─ bpc-resolver    │
   ├─ bpc-typecheck   │
   ├─ bpc-strict      │
   ├─ bpc-hir         │
   ├─ bpc-bir         │
   ├─ bpc-mir         │
   ├─ bpc-backend     │  (нативный x64: PE/ELF/DLL + рантаймы)
   └─ bpc-llvm        │  (LLVM IR + clang)
bpc-cli ──────────────┘  (бинарник bpc, команды, форматтер, фиксер, HLSL)
bpc-sys, bpc-proto, bpc-vm — отдельные библиотеки/утилиты
```

Крейты не образуют циклов; `bpc-cli` связывает их. Внешних крейтов нет.

## 2. Frontend

### Исходники и импорт

`bpc-parser::load_program(source, file)` (`module_loader.rs`) рекурсивно
загружает `import`, дедуплицирует файлы по каноническому пути и защищается от
циклов. Спаны импортированных файлов сдвигаются в непересекающиеся диапазоны
(`span_shift.rs`), чтобы диагностика различала файлы и позиции. Ошибки
накапливаются и возвращаются как `Vec<Diagnostic>`.

После парсинга (`parser_entry::parse_program`) идут преобразования AST:
раскрытие замыканий (`closures/`), мономорфизация обобщений и const generics
(`mono*.rs`), генерация `#[derive(...)]` (`derive/`), свёртка `comptime`
(`comptime*.rs`), проверка/десугаринг трейтов (`traits/`), `?`-десугаринг
(`try_*.rs`), `defer` (`defer.rs`) и вставка RAII-очистки (`raii*.rs`).
`load_program_with_tests` дополнительно возвращает `test`-блоки; `load_program`
их отбрасывает.

`bpc-lexer` — токенизация (ключевые слова, литералы, операторы, комментарии,
кириллические ключевые слова). `bpc-source` — `SourceFile`, `SourceMap`,
`LineIndex` для отображения байтовых смещений в строки/колонки.

### Семантика, типы и строгость

- `bpc-resolver::resolve_program(&program, file)` — области видимости, имена,
  импорты, ссылки на объявления (`Resolution`, `Def`, `DefId`, `ScopeId`).
- `bpc-typecheck::check_program(&program, &resolution, file)` — типы и вывод,
  вызовы, `match`, borrow checker (`E0333`/`E0334`), раскладка структур,
  `#[repr(C)]`/`#[packed]`/`#[align]`/big-endian/GPU-раскладка, константная
  арифметика (`const_eval.rs`), проверка `try` и т. п. Результат —
  `CheckedProgram`.
- `bpc-strict::check_strict_with_analysis(&program, &resolution, &checked, file)`
  — все правила `E04xx`/`E05xx` (см. [STRICTNESS.md](STRICTNESS.md)) и
  `StrictAnalysis` с множеством доказанных индексов. `check_strict` — вариант
  без анализа для команды `bpc strict`.

Все проверки возвращают ошибку, конвертируемую в `Vec<Diagnostic>`; печати
внутри них нет. Диагностики сортируются по
`(file.unwrap_or(""), span.start.unwrap_or(0), id)`.

## 3. IR и оптимизация

1. **HIR** (`bpc-hir`): `lower_program_with_proven_indices(parsed, resolution,
   checked, file, analysis.proven_indices())` даёт `HirProgram` — типизированные
   функции, локали, структуры, enum'ы, состояния, переходы, `fire`, а также
   `HirPipeline` с ресурсами и проходами для HLSL. `lower_program` — вариант
   без доказанных индексов.
2. **BIR** (`bpc-bir`): `lower_program(&hir, file)` — базовые блоки, регистры,
   инструкции, терминаторы, PLAN-машина. `verify_program` проверяет
   корректность IR (вызывается тестами; CLI-конвейер его не запускает).
3. **MIR** (`bpc-mir`): `lower_program(&hir, &bir, file)` — MIR-функции,
   виртуальные регистры, слоты, глобалы, терминаторы. Затем
   `optimize_program(&mut mir)` (inline, свёртка констант, алгебраические
   упрощения, DCE, Select/CMOV, Loop/Stream Fusion, LICM, BCE по доказанным
   индексам/диапазонам, strength reduction степеней двойки, copy/range-анализ и
   др.) и `verify_program(&mir, file)`. Не-степенные делители на LLVM-пути
   оптимизирует `clang -O3`, на нативном — `magic.rs`.

`bpc ir` печатает MIR, `bpc hir` — HIR, `bpc bir`/`bpc bpl` — BIR; `bpc cfg`,
`dom`, `loops` строят графы по MIR (`bpc-cli/src/graph.rs`).

## 4. Нативный бэкенд (`bpc-backend`)

Вход — `MirProgram`. Кодоген (`codegen.rs`, `codegen_pe.rs`,
`codegen_dll.rs`, `emit*.rs`, `regalloc*.rs`, `x64/`) пишет байты x64
самостоятельно; внешний ассемблер не используется. `layout.rs` распределяет
строки/данные, `magic.rs` — деление на константы, `runtime.rs`/`*_runtime.rs`
— встроенные функции (печать, память, строки, файлы, сеть, stdin, атомики,
потоки, assert).

### ABI

| Цель | Соглашение | Параметры |
|------|------------|-----------|
| Windows (PE/DLL) | Win64 | `rcx`, `rdx`, `r8`, `r9` + shadow space |
| Linux (ELF) | SysV | `rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9` |

### PE32+

- Один раздел `.text` (RVA `0x1000`), выравнивание файла `0x200`, секций
  `0x1000`, headers `0x200`; база образа `0x140000000`; PE32+ x64, подсистема
  консольная (3); без reloc/ASLR (`DYNAMIC_BASE` выключен).
- Таблица импорта — `kernel32.dll` (16 функций) и `ws2_32.dll` (19 функций),
  через IAT; размер descriptor `60`, IAT `296`.
- Точка входа exe: выравнивание стека, установка кодовой страницы консоли
  `65001`, `WSAStartup(0x0202)`, вызов `__bpc_main` или `main`, затем
  `ExitProcess(0)`.
- DLL (`pe::dll_image`, `codegen_dll.rs`): characteristics `0x2022` (exe —
  `0x0022`), stub `DllMain` возвращает 1, таблица экспорта содержит имена из
  `export fn` и `-exports`, имя модуля — имя выходного файла.
- Для Windows-хоста `bpc run` запускает временный `.exe` напрямую.

### ELF64

- Статический `ET_EXEC`, x86_64, один загружаемый сегмент `RWE` (`PF_R|PF_W|
  PF_X`) по базе `0x400000`, file offset `0x100`, page `0x1000`, заголовок
  `PT_LOAD`; без `PT_INTERP`, libc и динамического линкера.
- Точка входа = `base + 0x100 + entry_offset`; стартовый код вызывает
  `__bpc_main` или `main`, затем делает raw syscall `exit(60)` с кодом 0.
- На Linux-хосте `bpc run` выставляет временному файлу права `0o755` и
  запускает его.

### Сборка образов CLI

`bpc-cli/src/native.rs`: `image(&mir, target)` выбирает `compile_pe` или
`compile_elf`, `write_image` пишет файл, `run_image` запускает временный образ и
возвращает код процесса (не более 255, иначе 1). Если цель не совпадает с
хостом, `run` не запускает образ: при `-o` файл записывается, затем
возвращается ошибка `cannot run <Target> image on this host` (код 1); без `-o`
файл не пишется.

## 5. LLVM-путь (`bpc-llvm`)

`bpc_llvm::emit(&mir)` генерирует аннотированный LLVM IR для host-триплета
(`x86_64-pc-windows-gnu` или `x86_64-unknown-linux-gnu`): `noalias`/alias
scopes для памяти, `!range`/`nsw`/`nuw`/`willreturn`/`nounwind`, runtime
`@bpc_rt_*`, проверки границ (кроме доказанных). `signatures.rs` содержит
сигнатуры, атрибуты параметров/возврата/функций и анализ address-taken
builtin'ов; `fast_functions.rs` помечает внутренние функции `fastcc` (кроме
реально взятых как значение); `emit_proof.rs` добавляет `@llvm.assume` для
доказанных интервалов и `align 64` для слотов/буферов ≥ 32 байт и
аллокаций; `emit_division.rs` генерирует деление с проверками переполнения и
нуля; `runtime.rs`/`runtime_alloc.rs` дают `fastcc`-обёрткам `@bpc_rt_*`
`nounwind willreturn` и `"target-features"="+avx2,+bmi2,+popcnt,+aes"` (для
address-taken builtin'ов соглашение вызовов остаётся default). `emit_with_triple`
позволяет задать триплет явно.

`driver::clang_program` ищет `clang` в `BPC_CLANG`, затем в `PATH`, затем в
стандартных каталогах (`C:\tools\llvm-mingw\bin\clang.exe`,
`C:\Program Files\LLVM\bin\clang.exe`, `/usr/bin/clang` и др.) и проверяет
`clang --version`. `driver::compile_ir` пишет временный `.ll` и вызывает
`clang -O3 -march=native -x ir ... -o <output>`. Если `clang` нет, возвращается
ошибка `LLVM backend requires \`clang\`, but it was not found on PATH or in
standard locations; set BPC_CLANG`. `bpc-cli/src/compile.rs` (через
`args_compile.rs`) обслуживает `run` и `build`: debug всегда native;
`--release` без `--backend` выбирает `bpc-llvm` для host-цели, если `clang`
доступен, иначе автофолбэк на native; `--backend native` — ручной выбор;
`--backend llvm` для не-host цели или freestanding отклоняется.
`bpc-cli/src/hybrid.rs` отвечает за `emit-llvm`, `run_llvm` и `build_llvm`
(`bpc build --release` пишет прямо в выходной файл).

## 6. Сервисные модули CLI

| Файл | Задача |
|------|--------|
| `args.rs`, `args_compile.rs`, `args_extra.rs` | разбор команд и флагов (`run`/`build` — `args_compile.rs`) |
| `commands.rs`, `compile.rs` | диспетчер команд `bpc`; выбор бэкенда, LLVM-фолбэк, запись/запуск |
| `pipeline.rs` | проверенный конвейер до MIR |
| `render.rs`, `diag_log.rs` | вывод диагностик и `BPC_DIAG_LOG` |
| `fixer.rs` | безопасные правки frontend-диагностик, до 8 раундов |
| `formatter.rs` | форматирование по токенам/парсеру, `-w` |
| `tester.rs` | синтетический `main` для `test`-блоков, запуск на host |
| `hlsl.rs`, `hlsl_gpu.rs` | генерация HLSL из `HirPipeline` |
| `explain*.rs` | каталог кодов и тексты `bpc explain` |
| `hybrid.rs` | `emit-llvm`, `run_llvm`, `build_llvm` через `clang -O3 -march=native` |
| `doctor.rs` | самопроверка: сборка PE и ELF из встроенного примера, строка `llvm:` |

## 7. Инварианты

1. Все проходы до бэкенда работают с байтовыми спанами и не печатают ошибки.
2. Диагностика валидируема: `span` у не-`internal`, `help`/`fix` у `error`,
   `trace_id` без `fixes` у `internal`.
3. MIR проходит верификацию до native/LLVM кодогенерации.
4. Каталог `bpc explain` и `ACTIVE_CODES` в `explain_tests.rs` совпадают
   (119 кодов); `AGENTS/ERROR_CODES.md` и таблицы диагностик синхронизированы.
5. Нативный путь не вызывает внешних инструментов; исключение — явный
   LLVM-режим с `clang`.
