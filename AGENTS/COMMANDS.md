# Команды: сборка, тесты, запуск, отладка

Все команды выполняются из `C:\B-Plus`, если не указано иное.

## Быстрая шпаргалка

| Задача | Команда |
|--------|---------|
| Собрать компилятор | `powershell -ExecutionPolicy Bypass -File build.ps1 build` |
| Собрать + unit-тесты | `powershell -ExecutionPolicy Bypass -File build.ps1 test` |
| Полная проверка | `powershell -ExecutionPolicy Bypass -File build.ps1 check` |
| Самодиагностика | `powershell -ExecutionPolicy Bypass -File build.ps1 doctor` |
| E2E (Windows) | `powershell -ExecutionPolicy Bypass -File build.ps1 e2e` |
| E2E (Linux-образы) | `powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux` |
| Запустить пример | `.\zig\zig-out\bin\bpc.exe run examples\hello.b+` |
| Запустить пример на Linux | `.\zig\zig-out\bin\bpc.exe run examples\hello.b+ --target linux` |
| Дамп ELF-объекта | `powershell -ExecutionPolicy Bypass -File tools\dump_elf.ps1 -Path file.o` |
| Дамп ELF-исполняемого | `powershell -ExecutionPolicy Bypass -File tools\dump_exe_elf.ps1 -Path file` |
| Проверить зависимости | `powershell -ExecutionPolicy Bypass -File tools\check_dependencies.ps1 -Path file.exe` |

## `build.ps1`

Главный скрипт. Сам находит Zig в `.toolchain\zig`, добавляет его в `PATH`
и падает с ненулевым кодом при любой ошибке.

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 [task] [args]
```

| Task | Что делает |
|------|-----------|
| `build` (по умолчанию) | `zig build`; результат `zig\zig-out\bin\bpc.exe` |
| `test` | `zig build` + `zig build test` |
| `doctor` | запускает `bpc doctor` |
| `e2e` | Windows E2E + Linux-проверка образов |
| `check` | build + test + doctor + E2E Windows + E2E Linux |
| `run <file.b+>` | собирает и запускает один файл через `bpc run` |

Ожидаемый вывод `check`:

```
B+ Compiler Health Check
-------------------------
Runtime      PASS
Linker       PASS (native COFF to PE writer, ELF64 writer)
Parser       PASS
HIR          PASS
THIR         PASS
BIR          PASS
MIR          PASS
x64          PASS
Compiler stability: OK
[ OK ] hello
[ OK ] fib
[ OK ] fizzbuzz
[ OK ] lock
[ OK ] counter
[ OK ] guard
[ OK ] body
[ OK ] basics

8 passed, 0 failed
[ OK ] hello (linux image verified)
[ OK ] fib (linux image verified)
[ OK ] fizzbuzz (linux image verified)
[ OK ] lock (linux image verified)
[ OK ] counter (linux image verified)
[ OK ] guard (linux image verified)
[ OK ] body (linux image verified)
[ OK ] basics (linux image verified)

8 passed, 0 failed
ALL CHECKS PASSED
```

## Прямые команды Zig

```powershell
$env:PATH = "C:\B-Plus\.toolchain\zig;" + $env:PATH
cd C:\B-Plus\zig

