# Команды: сборка, тесты, запуск, отладка

Все команды выполняются из `C:\B-Plus`, если не указано иное. Текущий
компилятор — Rust-workspace в `crates/`; `build.ps1` и `zig/` относятся к
устаревшей Zig-реализации.

## Быстрая шпаргалка

| Задача | Команда |
|--------|---------|
| Собрать `bpc` (debug) | `cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli` |
| Собрать `bpc` (release) | `cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release` |
| Unit-тесты + уроки | `cargo +stable-x86_64-pc-windows-gnu test --workspace` |
| Форматирование | `cargo +stable-x86_64-pc-windows-gnu fmt --all` |
| Clippy | `cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings` |
| E2E (Windows) | `powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe` |
| E2E (Linux-цель) | `powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe` |
| Запустить пример | `.\target\debug\bpc.exe run examples\hello.bplus` |
| Проверить без кодогена | `.\target\debug\bpc.exe check examples\stage9_unified.bplus` |
| Самодиагностика | `.\target\debug\bpc.exe doctor` |
| Версия | `.\target\debug\bpc.exe --version` |

На Linux используется `cargo` без `+stable-x86_64-pc-windows-gnu`; бинарник —
`./target/debug/bpc`.

## Сборка Rust-компилятора

Workspace: `Cargo.toml`, 16 крейтов в `crates/`, edition 2024, версия
`1.0.0-dev`. Отдельный `rust-toolchain.toml` не требуется; используйте
установленный stable (на Windows в этой среде —
`stable-x86_64-pc-windows-gnu`).

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
.\target\debug\bpc.exe --version
```

Release-сборка:

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

## Проверки качества

```powershell
cargo +stable-x86_64-pc-windows-gnu fmt --all
cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
cargo +stable-x86_64-pc-windows-gnu test --workspace
```

`cargo test --workspace` включает unit-тесты всех крейтов и интеграционные
уроки `tests/lessons/` (14 исходников, каждый должен быть отклонён с ожидаемым
кодом диагностики).

## `bpc` — команды компилятора

```text
bpc run <file> [--target windows|linux] [-o <output>] [--backend native|llvm] [--release]
bpc emit-llvm <file> [-o <output.ll>]
bpc check <file>
bpc strict <file>
bpc test <file>
bpc ir <file>
bpc hir <file>
bpc bir <file>        # псевдоним: bpc bpl <file>
bpc cfg <file>
bpc dom <file>
bpc loops <file>
bpc fmt <file> [-w|--write]
bpc fix <file> [-w|--write]
bpc explain <code> [--format=human|json|agent]
bpc dll <file> [-o <output.dll>] [-exports a,b]
bpc hlsl <file> [-o <output.hlsl>]
bpc doctor
bpc --version
bpc --help
```

### `bpc run`

Главная команда. Собирает образ для host-цели (или указанной `--target`) и
запускает его, только если цель совпадает с хостом.

```powershell
.\target\debug\bpc.exe run examples\hello.bplus
.\target\debug\bpc.exe run examples\hello.bplus --target linux -o build\hello.elf
.\target\debug\bpc.exe run examples\stage9_unified.bplus --backend native
.\target\debug\bpc.exe run examples\stage9_unified.bplus --backend llvm
```

Что происходит: чтение `.bplus` и импортов → AST → resolver → typecheck →
strict → HIR → BIR → MIR (оптимизация + verify) → native PE/ELF или LLVM IR.
`--release` выбирает LLVM-бэкенд, только если `clang` есть в `PATH` и
`--backend` не задан явно; иначе используется native. Явный `--backend llvm`
всегда требует `clang`.

Для не-host цели `bpc run` не запускает образ: с `-o`/`--output` файл
записывается, затем возвращается ошибка `cannot run <Target> image on this host`
(код 1); без `-o` файл не пишется, ошибка та же. Это ожидаемое поведение, а не
сбой компиляции. `--backend llvm` поддерживает только host-цель (иначе
`LLVM backend supports only the host target, not <Target>`).

### `bpc check` и `bpc strict`

`check` проходит парсер и импорты, resolver, typecheck, strict, HIR, BIR, MIR,
оптимизацию и верификацию MIR без кодогенерации; `strict` останавливается после
строгого чекера. Обе команды печатают `ok` и выходят с кодом `0` при успехе.
BIR-верификатор `bpc_bir::verify_program` существует и тестируется отдельно, но
CLI-конвейер его не вызывает. Флагов `--format`, `--max-errors`, `--baseline` у
этих команд нет.

```powershell
.\target\debug\bpc.exe check examples\stage9_unified.bplus
.\target\debug\bpc.exe strict examples\basics.bplus
```

### `bpc emit-llvm`

Понижает программу до MIR и печатает аннотированный LLVM IR (`noalias`,
`!alias.scope` для анализа памяти). Без `-o` пишет в stdout.

```powershell
.\target\debug\bpc.exe emit-llvm examples\stage9_unified.bplus -o stage9.ll
```

### `bpc test`

Компилирует и запускает встроенные блоки `test "имя" { ... }` из `.bplus`.
Если блоков `test` нет, команда возвращает ошибку `no inline tests found`.
Каждый тест печатает `test <имя> ... ok`; при ненулевом коде возврата
дочернего образа — `inline tests failed with exit code N` (код 1 у `bpc`).

```powershell
.\target\debug\bpc.exe test examples\inline_tests.bplus
```

### Дампы IR и графов MIR

| Команда | Что показывает |
|---------|----------------|
| `bpc hir <file>` | HIR |
| `bpc bir <file>` / `bpc bpl <file>` | BIR |
| `bpc ir <file>` | MIR после оптимизации |
| `bpc cfg <file>` | CFG MIR |
| `bpc dom <file>` | доминаторы MIR |
| `bpc loops <file>` | естественные циклы MIR |

### `bpc fmt`

Форматирует исходник по токенам: 4 пробела на уровень, пробелы вокруг
операторов, пустые блоки `{}`, `} else {`, однострочные заголовки `for`;
комментарии сохраняются, синтаксис проверяется парсером до форматирования. Без
`-w` печатает результат в stdout; с `-w`/`--write` записывает файл и ничего не
печатает.

### `bpc fix`

Применяет только безопасные (`safe`) правки из диагностик frontend-конвейера и
повторяет проверку до 8 раундов. Поддерживаются вставка пропущенных `)`, `]`,
`}`, удаление недостижимых операторов и ветвей `match`, добавление `mut` к
`let`-привязке, в которую идёт запись. Без `-w` печатает исправленный исходник;
с `-w`/`--write` перезаписывает файл, только если исходник изменился.
Ошибки MIR/бэкенда `bpc fix` не исправляет.

### `bpc explain`

Печатает карточку кода из каталога (синхронизирован с `AGENTS/ERROR_CODES.md`):
заголовок, слой каталога, шаблон сообщения, подсказку, пример. Код можно
указывать как `E0301`, `e0301` или `301`; неизвестный или невалидный код —
ошибка использования. `--format=human` (по умолчанию) печатает текст;
`--format=json` и `--format=agent` дают одинаковый JSON (`bpc.explain/1`) с
полями `schema`, `id`, `title`, `stage`, `message`, `help`, `example`, `docs`.
Всего 98 активных кодов. Это единственная команда с флагом `--format`.

### `bpc dll`

Собирает PE32+ DLL формата Windows на любом хосте (эксплуатировать её можно
только на Windows): `DllMain`-заглушка возвращает 1, таблица экспорта —
`export fn` плюс `-exports`/`--exports`; по умолчанию `<input>.dll`, имя модуля
берётся из имени выходного файла.

```powershell
.\target\debug\bpc.exe dll examples\hello.bplus -o hello.dll -exports bplus_start
```

### `bpc hlsl`

Генерирует HLSL из `pipeline`-описания (ресурсы `input`/`transient`/`output`/
`texture*`/`structured`, проходы, `dispatch`, `#include`, `tN`/`uN`). Без `-o`
печатает в stdout.

