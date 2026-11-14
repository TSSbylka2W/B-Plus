# AGENTS — стартовая точка для ИИ-агентов и новых разработчиков

Эта папка — единственный источник правды о том, **что такое B+**, **как он
устроен**, **какие команды использовать** и **что делать дальше**. Если ты
агент, который только что получил доступ к репозиторию — прочитай файлы по
порядку. Никакой другой контекст не нужен.

## Три вещи, которые надо понять сразу

1. **B+ — полностью самописный язык.** Никаких LLVM, lld, MSVC, libc, CRT,
   импорт-библиотек. Свои линкеры, свои рантаймы, всё в этом репозитории.
   Подробности: [DEPENDENCIES.md](DEPENDENCIES.md).
2. **Один исходник — Windows и Linux одновременно.** `.b+` не содержит
   `#ifdef`. Компилятор сам выбирает PE или ELF. Подробности:
   [PLATFORMS.md](PLATFORMS.md).
3. **В коде нет комментариев. От слова совсем.** Код должен читаться сам.
   Подробности: [CODE_STYLE.md](CODE_STYLE.md).

## Полное дерево папки AGENTS

```
C:\B-Plus\AGENTS\
├── README.md            этот файл: точка входа и порядок чтения
├── PHILOSOPHY.md        зачем язык, идеология, границы
├── CODE_STYLE.md        правила кода, включая запрет комментариев
├── DEPENDENCIES.md      самописность и отсутствие зависимостей
├── ARCHITECTURE.md      архитектура компилятора и слоёв
├── INTERNALS.md         подробный пайплайн до файлов и функций
├── PLATFORMS.md         Windows (PE) + Linux (ELF) в деталях
├── COMMANDS.md          все команды: сборка, тесты, запуск, отладка
├── STRICTNESS.md        правила строгого чекера
├── ERROR_CODES.md       стабильные коды диагностик
├── AI_ERRORS.md         типичные ошибки ИИ-агентов
├── RUST_LAYER.md        строгий драйвер/типы/диагностика на Rust
├── TREE.md              полное дерево всего репозитория
├── AGENTS_TREE.md       полное дерево этой папки и правила поддержки
├── STATUS.md            что сделано, что сломано, что дальше
└── GOTCHAS.md           реальные грабли, которые уже были
```

## Порядок чтения

| # | Файл | О чём |
|---|------|-------|
| 1 | [PHILOSOPHY.md](PHILOSOPHY.md) | Зачем существует язык, его идеология, границы |
| 2 | [CODE_STYLE.md](CODE_STYLE.md) | Жёсткие правила кода (в т.ч. **без комментариев**) |
| 3 | [DEPENDENCIES.md](DEPENDENCIES.md) | Самописность, ноль зависимостей, как это проверить |
| 4 | [ARCHITECTURE.md](ARCHITECTURE.md) | Пайплайн компилятора, слои, линкеры, рантаймы |
| 5 | [PLATFORMS.md](PLATFORMS.md) | Windows и Linux: как один исходник даёт две платформы |
| 6 | [INTERNALS.md](INTERNALS.md) | Глубокое погружение: от токена до машинного кода |
| 7 | [COMMANDS.md](COMMANDS.md) | Все команды сборки, тестов, запуска, отладки |
| 8 | [STRICTNESS.md](STRICTNESS.md) | Что запрещает строгий чекер и как читать диагностику |
| 9 | [ERROR_CODES.md](ERROR_CODES.md) | Стабильные коды ошибок |
| 10 | [RUST_LAYER.md](RUST_LAYER.md) | Строгий слой на Rust |
| 11 | [TREE.md](TREE.md) | Полное дерево каталогов: что где лежит |
| 12 | [AGENTS_TREE.md](AGENTS_TREE.md) | Дерево этой папки и правила её поддержки |
| 13 | [STATUS.md](STATUS.md) | Текущее состояние, проблемы, дорожная карта |
| 14 | [GOTCHAS.md](GOTCHAS.md) | Грабли, на которые уже наступали |

Остальная документация — в [../docs/README.md](../docs/README.md).

## TL;DR

