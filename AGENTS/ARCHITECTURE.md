# Архитектура компилятора `bpc`

## 1. Конвейер как композиция проходов

Обозначим множества: `Src` — файлы `.bplus`, `AST` — дерево после парсинга,
`Res` — результат разрешения имён, `Chk` — `CheckedProgram`, `SA` —
`StrictAnalysis`, `HIR`, `BIR`, `MIR` — промежуточные представления,
`Img` — байты PE/ELF/DLL, `LL` — текст LLVM IR. Основной путь:

```text
compile : Src ⇀ Img
compile = emit_native ∘ verify_MIR ∘ optimize ∘ lower_MIR ∘ lower_BIR
        ∘ lower_HIR ∘ strict ∘ typecheck ∘ resolve ∘ load
```

Каждый проход — частичная функция `f : X ⇀ Y × Diag*`: либо результат и
пустой список диагностик, либо список ошибок. Частичность реализована
`Result<T, Vec<Diagnostic>>`; проходы не печатают и не завершают процесс.

| № | Проход | Модуль | Вход → выход |
|---|--------|--------|--------------|
| 1 | Загрузка и парсинг | `bpc-parser::load_program` | `Src → AST` |
| 2 | Разрешение имён | `bpc-resolver::resolve_program` | `AST → Res` |
| 3 | Типы, займы, раскладка | `bpc-typecheck::check_program` | `(AST, Res) → Chk` |
| 4 | Строгий анализ | `bpc-strict::check_strict_with_analysis` | `(AST, Res, Chk) → SA` |
| 5 | HIR | `bpc-hir::lower_program_with_proven_indices` | `(AST, Res, Chk, SA) → HIR` |
| 6 | BIR | `bpc-bir::lower_program` | `(HIR) → BIR` |
| 7 | MIR | `bpc-mir::lower_program` | `(HIR, BIR) → MIR` |
| 8 | Оптимизация | `bpc-mir::optimize_program` | `MIR → MIR` |
| 9 | Верификация MIR | `bpc-mir::verify_program` | `MIR → ok | E0701/E0702` |
| 10a | Нативный кодоген | `bpc-backend` | `MIR → Img` |
| 10b | LLVM IR | `bpc-llvm::emit` | `MIR → LL` |
| 10c | Компиляция LLVM IR | `bpc-llvm::driver::compile_ir` | `LL → Img` (`clang -O3 -march=native -x ir`) |

Точки остановки задаются командами:

```text
bpc strict : шаг 4
bpc check  : шаги 1–9 (без шага 10)
bpc run/build : шаги 1–10
bpc hir/bir/ir : шаги до 5/6/7 + печать
```

`bpc check` не вызывает кодогенератор; `bpc strict` не строит IR.
BIR-верификатор `bpc_bir::verify_program` в CLI-конвейер не включён;
он вызывается только тестами.

## 2. Разбиение на крейты

Зависимости образуют DAG: `bpc-cli` — единственный корень, связывающий
библиотечные крейты.

```text
bpc-source ─┐
bpc-lexer ──┼─▶ bpc-parser ─▶ bpc-resolver ─▶ bpc-typecheck ─▶ bpc-strict
bpc-diagnostics ─────────────────────────────────────────────────────┘
                 bpc-parser ─▶ bpc-hir ─▶ bpc-bir ─▶ bpc-mir
bpc-mir ─▶ bpc-backend
bpc-mir ─▶ bpc-llvm ─▶ bpc-cli
```

| Крейт | Ответственность | Зависит от внешних крейтов |
|-------|-----------------|----------------------------|
| `bpc-diagnostics` | `Diagnostic`, `ByteSpan`, `Severity`, `Stage`, `Edit`/`Fix`, `apply_edits`, рендер | нет |
| `bpc-source` | `SourceFile`, `SourceMap`, `LineIndex` | нет |
| `bpc-lexer` | токенизация | нет |
| `bpc-parser` | AST, парсер, `load_program`, десугаринг обобщений/трейтов/derive | нет |
| `bpc-resolver` | имена, области, импорты, `DefId`/`ScopeId` | нет |
| `bpc-typecheck` | типы, вывод, borrow checker, `match`, layout, const-eval | нет |
| `bpc-strict` | правила `E04xx`/`E05xx`, интервалы, ресурсы, PLAN/pipeline | нет |
| `bpc-hir` | HIR, дескрипторы `pipeline` | нет |
| `bpc-bir` | BIR, PLAN-машина, верификатор | нет |
| `bpc-mir` | MIR, оптимизации, верификатор | нет |
| `bpc-llvm` | LLVM IR, аннотации, вызов `clang` | нет |
| `bpc-backend` | x64-кодоген, PE32+/ELF64/DLL, встроенные рантаймы | нет |
| `bpc-vm` | байткод-VM для тестов семантики | нет |
| `bpc-proto` | протокольные типы IP/TCP/UDP/HTTP/WebSocket | нет |
| `bpc-sys` | сокеты, IOCP/epoll/io_uring, SIMD-обёртки | нет |
| `bpc-cli` | бинарник `bpc`, команды, форматтер, фиксер, `explain`, `hlsl`, `graph` | нет |

В workspace нет внешних крейтов: `Cargo.lock` содержит только 16 `bpc-*`.
Внешние зависимости отсутствуют и в `bpc-sys`.