### `bpc doctor`

Самопроверка компилятора и бэкендов: собирает один встроенный исходник в PE и
ELF, проверяет, что образы созданы и имеют размер не меньше 64 байт, печатает
строки о версии, хосте, целях, конвейере и self-test. Образы не исполняются,
внешние инструменты (`clang` и т. п.) не проверяются.

## E2E-тесты

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

Параметры раннера:

- `-Target host|windows|linux` — по умолчанию `host`;
- `-Bpc <path>` — путь к компилятору. По умолчанию раннер ищет legacy-бинарь
  `zig/zig-out/bin/bpc`, поэтому для текущего Rust-компилятора `-Bpc`
  обязателен.

Кейсы лежат в `tests/e2e/cases.txt`:

```text
name|source|expected[|stdin[|expected-exit[|targets[|mode]]]]
```

Шестое поле — список целей через запятую (сейчас только `windows` у 4
Windows-only кейсов `ffi`, `threads`, `callbacks`, `atomics`); седьмое поле —
`llvm` у 2 кейсов (`stage6_llvm_hybrid`, `stage9_unified_llvm`). Пустые поля
сохраняют разделители, например `||0||llvm`.

Счётчики: в `cases.txt` 62 кейса. На Windows-цели выполняются все 62; на
Linux-цели 4 Windows-only строки пропускаются, остальные 58 выполняются (из них
2 LLVM-режима). На Windows-хосте Linux-образы не исполняются: раннер вызывает
`bpc run ... --target linux -o <tmp>` и проверяет, что команда вернула код 1 с
сообщением `cannot run`, а файл прошёл структурную проверку `Test-ElfImage`
(ELF64, little-endian, `ET_EXEC`, `EM_X86_64`, program headers, `e_entry`
внутри загружаемого сегмента). Для кейса с ненулевым ожидаемым кодом возврата
(`bounds_fail`) раннер принимает также compile-time отказ: ожидаемый код и
диагностика `error[E....]` без созданного образа. Для LLVM-кейсов при наличии
`clang` раннер
запускает `bpc run --backend llvm`; без `clang` — `bpc emit-llvm` и проверяет
маркеры IR (`target triple =`, `define i32 @main`, `@bpc_rt_`, `nounwind
willreturn`, `!range`, `noalias`, `alias.scope`).

## Переменные окружения

| Переменная | Значение | Назначение |
|------------|----------|------------|
| `BPC_DIAG_LOG` | путь к файлу | JSONL-журнал неуспешных вызовов `bpc` |
| `GITLAB_TOKEN` | токен | Для legacy-скриптов синхронизации |

## Legacy Zig-инструменты

Следующее относится к старой Zig-реализации и оставлено как история:
`build.ps1`, `bpc.bat`, `zig/`, `.gitlab-ci.yml`, `tools/bootstrap.ps1`,
`tools/build_runtime.ps1`, `tools/dump_elf.ps1`, `tools/dump_exe_elf.ps1` и
остальные скрипты в `tools/`. Не используйте их как инструкцию для текущего
компилятора; `.toolchain/` в корне репозитория отсутствует.

## Коды возврата `bpc`

| Код | Значение |
|-----|----------|
| 0 | успех |
| 1 | ошибка использования, компиляции или проверки; провал `bpc test` |
| другое | код завершения скомпилированной программы (`bpc run`) |
