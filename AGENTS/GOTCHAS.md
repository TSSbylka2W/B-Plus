# Грабли: на что уже наступали

Каждый пункт проверен на текущем Rust-компиляторе. Не повторяйте.

## Сборка и окружение

- **Тулчейн на Windows.** Используйте
  `cargo +stable-x86_64-pc-windows-gnu ...`; без суффикса Cargo может выбрать
  другой установленный тулчейн. В репозитории нет `rust-toolchain.toml`.
- **Кодировка консоли.** PowerShell может искажать кириллицу и вывод
  диагностик. Перед просмотром: `[Console]::OutputEncoding =
  [Text.Encoding]::UTF8`. Для Python-генераторов документации:
  `$env:PYTHONUTF8=1`.
- **BOM.** Новые и изменённые файлы сохраняйте в UTF-8 **без BOM** (write/edit
  инструменты BOM не добавляют; `Set-Content -Encoding UTF8` в старом
  PowerShell может добавить — проверяйте байты).
- **E2E по умолчанию.** Если не передать `-Bpc`, `run.ps1` ищет
  `target/debug/bpc(.exe)`; для текущего компилятора обычно передают
  `-Bpc .\target\debug\bpc.exe`.
- **Лимиты кода.** `.rs` ≤ 300 строк, функция ≤ 100; `clippy::pedantic` и
  `nursery` включены как `deny`. `#[allow(...)]` не использовать.
- **`unsafe`.** `#![forbid(unsafe_code)]` во всех крейтах, кроме `bpc-sys`, где
  `unsafe` разрешён только для SIMD-интринсиков с `// SAFETY:`. В `bpc-sys`
  свой `[lints]`, а не `workspace = true`, — не «почините» это, не проверив
  сборку.
- **`expect`/`unwrap`.** В продакшене запрещены; в тестах `expect("...")` для
  проверки предусловий встречается и допустим.

## CLI и диагностика

- **Два разных human-рендера.** CLI (`crates/bpc-cli/src/render.rs`) печатает
  `file:start:end: severity[id]: message`, затем только `  help: ...` и
  `  fix [safety]: title`. Библиотечный `bpc-diagnostics::render_human` печатает
  `file:start-end: severity: id: message`, `expected`, `found`, `note ...`.
  Не копируйте библиотечный формат в документацию CLI.
- **Нет файла/спана.** CLI печатает `<unknown>: ` для отсутствующего файла и
  `file: ` для отсутствующего спана (без `start:end`).
- **JSON-диагностика.** Поля: `id`, `severity` (`error|warning|note|help`),
  `stage`, `message`, `file` (строка|null), `span` (`{"start","end"}`|null),
  `expected`, `found`, `help`, `fixes`, `related`, `docs` (массив строк),
  `trace_id`. Нет `schema`, `fingerprint`, `line`/`column`. В `fixes`:
  `edits[].replacement` (не `text`), `safety` только `safe|unsafe` (не
  `suggested`).
- **`Diagnostic::validate`.** Не-`internal` диагностика обязана иметь `span`;
  `error` — `help` или хотя бы один `fix`. `internal` требует `trace_id` и не
  должен нести `fixes`.
- **Слой в `bpc explain` ≠ `stage` диагностики.** Каталог использует `parse`,
  `sema`, `type`, `layout`, `strict`, `frontend`, `hir`, `bir`, `mir`;
  `Diagnostic::Stage` — `lexer|parser|frontend|hir|thir|bir|mir|backend|linker|
  internal`. Не путайте их в тестах и документации.
- **Нет несуществующих флагов.** У `check`/`strict`/`fix` нет `--format`,
  `--max-errors`, `--baseline`, `--save-baseline`, `--dry-run`,
  `--include-suggested`. `--format=human|json|agent` есть только у
  `bpc explain`; `json` и `agent` дают одинаковый JSON `bpc.explain/1`.
- **`bpc explain 301`.** Код можно писать без `E`: `301` → `E0301`. Невалидный
  или неизвестный код — ошибка использования (код 1). `E0000` — заглушка в
  сообщении об ошибке, не активный код.
- **Каталог кодов.** `explain_tests.rs` требует **точного** равенства
  `ACTIVE_CODES` множеству кодов в `explain_*.rs`. Старые коды Zig-эпохи
  (`E0003`, `E0004`, `E0103`, `E0105`, `E0106`, `E0108`, `E0142`,
  `E0203`–`E0209`, `E0211`, `E0901`–`E0904`) в активный набор не входят.
- **`BPC_DIAG_LOG`.** Пишется только при `Err`-выходе из команды (не при
  ненулевом коде возврата дочерней программы `bpc run`). Формат строки:
  `{"ts":<секунды с дробью>,"event":"diagnostic","kind":"diagnostics|usage|io|runtime","args":[...],...}`;
  для `diagnostics` — `"diagnostic":{...}`, для остальных — `"message":"..."`.
  Поля кода возврата нет; ошибки записи журнала игнорируются.

## Поведение команд