## 3. Выбор кодогенератора

Пусть `rel` — флаг `--release`, `tgt` — цель, `host` — платформа сборки
`bpc`, `clang` — предикат «`clang` найден и исполним», `b` — явный
`--backend`.

```text
release_llvm ⇔ rel ∧ (b = none) ∧ (tgt = host) ∧ clang
native       ⇔ ¬release_llvm
llvm_required ⇔ (b = llvm)
```

- `b = llvm` требует `clang`: при отсутствии возвращается ошибка
  `LLVM backend requires \`clang\`...`; не-host цель и freestanding
  отклоняются (`LLVM backend supports only the host target, not <Target>`).
- `b = native` всегда выбирает `bpc-backend`.
- Debug (`¬rel`) всегда использует `bpc-backend`.
- `--release` без `clang`, с не-host целью или с `--freestanding`
  автоматически идёт через `bpc-backend`.

Поиск `clang` в `crates/bpc-llvm/src/driver.rs` имеет порядок:
`BPC_CLANG` → `PATH` → стандартные каталоги (`C:\tools\llvm-mingw\bin`,
`C:\Program Files\LLVM\bin`, `C:\Program Files (x86)\LLVM\bin`,
`/usr/bin` и др.), после чего проверяется `clang --version`.

## 4. PLAN и `pipeline`

`state`-машины понижаются в BIR/MIR и исполняются общим бэкендом наравне
с `fn`: состояние — набор переменных, переход — терминатор/вызов
обработчика, `fire` — событие. `pipeline` не исполняется на CPU:
`bpc-hir` строит `HirPipeline` (ресурсы и проходы), `bpc-cli::hlsl`
печатает HLSL. Для `pipeline` проверяются раскладка ресурсов
(`E0325`–`E0327`), отсутствие аллокаций (`E0513`) и лимиты стека/ресурсов
(`E0426`).

## 5. Диагностика как значение

Диагностика — структура данных:

```text
Diagnostic = {
  id : Code, severity : error|warning|note|help, stage : Stage,
  message : Text, file : Option<Path>, span : Option<ByteSpan>,
  expected : Option<Text>, found : Option<Text>, help : Option<Text>,
  fixes : List<Fix>, related : List<Related>, docs : List<Url>,
  trace_id : Option<Id>
}
```

Предикат валидности `Diagnostic::validate`:

```text
stage ≠ internal ⇒ span ≠ none
severity = error ⇒ help ≠ none ∨ fixes ≠ ∅
stage = internal ⇒ trace_id ≠ none ∧ fixes = ∅
```

Сортировка детерминирована ключом

```text
key(d) = (file(d) ?? "", start(span(d)) ?? 0, id(d))
```

CLI-рендер (`crates/bpc-cli/src/render.rs`):

```text
{file}:{start}:{end}: {severity}[{id}]: {message}
  help: {help}
  fix [{safety}]: {title}
```

Библиотечный `bpc-diagnostics::render_human` использует другой формат
(`{file}:{start}-{end}: {severity}: {id}: {message}` плюс все поля); их
нельзя смешивать в документации и тестах. `BPC_DIAG_LOG` пишет JSONL
только при `Err`-выходе команды; ошибки записи журнала игнорируются.

## 6. Целевые платформы и рантаймы

| Свойство | Windows | Linux |
|----------|---------|-------|
| Формат | PE32+ `.exe`/`.dll` | ELF64 `ET_EXEC`, статический |
| Соглашение вызовов | Win64: `rcx, rdx, r8, r9` + shadow space | SysV: `rdi, rsi, rdx, rcx, r8, r9` |
| База образа | `0x140000000` | `0x400000` |
| Импорты | `kernel32.dll` (18 функций), `kernelbase.dll` (3), `ws2_32.dll` (19) | нет |
| Сисколлы | через WinAPI | raw `syscall` |
| ASLR/reloc | выключены | неприменимо (`ET_EXEC`) |

Форматы пишутся кодом `bpc-backend` (`pe.rs`, `elf.rs`,
`codegen_pe.rs`, `codegen_dll.rs`, `codegen_free.rs`); внешний ассемблер и
линкер не используются. Freestanding-цель `x86_64-none` строит образ без
импортов и сисколлов (ELF64 либо `--flat`) с базой `--base` и точкой входа
`--entry`.

## 7. Инварианты реализации

1. Типы возврата функций известны до понижения тел: рекурсия и
   forward-вызовы разрешаются на этапе `typecheck`.
2. MIR-верификатор запускается в CLI до любого кодогенератора; его
   падение — дефект frontend/lowering, а не пользовательской программы.
3. Все проходы до бэкенда работают с байтовыми спанами и не печатают
   ошибки; человекочитаемый текст создаётся только рендером.
4. `diagnostics.validate` выполнен для каждой диагностики, выдаваемой
   проходами.
5. Множество активных кодов `bpc explain` совпадает с `ACTIVE_CODES` в
   `explain_tests.rs` (119 кодов); `AGENTS/ERROR_CODES.md` и таблицы
   `docs/language[/en]/diagnostics.md` синхронизированы.
6. Нативный путь не запускает внешних процессов; исключение — явный
   LLVM-режим, вызывающий `clang`.
7. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
   -- -D warnings`, `cargo test --workspace` и E2E обеих целей остаются
   зелёными после каждой правки.