zig build                 # собрать bpc
zig build test            # unit-тесты
zig build runtime         # пересобрать minrt.obj (Windows)
zig build runtime-linux   # пересобрать linuxrt.obj (Linux)
zig build -Doptimize=ReleaseFast
```

`zig build runtime` и `runtime-linux` нужны только при изменении рантаймов.
Результат копируется в `zig\src\runtime\*.obj` и вшивается в `bpc` при
следующей сборке.

Полная очистка:

```powershell
cd C:\B-Plus\zig
Remove-Item -Recurse -Force .zig-cache, zig-out
..\.toolchain\zig\zig.exe build
```

## `bpc` — команды компилятора

```
bpc dll    <input.b+> [-o <output.dll>] [-exports <n1,n2,...>]
bpc run    <input.b+> [-o <output>] [--target windows|linux]
bpc test   <test.bpt>
bpc hlsl   <input.b+> [-o <output.hlsl>]
bpc ir     <pipeline.b+>
bpc cfg    <pipeline.b+>
bpc dom    <pipeline.b+>
bpc loops  <pipeline.b+>
bpc bpl    <input.b+>
bpc mir    <input.b+>
bpc link   <input.obj> -o <output.exe>
bpc check  <input.b+>
bpc doctor
```

### `bpc run`

Главная команда для `.b+`.

```powershell
.\zig\zig-out\bin\bpc.exe run examples\hello.b+
.\zig\zig-out\bin\bpc.exe run examples\fib.b+ --target linux
.\zig\zig-out\bin\bpc.exe run examples\fizzbuzz.b+ -o build\fizzbuzz.exe
```

Что происходит:

1. читается `.b+`, снимается UTF-8 BOM;
2. парсинг в AST;
3. sema: имена, встроенные функции, типы;
4. верифицированный пайплайн: HIR → THIR → BIR;
5. BIR → MIR (`bir/lowering/cpu.zig`);
6. верификаторы HIR/THIR/BIR и MIR-верификатор;
7. x64 backend → машинный код + fixups;
8. COFF или ELF эмиттер;
9. встроенный линкер + встроенный рантайм;
10. если целевая платформа совпадает с хостом — программа запускается.

Для кросс-цели файл создаётся, но запуск невозможен:

```
error: cannot run linux binary on this host; binary written to examples\hello
```

Это нормальное поведение, а не сбой.

### `bpc dll`

Только Windows. Создаёт PE32+ DLL.

```powershell
.\zig\zig-out\bin\bpc.exe dll examples\hello.b+ -o hello.dll -exports bplus_start
```

### `bpc check`

Прогоняет все IR-слои без кодогенерации. Используется для быстрой проверки
фронтенда и Lowering'а.

```powershell
.\zig\zig-out\bin\bpc.exe check examples\hello.b+
```

### `bpc doctor`

Проверяет, что компилятор собран правильно: рантайм встроен, линкер доступен,
парсер/HIR/THIR/BIR/MIR/x64 инициализируются.

```powershell
.\zig\zig-out\bin\bpc.exe doctor
```

### `bpc test`

Запускает `.bpt`-тест: описание, исходник, ожидаемые кадры.

```powershell
.\zig\zig-out\bin\bpc.exe test tests\some.bpt
```

### Дампы IR

| Команда | Что показывает |
|---------|----------------|
| `bpc bpl <file.b+>` | BIR |
| `bpc mir <file.b+>` | MIR |
| `bpc ir <pipeline.b+>` | IR пайплайна |
| `bpc cfg <pipeline.b+>` | CFG |
| `bpc dom <pipeline.b+>` | доминаторы |
| `bpc loops <pipeline.b+>` | циклы |

Дополнительно `--debug-ir` печатает IR во время компиляции.

## E2E-тесты

```powershell
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc C:\path\to\bpc.exe
```

Параметры:

- `-Target host|windows|linux` — по умолчанию `host`;
- `-Bpc <path>` — путь к компилятору.

Кейсы лежат в `tests\e2e\cases.txt`:

```
name|source|expected-output-file
hello|examples/hello.b+|tests/e2e/expected/hello.txt
```

На Windows для `-Target linux` раннер собирает образ и проверяет:

- ELF-магию;
- `ELFCLASS64`, little-endian;
- `ET_EXEC`;
- `EM_X86_64`;
- `e_entry` внутри `PT_LOAD`.

На Linux — реально запускает и сравнивает вывод.

## Переменные окружения

| Переменная | Значение | Назначение |
|------------|----------|------------|
| `BPC_ZIG` | путь | Явный путь к `zig.exe` |
| `BPC_RUN` | любое | Рантайм не делает паузу «Press any key» |
| `GITLAB_TOKEN` | токен | Токен для `push.ps1` / `tools/sync.ps1` |

## Утилиты в `tools\`

### `dump_elf.ps1`

Дамп ELF-объекта: заголовок, секции, символы, релокации.

```powershell
powershell -ExecutionPolicy Bypass -File tools\dump_elf.ps1 -Path zig\src\runtime\linuxrt.obj
```

### `dump_exe_elf.ps1`

Дамп готового ELF: `e_entry`, program headers, первые байты точки входа.

```powershell
powershell -ExecutionPolicy Bypass -File tools\dump_exe_elf.ps1 -Path examples\hello
```

### `check_dependencies.ps1`

Проверка автономности: PE-импорты и ELF-динамика.

```powershell
powershell -ExecutionPolicy Bypass -File tools\check_dependencies.ps1 -Path examples\hello.exe
powershell -ExecutionPolicy Bypass -File tools\check_dependencies.ps1 -Path examples\hello
```

### `bootstrap.ps1`

Ставит Zig 0.14.1 в `.toolchain/zig`. По умолчанию сначала пробует
`ziglang.org`, при недоступности — колесо `ziglang` с PyPI (проверка sha256).

```powershell
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1 -Source pypi
```

### `release.ps1`

Опциональная публикация в GitLab (по умолчанию **не используется**): архивы из
`dist\` → generic package registry, тег `v<version>`, GitLab Release со ссылками.
Версия берётся из `zig/src/compiler/version.zig`, описание — из `CHANGELOG.md`.

Обычный путь: архивы кладутся в `releases/<version>/` и коммитятся.

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 package
Copy-Item dist\bpc-*-x64.zip releases\<version>\
powershell -ExecutionPolicy Bypass -File tools\release.ps1 -DryRun
```

## Коды возврата

| Код | Значение |
|-----|----------|
| 0 | успех |
| 1 | ошибка компиляции/линковки, провал теста |
| другое | код завершения скомпилированной программы |