- **Язык:** B+ — Python-подобный синтаксис, производительность уровня C,
  два поддомена: `METAL` (императивный код) и `PLAN` (состояния/события).
- **Компилятор:** `bpc`, написан на Zig 0.14.1.
- **Главная фишка:** никаких LLVM / lld-link / MSVC / libc. Свои линкеры:
  COFF→PE (`zig/src/linker/native.zig`) и ELF64
  (`zig/src/linker/elf_native.zig`).
- **Один исходник → две платформы:** `bpc run hello.b+ --target windows` и
  `bpc run hello.b+ --target linux`.
- **Репозиторий:** `C:\B-Plus` (рабочая копия), GitLab `vibecodersru/B-Plus`.
- **Рабочая ветка:** `prod/p0-build`; `main` трогать только после зелёного
  `build.ps1 check`.
- **Код:** без комментариев, читаемый, с точными именами.

## Быстрый старт (30 секунд)

```powershell
cd C:\B-Plus
powershell -ExecutionPolicy Bypass -File build.ps1 check
.\zig\zig-out\bin\bpc.exe run examples\hello.b+
.\zig\zig-out\bin\bpc.exe run examples\hello.b+ --target linux
```

Ожидаемый результат `check`:

```
ALL CHECKS PASSED
```

включая `8 passed, 0 failed` для Windows E2E и `8 passed, 0 failed` для
Linux-образов.

## Что НЕЛЬЗЯ делать

### Зависимости

- Добавлять LLVM, Clang, lld, lld-link, MSVC, Windows SDK, CMake, Make.
- Подключать libc, CRT, импорт-библиотеки, `.so`/`.dll` (кроме `kernel32.dll`).
- Вызывать внешний линкер или ассемблер из компилятора.
- Скачивать что-либо во время сборки.

### Язык и код

- Расширять язык до C++: без шаблонов, макросов, препроцессора; ≤40 ключевых слов.
- Писать комментарии в коде (см. [CODE_STYLE.md](CODE_STYLE.md)).
- Оставлять отладочный вывод в продакшене.
- Ломать одну из платформ: любая возможность должна работать и на Windows, и на Linux.

### Процесс

- Пушить напрямую в `main`: работаем в `prod/p0-build`, проверяем, потом merge.
- **Один push — оба проекта.** Любой push обязан уходить и в
  `vibecodersru/B-Plus`, и в `bylka2W/b-plus`; деревья должны совпадать.
  Используй `push.ps1` без аргументов: он синхронизирует `prod/p0-build` и
  `main` в обоих проектах и проверяет `SYNC OK`. Отправка только в один
  проект запрещена.
- Удалять незнакомые файлы/изменения: сначала выясни, чья это работа.

## Карта репозитория (кратко)

```
C:\B-Plus\
├── AGENTS\          документация для агентов (эта папка)
├── .toolchain\zig\  Zig 0.14.1 — единственный bootstrap-инструмент
├── zig\             компилятор bpc, линкеры, рантаймы, тесты
├── examples\        hello.b+, fib.b+, fizzbuzz.b+, plan/
├── tests\           E2E: cases.txt, run.ps1, expected/
├── tools\           dump_elf.ps1, dump_exe_elf.ps1, check_dependencies.ps1
├── docs\            README.md (индекс), LANGUAGE.md, ROADMAP.md
├── bplus-vscode\    расширение VS Code для подсветки B+
├── build.ps1        build | test | doctor | e2e | check | run
└── bpc.bat          запуск bpc без PowerShell
```

Полное дерево до каждого файла — в [TREE.md](TREE.md).

## Если ты агент и не знаешь, с чего начать

1. Прочитай `PHILOSOPHY.md` и `CODE_STYLE.md` — это рамки.
2. Прочитай `DEPENDENCIES.md` и `PLATFORMS.md` — это два главных ограничения.
3. Запусти `build.ps1 check` — убедись, что база зелёная.
4. Посмотри `STATUS.md` — там написано, что делать дальше.
5. Перед правкой кода открой `INTERNALS.md` и `GOTCHAS.md`.
6. После правки снова `build.ps1 check`.
