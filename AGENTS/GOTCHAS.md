# Известные ловушки

Каждый пункт проверен на текущем компиляторе. Ниже — что нарушает
инвариант и как это обнаруживается.

## 1. Сборка и окружение

- **Тулчейн Windows.** Использовать
  `cargo +stable-x86_64-pc-windows-gnu ...`: без суффикса Cargo может
  выбрать другой установленный тулчейн. `rust-toolchain.toml` в репозитории
  нет.
- **Кодировка консоли.** PowerShell искажает кириллицу и вывод диагностик.
  Перед просмотром:
  `[Console]::OutputEncoding = [Text.Encoding]::UTF8`; для Python-скриптов
  генерации документации — `$env:PYTHONUTF8=1`.
- **BOM.** Файлы только UTF-8 без BOM. `Set-Content -Encoding UTF8` в старом
  PowerShell может добавить BOM — проверять байты.
- **Лимиты кода.** `.rs` ≤ 300 строк, функция ≤ 100;
  `clippy::pedantic`/`nursery` — `deny`; `#[allow(...)]` запрещён.
- **`unsafe`.** `#![forbid(unsafe_code)]` во всех крейтах, кроме `bpc-sys`,
  где `unsafe` разрешён только для SIMD-интринсиков с `// SAFETY:`. В
  `bpc-sys` собственный `[lints]`, а не `workspace = true`.
- **`expect`/`unwrap`.** В продакшене запрещены; в тестах `expect("...")`
  допустим.

## 2. Диагностика

- **Два human-рендера.** CLI (`crates/bpc-cli/src/render.rs`):
  `file:start:end: severity[id]: message`, затем только `  help: ...` и
  `  fix [safety]: title`. Библиотечный
  `bpc-diagnostics::render_human`: `file:start-end: severity: id: message`,
  `expected`, `found`, `note ...`. Форматы не смешивать.
- **Нет файла/спана.** CLI печатает `<unknown>: ` при отсутствии файла и
  `file: ` при отсутствии спана (без `start:end`).
- **JSON.** Поля: `id`, `severity` (`error|warning|note|help`), `stage`,
  `message`, `file` (строка|null), `span` (`{"start","end"}`|null),
  `expected`, `found`, `help`, `fixes`, `related`, `docs` (массив строк),
  `trace_id`. Нет `schema`, `fingerprint`, `line`/`column`. В `fixes`:
  `edits[].replacement` (не `text`), `safety ∈ {safe, unsafe}` (не
  `suggested`).
- **`Diagnostic::validate`.** Для не-`internal` обязателен `span`;
  `error` несёт `help` или хотя бы один `fix`; `internal` требует
  `trace_id` и не несёт `fixes`.
- **Слой `explain` ≠ `stage`.** Каталог: `parse`, `sema`, `type`, `layout`,
  `strict`, `frontend`, `hir`, `bir`, `mir`. `Diagnostic::Stage`: `lexer`,
  `parser`, `frontend`, `hir`, `thir`, `bir`, `mir`, `backend`, `linker`,
  `internal`.
- **Несуществующие флаги.** У `check`/`strict`/`fix` нет `--format`,
  `--max-errors`, `--baseline`, `--save-baseline`, `--dry-run`,
  `--include-suggested`. `--format=human|json|agent` есть только у
  `bpc explain`; `json` и `agent` дают один JSON `bpc.explain/1`.
- **`bpc explain 301`.** Код можно писать без `E`: `301` → `E0301`.
  Неизвестный/невалидный код — ошибка использования (код 1). `E0000` —
  заглушка в сообщении об ошибке, не активный код.
- **Каталог.** `explain_tests.rs` требует точного равенства `ACTIVE_CODES`
  множеству кодов в `explain_*.rs`. Выведены: `E0003`, `E0004`, `E0103`,
  `E0105`, `E0106`, `E0108`, `E0142`, `E0203`–`E0209`, `E0211`,
  `E0901`–`E0904`.
- **`BPC_DIAG_LOG`.** Пишется только при `Err`-выходе команды (не при
  ненулевом коде дочерней программы `bpc run`). Строка:
  `{"ts":<секунды с дробью>,"event":"diagnostic","kind":"diagnostics|usage|io|runtime","args":[...],...}`;
  для `diagnostics` — `"diagnostic":{...}`, иначе `"message":"..."`. Поля
  кода возврата нет; ошибки записи игнорируются.

## 3. Поведение команд

- **`bpc check`** доходит до MIR, оптимизации и `verify_program`, печатает
  `ok`; код не генерирует. `bpc_bir::verify_program` существует, но
  CLI-конвейер его не вызывает.