## Типовые ошибки и что делать

| Ошибка | Причина | Решение |
|--------|---------|---------|
| `Zig not found` | нет `.toolchain\zig\zig.exe` и нет `zig` в PATH | восстановить `.toolchain` или поставить Zig 0.14.1 |
| `MissingEntry` | нет `bplus_start` | проверить `linuxrt.obj`/`minrt.obj`, пересобрать рантайм |
| `UnresolvedSymbol` | символ не найден | проверить имя, `isBuiltin`, `.symtab` |
| `UnsupportedRelocation` | незнакомая релокация | добавить в линкер |
| `file not produced` | линковка упала | смотреть stderr |
| `cannot run linux binary` | кросс-запуск | это ожидаемо |
| `Access is denied` при запуске `.exe` | антивирус/блокировка | пересобрать в другую папку |

## CI-последовательность

```powershell
$env:PATH = "C:\B-Plus\.toolchain\zig;" + $env:PATH
cd C:\B-Plus\zig
zig build
zig build test
cd C:\B-Plus
.\zig\zig-out\bin\bpc.exe doctor
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux
```

Любой ненулевой код — красный CI.

## Строгая проверка для ИИ-агентов

| Команда | Назначение |
|---------|------------|
| `bpc strict <file>` | быстрый строгий чекер без полного IR-конвейера |
| `bpc strict <file> --format=agent` | JSON Lines: meta, diagnostic, summary |
| `bpc strict <file> --format=json` | один JSON-объект `bpc.report/1` |
| `bpc strict <file> --max-errors=N` | обрезка вывода |
| `bpc strict <file> --baseline=<file>` | скрыть известные диагностики |
| `bpc strict <file> --save-baseline=<file>` | записать текущие диагностики в baseline |
| `bpc fix <file>` | применить safe-фиксы и перепроверить |
| `bpc fix <file> --dry-run` | показать, что было бы исправлено |
| `bpc fix <file> --include-suggested` | применить и suggested-фиксы |
| `bpc fix <file> --format=agent` | JSONL `bpc.fix/1` + остаток диагностик |
| `bpc check <file> --format=agent` | строгая проверка + проверка синтаксиса |
| `bpc explain E0306` | человеческое описание кода ошибки |
| `bpc explain E0306 --format=json` | машинное описание кода |
| `bpc schema diagnostic` | JSON Schema диагностики |
| `bpc schema meta` / `bpc schema summary` | схемы потока |
| `bpc schema fix` / `bpc schema baseline` | схемы фиксов и baseline |

Строгий чекер реализован в `zig/src/compiler/frontend/strict.zig`.
Каталог кодов: `AGENTS/ERROR_CODES.md`. Схемы: `AGENTS/schemas/`.

## Синхронизация двух GitLab-проектов

Один и тот же код обязан находиться в двух проектах:

- A: `vibecodersru/B-Plus` (id `88630394`)
- B: `bylka2W/b-plus` (id `84733338`)

**Правило: один push — сразу в оба проекта.** Не отправляй в A или B по
отдельности. `push.ps1` без аргументов синхронизирует `prod/p0-build`,
затем `main` в обоих проектах и проверяет совпадение деревьев. Если
`main` синхронизировать не нужно, передай `-SkipMain`.

Токен хранится только в `.gitlab/token` (файл в `.gitignore`).
Переменная окружения `GITLAB_TOKEN` имеет приоритет.

```powershell
powershell -ExecutionPolicy Bypass -File push.ps1
powershell -ExecutionPolicy Bypass -File push.ps1 -Branch prod/p0-build -SkipMain
powershell -ExecutionPolicy Bypass -File push.ps1 -DryRun
powershell -ExecutionPolicy Bypass -File tools\sync.ps1 -Task status
powershell -ExecutionPolicy Bypass -File tools\sync.ps1 -Task verify
```

`push.ps1` синхронизирует рабочее дерево сразу в оба проекта через GitLab
Commits API, сравнивая SHA-1 blob'ов. Бинарные файлы передаются в base64.
После отправки скрипт сравнивает SHA-256 дерева обоих проектов и печатает
`SYNC OK` только при полном совпадении.

Клонирование из любого проекта:

```powershell
powershell -ExecutionPolicy Bypass -File tools\clone.ps1 -Project A -Destination C:\work\b-plus
powershell -ExecutionPolicy Bypass -File tools\clone.ps1 -Project B -Destination C:\work\b-plus
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1
powershell -ExecutionPolicy Bypass -File build.ps1 check
```

`tools\bootstrap.ps1` скачивает Zig 0.14.1 в `.toolchain\zig`.

Если git установлен, `tools\git-setup.ps1` настраивает один remote с двумя
push-URL: любой `git push origin <branch>` уходит в оба проекта.

```powershell
powershell -ExecutionPolicy Bypass -File tools\git-setup.ps1 -Initialize
```