- **`bpc check` не генерирует код.** Он доходит до MIR, оптимизации и
  `verify_program`, печатает `ok`. BIR-верификатор `bpc_bir::verify_program`
  существует, но CLI-конвейер его не вызывает — не утверждайте обратное.
- **`bpc strict`** останавливается после строгого чекера, тоже печатает `ok`.
- **`bpc run` и не-host цель.** Код 1 и сообщение
  `cannot run <Target> image on this host`; файл пишется только с `-o`/`--output`
  (до ошибки). Без `-o` образа на диске не остаётся.
- **`bpc run --release` / `bpc build --release`.** Автоматически выбирают LLVM
  (`clang -O3 -march=native`), если `clang` доступен (`BPC_CLANG`, `PATH` или
  стандартные каталоги) и нет явного `--backend`; иначе — native. Debug-режим
  всегда native. Документы не должны обещать LLVM-ускорение без `clang`.
- **LLVM и `--target`.** `bpc run --backend llvm --target linux` на Windows
  отклоняется: `LLVM backend supports only the host target, not Linux`. Без
  `clang` — `LLVM backend requires \`clang\`, but it was not found on PATH or in
  standard locations; set BPC_CLANG`. `--release` с не-host целью или
  freestanding автоматически идёт через native.
- **`bpc doctor`.** Собирает встроенный пример в PE и ELF, проверяет размер
  ≥ 64 байт и печатает строку `llvm: available (<path>)` или
  `llvm: unavailable (release falls back to native)`; образы не исполняет.
- **`bpc test`.** Без `test`-блоков возвращает `no inline tests found`. Каждый
  тест печатает `test <имя> ... ok`; при ненулевом коде возврата —
  `inline tests failed with exit code N` (код 1 у `bpc`).
- **`bpc fix`.** Применяет только `safe`-правки frontend-конвейера, до 8
  раундов. С `-w` перезаписывает файл только если исходник изменился; без `-w`
  печатает результат. Не ждите от него исправления ошибок бэкенда/MIR.
- **`bpc fmt`.** С `-w` пишет файл и ничего не печатает; без `-w` печатает в
  stdout. Синтаксис проверяется парсером до форматирования.
- **`bpc dll`.** Формат Windows PE32+ DLL; по умолчанию выход
  `<input>.dll`, экспорты — `export fn` и `-exports a,b` (флаг также
  `--exports`, `--exports=...`).

## Бэкенд и платформы

- **Windows импортирует две DLL.** Не только `kernel32.dll`, но и
  `ws2_32.dll` (всего 37 функций: 18 + 19). Утверждение «только kernel32»
  устарело.
- **ABI различается.** PE/DLL — Win64 (`rcx`, `rdx`, `r8`, `r9` + shadow space),
  ELF — SysV (`rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9`). Не пишите «Win64 на обеих
  платформах».
- **PE без ASLR.** `DYNAMIC_BASE` выключен, релокаций нет; база
  `0x140000000`, один раздел `.text` RVA `0x1000`.
- **ELF статический.** Один `PT_LOAD` с `R|W|X` по `0x400000`, код с offset
  `0x100`, без `PT_INTERP`/libc; `exit` — raw syscall 60.
- **Linux-цель на Windows не исполняется.** E2E проверяет образ структурно
  (`Test-ElfImage`), а не запускает его. Не пытайтесь «запустить ELF» на
  Windows и не считайте это багом `bpc`.
- **LLVM-кейсы без `clang`.** E2E не пропускает их: вызывает `emit-llvm` и
  проверяет маркеры IR. Раннер ищет `clang` только в `PATH` (не в `BPC_CLANG`
  и не в стандартных каталогах), поэтому при `clang` вне `PATH` LLVM-кейсы
  E2E проверяются по маркерам IR, а `bpc run --release` всё равно использует
  `bpc-llvm`.

## E2E и документация

- **Счётчики E2E.** В `tests/e2e/cases.txt` 79 кейсов. 3 Windows-only
  (`threads`, `atomics`, `thread_pool`) пропускаются на `-Target linux`;
  остальные 76 выполняются (из них 2 — LLVM-режим, 1 — freestanding). На
  Windows-цели идут все 79. Кейс `ffi_forbidden` проверяет `E0450` на обеих
  целях.
- **Формат `cases.txt`:**
  `name|source|expected[|stdin[|expected-exit[|targets[|mode]]]]`.
  Шестое поле — список целей через запятую (`windows`), седьмое — `llvm` или
  `freestanding`. Пустые поля сохраняют разделители: `||0||llvm`.
- **`targets` фильтрует, а не выбирает режим.** Если в 6-м поле `windows`, а
  раннер запущен с `-Target linux`, строка просто пропускается (`continue`).
- **Legacy-документы.** `CHANGELOG.md`, `releases/`, `benchmarks/RESULTS.md`,
  `docs/defense/*` содержат исторические сведения Zig-эпохи. Не переписывайте
  историю, но и не выдавайте её за текущее поведение; актуальные источники —
  `README.md`, `AGENTS/`, `docs/language/`, `docs/ROADMAP.md`.