- **`bpc strict`** останавливается после строгого чекера, печатает `ok`.
- **`bpc run` с не-host целью** — код 1, `cannot run <Target> image on this
  host`; файл пишется только с `-o`/`--output` (до ошибки), без `-o` образа
  на диске не остаётся.
- **`--release`** выбирает LLVM (`clang -O3 -march=native`), если `clang`
  доступен (`BPC_CLANG`, `PATH`, стандартные каталоги) и `--backend` не
  задан; иначе native. Debug всегда native. Не обещать LLVM-ускорение без
  `clang`.
- **LLVM и `--target`.** `bpc run --backend llvm --target linux` на Windows
  отклоняется: `LLVM backend supports only the host target, not Linux`. Без
  `clang` — `LLVM backend requires \`clang\`, but it was not found on PATH or
  in standard locations; set BPC_CLANG`.
- **`bpc doctor`** собирает PE и ELF из встроенного примера, проверяет
  размер ≥ 64 байт, печатает `llvm: available (<path>)` или
  `llvm: unavailable (release falls back to native)`; образы не исполняет.
- **`bpc test`** без `test`-блоков — `no inline tests found`. Каждый тест
  печатает `test <имя> ... ok`; при ненулевом коде возврата —
  `inline tests failed with exit code N`, код `bpc` 1.
- **`bpc fix`** применяет только `safe`-правки frontend-конвейера, до 8
  раундов. С `-w` перезаписывает файл только при изменении; без `-w`
  печатает результат. Ошибки бэкенда/MIR не исправляет.
- **`bpc fmt`** с `-w` пишет файл молча; без `-w` печатает в stdout.
  Синтаксис проверяется парсером до форматирования.
- **`bpc dll`** — PE32+ DLL; выход по умолчанию `<input>.dll`, экспорты —
  `export fn` и `-exports a,b` (`--exports`, `--exports=...`).

## 4. Бэкенд и платформы

- **Три DLL, а не две.** `kernel32.dll` (18), `kernelbase.dll` (3),
  `ws2_32.dll` (19): всего 40 слотов, `DESCRIPTOR_SIZE=80`, `IAT_SIZE=320`.
  Утверждения «только kernel32», «16 + 19», «descriptor 60», «IAT 280/296»
  устарели.
- **ABI различается.** PE/DLL — Win64 (`rcx, rdx, r8, r9` + shadow space),
  ELF — SysV (`rdi, rsi, rdx, rcx, r8, r9`). «Win64 на обеих платформах» —
  ошибка.
- **PE без ASLR.** `DYNAMIC_BASE` выключен, релокаций нет; база
  `0x140000000`, один раздел `.text` с RVA `0x1000`.
- **ELF статический.** Один `PT_LOAD` с `R|W|X` по `0x400000`, код с offset
  `0x100`, без `PT_INTERP`/libc; `exit` — raw syscall 60.
- **ELF на Windows не исполняется.** E2E проверяет структуру
  (`Test-ElfImage`), а не запускает образ.
- **LLVM-кейсы E2E без `clang`.** Раннер ищет `clang` только в `PATH`
  (не в `BPC_CLANG` и не в стандартных каталогах). Если `clang` вне `PATH`,
  E2E вызывает `bpc emit-llvm` и проверяет маркеры IR, а
  `bpc run --release` всё равно использует `bpc-llvm`.

## 5. E2E и документация

- **Счётчики.** `tests/e2e/cases.txt`: 79 кейсов. 3 Windows-only
  (`threads`, `atomics`, `thread_pool`) пропускаются на `-Target linux`;
  остальные 76 выполняются (2 LLVM, 1 freestanding). На Windows идут все 79.
  `ffi_forbidden` проверяет `E0450` на обеих целях.
- **Формат `cases.txt`:**
  `name|source|expected[|stdin[|expected-exit[|targets[|mode]]]]`.
  6-е поле — цели через запятую (`windows`), 7-е — `llvm` или
  `freestanding`. Пустые поля сохраняют разделители: `||0||llvm`.
- **`targets` фильтрует, а не выбирает режим.** Строка с `windows` при
  `-Target linux` пропускается (`continue`).
- **Временные файлы E2E.** Раннер пишет их в `target/e2e-tmp` и
  перенаправляет туда `TMP`/`TEMP`. Защитник Windows должен иметь
  исключения для `C:\B-Plus` и `C:\B-Plus\target\e2e-tmp`, иначе запуск
  свежих `.exe` блокируется (`os error 225`). Это ограничение окружения, а
  не дефект генератора.
- **Исторические документы.** `CHANGELOG.md` и `docs/defense/*` содержат
  сведения ранних эпох. История не переписывается, но и не выдаётся за
  текущее поведение; актуальные источники — `README.md`, `AGENTS/`,
  `docs/language/`, `docs/ROADMAP.md`, `docs/FORMAL.md`.
