# B+ — язык и компилятор `bpc`

**B+** — компилируемый язык программирования с Python-подобным синтаксисом,
статической строгостью и нативным x64-бэкендом. Исходники хранятся в файлах
`.bplus`. Текущий компилятор `bpc` (`1.0.0-dev`) написан на Rust и собирает
один и тот же исходник в Windows PE (`x64`) и Linux ELF64 (`x86-64`).

> English version: [below](#b--language-and-bpc-compiler).

## Что умеет компилятор

- **Нативный бэкенд без внешних инструментов.** `bpc` сам понижает программу
  через `Frontend → HIR → BIR → MIR` и сам пишет PE/ELF-образ: без ассемблера,
  внешнего линкера, libc и CRT. Windows-образ импортирует `kernel32.dll` и
  `ws2_32.dll`; Linux-образ — статический `ET_EXEC` с raw syscall'ами.
- **Проверяемый конвейер.** `bpc check` проходит парсер и импорты, resolver,
  typecheck, strict-проверки, HIR, BIR, MIR, оптимизацию и верификацию MIR.
- **Строгие проверки.** Конечные автоматы `state`, GPU-пайплайны `pipeline`,
  заимствования `&`/`&mut`, статические диапазоны `i64[0..N]`, `#[total]` и
  автоматический вывод `decreases`, контракты `requires`/`ensures`, эффекты
  `pure`/`#[no_alloc]`/`#![forbid(unsafe)]`, `#[must_use]`, трейты, обобщения и
  const generic'и, арены, `defer`, `comptime`, замыкания, `#[derive(...)]`.
- **Диагностика как API.** 98 стабильных кодов `E0xxx`, байтовые спаны, `help`,
  машинные `fixes`, команда `bpc explain`, безопасные автоисправления `bpc fix`,
  JSONL-журнал `BPC_DIAG_LOG`.
- **Дополнительные цели.** `bpc emit-llvm` печатает аннотированный LLVM IR;
  `bpc run --backend llvm` использует LLVM-путь, если в `PATH` есть `clang`;
  `bpc hlsl` генерирует HLSL из `pipeline`; `bpc dll` собирает Windows DLL.
- **Инструменты качества.** Форматтер `bpc fmt`, `bpc doctor`, unit-тесты
  workspace, E2E на Windows и Linux, уроки-регрессии на коды ошибок.

## Документация

- [docs/README.md](docs/README.md) — индекс всей документации;
- [docs/language/README.md](docs/language/README.md) — справочник языка по темам
  ([English](docs/language/en/README.md));
- [docs/language/diagnostics.md](docs/language/diagnostics.md) — диагностика и
  полный список кодов ([English](docs/language/en/diagnostics.md));
- [AGENTS/ERROR_CODES.md](AGENTS/ERROR_CODES.md) — полный каталог ошибок с
  примерами и файлами-источниками;
- [AGENTS/README.md](AGENTS/README.md) — точка входа для ИИ-агентов;
- [AGENTS/ARCHITECTURE.md](AGENTS/ARCHITECTURE.md) — устройство компилятора;
- [AGENTS/COMMANDS.md](AGENTS/COMMANDS.md) — команды сборки, тестов и отладки;
- [docs/ROADMAP.md](docs/ROADMAP.md) — дорожная карта;
- [CHANGELOG.md](CHANGELOG.md) — история изменений;
- [CODE_RULES.md](CODE_RULES.md) — правила кода, стиля и границ проекта.

## Быстрый старт

Нужен Rust stable (edition 2024, workspace `1.0.0-dev`). На Windows в этом
репозитории используется тулчейн `stable-x86_64-pc-windows-gnu`:

```powershell
cd C:\B-Plus
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

На Linux:

```bash
cargo build -p bpc-cli --release
./target/release/bpc run examples/hello.bplus
```

Минимальная программа:

```bplus
fn main() {
    print("Hello, B+\n")
}
```

Машина состояний:

```bplus
state Locked {
    on open [key == 1] -> Opened
    entry { print("locked\n") }
}

state Opened {
    on close -> Locked
    entry { print("opened\n") }
}
```

## Команды `bpc`

```text
bpc run <file> [--target windows|linux] [-o <output>] [--backend native|llvm] [--release]
bpc emit-llvm <file> [-o <output.ll>]
bpc check <file>
bpc strict <file>
bpc test <file>
bpc ir <file>        # MIR
bpc hir <file>       # HIR
bpc bir <file>       # BIR (псевдоним: bpc bpl)
bpc cfg <file>       # CFG MIR
bpc dom <file>       # доминаторы MIR
bpc loops <file>     # циклы MIR
bpc fmt <file> [-w]
bpc fix <file> [-w]
bpc explain <code> [--format=human|json|agent]
bpc dll <file> [-o <output.dll>] [-exports a,b]
bpc hlsl <file> [-o <output.hlsl>]
bpc doctor
bpc --version
bpc --help
```

`bpc run` собирает образ для host-цели и запускает его, только если цель
совпадает с хостом. Для не-host цели (`--target linux` на Windows) команда не
запускает образ: с `-o` файл записывается, затем возвращается ошибка
`cannot run <Target> image on this host` (код 1); без `-o` файл не пишется и
возвращается та же ошибка. `bpc check` печатает `ok` и выходит с кодом `0` при
успехе; ошибки диагностики печатаются в формате
`{file}:{start}:{end}: {severity}[{id}]: {message}` (байтовый диапазон, затем
опционально `help` и `fix [safety]: title`).

## Примеры и тесты

В репозитории лежат примеры `examples/*.bplus` (METAL, PLAN, GPU, сеть, файлы,
память, замыкания, обобщения, статические диапазоны, Stage 9 unified) и
индекс [examples/README.md](examples/README.md).

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu fmt --all --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

`tests/lessons/` проверяются интеграционным тестом
`crates/bpc-cli/tests/lessons.rs` в составе `cargo test --workspace`.
В `tests/e2e/cases.txt` 62 кейса: на Windows-цели выполняются все 62; на
Linux-цели 4 Windows-only кейса (`ffi`, `threads`, `callbacks`, `atomics`)
пропускаются, остальные 58 выполняются (ELF-образы на Windows-хосте
проверяются структурно, 2 LLVM-кейса — через `emit-llvm` при отсутствии
`clang`).

## Структура репозитория

```text
crates/
  bpc-diagnostics   коды, спаны, рендер, fix/fix-apply
  bpc-source        SourceFile, SourceMap, LineIndex
  bpc-lexer         токены
  bpc-parser        AST, парсер, загрузка import, generic/trait rewrite
  bpc-resolver      имена, области видимости, импорты
  bpc-typecheck     типы, borrow checker, match, layout, const-eval
  bpc-strict        строгий чекер, диапазоны, total/contracts/effects, PLAN/pipeline
  bpc-hir           HIR и понижение из AST
  bpc-bir           BIR, понижение HIR, верификатор
  bpc-mir           MIR, оптимизатор, верификатор
  bpc-llvm          генерация LLVM IR и запуск через clang (если доступен)
  bpc-backend       нативный x64-бэкенд, PE/ELF/DLL writer, встроенные рантаймы
  bpc-vm            байткод-виртуальная машина (тесты семантики)
  bpc-cli           бинарник bpc и команды
  bpc-proto         протокольные типы (IP/TCP/UDP, HTTP, WebSocket)
  bpc-sys           системная граница (сокеты, события, SIMD)
examples/           примеры .bplus
std/                модули стандартной библиотеки
tests/e2e/          E2E-кейсы и раннер
tests/lessons/      регрессии на коды ошибок
docs/               пользовательская документация
AGENTS/             документация для агентов и разработчиков
zig/                устаревшая Zig-реализация (сохранена как история)
```

## Устаревшая Zig-реализация

До перехода на Rust компилятор был написан на Zig 0.14.1. Дерево `zig/`,
скрипты `build.ps1` / `bpc.bat`, а также старые CI-конфигурации относятся к
той версии и **не являются текущим компилятором**. Они сохранены до отдельного
решения об удалении. Актуальный `bpc` собирается через Cargo из `crates/`.

## Лицензия

MIT. См. [LICENSE](LICENSE).

---

# B+ — language and `bpc` compiler

**B+** is a compiled programming language with Python-like syntax, static
strictness and a native x64 backend. Sources use the `.bplus` extension. The
current `bpc` compiler (`1.0.0-dev`) is written in Rust and builds the same
source into Windows PE (`x64`) and Linux ELF64 (`x86-64`).

## What the compiler provides

- **Native backend without external tools.** `bpc` lowers through
  `Frontend → HIR → BIR → MIR` and writes PE/ELF itself: no assembler, external
  linker, libc or CRT. Windows images import `kernel32.dll` and `ws2_32.dll`;
  Linux images are static `ET_EXEC` binaries using raw syscalls.
- **Verified pipeline.** `bpc check` runs parser and import loading, resolver,
  typecheck, strict checks, HIR, BIR, MIR, MIR optimization and verification.
- **Strict checks.** `state` machines, `pipeline` GPU declarations, `&`/`&mut`
  borrow checking, static ranges `i64[0..N]`, `#[total]` with automatic
  `decreases` inference, `requires`/`ensures` contracts, `pure`/`#[no_alloc]`/
  `#![forbid(unsafe)]` effects, `#[must_use]`, traits, generics and const
  generics, arenas, `defer`, `comptime`, closures and `#[derive(...)]`.
- **Diagnostics as an API.** 98 stable `E0xxx` codes, byte spans, `help`,
  machine-applicable `fixes`, `bpc explain`, safe autofixes via `bpc fix` and
  the `BPC_DIAG_LOG` JSONL log.
- **Extra targets.** `bpc emit-llvm` prints annotated LLVM IR;
  `bpc run --backend llvm` uses the LLVM path when `clang` is on `PATH`;
  `bpc hlsl` generates HLSL from a `pipeline`; `bpc dll` builds a Windows DLL.
- **Quality tools.** `bpc fmt`, `bpc doctor`, workspace unit tests, Windows and
  Linux E2E, and diagnostic-code lessons.

## Building and running

Requires Rust stable (edition 2024, workspace `1.0.0-dev`). On Windows this
repository uses the `stable-x86_64-pc-windows-gnu` toolchain:

```powershell
cd C:\B-Plus
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

On Linux:

```bash
cargo build -p bpc-cli --release
./target/release/bpc run examples/hello.bplus
```

Minimal program:

```bplus
fn main() {
    print("Hello, B+\n")
}
```

See the command list above; the CLI is the same on both platforms.
`bpc run` executes the image only when the target matches the host. For a
non-host target (`--target linux` on Windows) it does not run the image: with
`-o` it writes the file and then returns `cannot run <Target> image on this
host` (exit 1); without `-o` it writes nothing and returns the same error.
`bpc check` prints `ok` and exits with `0` when the pipeline succeeds.
Diagnostics are printed as `{file}:{start}:{end}: {severity}[{id}]: {message}`
(byte range, then optional `help` and `fix [safety]: title` lines).

## Tests

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace
cargo +stable-x86_64-pc-windows-gnu fmt --all --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

`tests/lessons/` is verified by `crates/bpc-cli/tests/lessons.rs` as part of
`cargo test --workspace`. `tests/e2e/cases.txt` has 62 cases: Windows runs all
62; the Linux target skips 4 Windows-only cases (`ffi`, `threads`, `callbacks`,
`atomics`) and runs 58 (ELF images are validated structurally on a Windows
host; 2 LLVM cases use `emit-llvm` markers when `clang` is absent).

## Legacy Zig implementation

Before the Rust migration the compiler was written in Zig 0.14.1. The `zig/`
tree, `build.ps1` / `bpc.bat` scripts and the old CI configuration belong to
that version and are **not** the current compiler. They are kept until a
separate removal decision. The current `bpc` is built with Cargo from `crates/`.

## License

MIT. See [LICENSE](LICENSE).
