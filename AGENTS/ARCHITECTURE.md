# Архитектура B+

## Общая схема

```
                     .bplus файл
                         │
                         ▼
┌──────────────────────────────────────────────────────────┐
│ crates/bpc-cli            команды, разбор аргументов,   │
│                           диагностика, bpc fix/fmt      │
└──────────────────────────────────────────────────────────┘
                         │
                         ▼
┌──────────────────────────────────────────────────────────┐
│ bpc-source → bpc-lexer → bpc-parser                     │
│   загрузка импортов, токены, AST, generic/trait rewrite │
└──────────────────────────────────────────────────────────┘
                         │
                         ▼
┌──────────────────────────────────────────────────────────┐
│ bpc-resolver → bpc-typecheck → bpc-strict               │
│   имена/области/импорты, типы, borrow checker, раскладка,│
│   const-eval, строгие правила, диапазоны, total,        │
│   контракты, эффекты, PLAN/pipeline                     │
└──────────────────────────────────────────────────────────┘
                         │
                         ▼
┌──────────────────────────────────────────────────────────┐
│ bpc-hir → bpc-bir → bpc-mir                             │
│   типизированные IR, понижение, оптимизация, verify     │
└──────────────────────────────────────────────────────────┘
              │                          │
              ▼                          ▼
┌───────────────────────────┐  ┌──────────────────────────┐
│ bpc-backend (native x64)  │  │ bpc-llvm                 │
│ x64 emit, regalloc,       │  │ LLVM IR: fastcc, assume, │
│ PE32+ (Windows), ELF64    │  │ align 64; clang -O3      │
│ (Linux), DLL-экспорт      │  │ -march=native            │
└───────────────────────────┘  └──────────────────────────┘
              │
              ▼
      .exe / ELF / .dll / HLSL (pipeline через bpc-hir + bpc-cli::hlsl)
```

## Крейты workspace

| Крейт | Что делает |
|-------|------------|
| `bpc-diagnostics` | `Diagnostic`, `ByteSpan`, `Severity`, `Stage`, `Edit`/`Fix`, `apply_edits`, рендер human/JSON |
| `bpc-source` | `SourceFile`, `SourceMap`, `LineIndex` (байтовые смещения ↔ строки/колонки) |
| `bpc-lexer` | токенизация `.bplus` |
| `bpc-parser` | AST, парсер, загрузка `import` (`load_program`), обобщения/трейты/derive rewrite |
| `bpc-resolver` | имена, области видимости, импорты, ссылки на объявления |
| `bpc-typecheck` | типы и вывод, borrow checker (`E0333`/`E0334`), `match`, layout, const-eval |
| `bpc-strict` | строгий чекер: исчерпываемость, границы, ресурсы, потоки, сеть, секреты, возможности, диапазоны, `#[total]`/`decreases`, контракты, эффекты, `#[must_use]`, PLAN и `pipeline` |
| `bpc-hir` | HIR, понижение из AST, дескрипторы `pipeline` |
| `bpc-bir` | BIR, понижение HIR, PLAN-машина, верификатор |
| `bpc-mir` | MIR, понижение BIR, оптимизации (inline, LICM, BCE, strength reduction, свёртка констант, DCE, Select/CMOV, Stream Fusion и др.), верификатор |
| `bpc-llvm` | генерация LLVM IR (`emit-llvm`): `noalias`/`!alias.scope`, `fastcc`, `@llvm.assume`, `align 64`, `nounwind willreturn`, `target-features`; кодогенератор `--release` через `clang -O3 -march=native` с фолбэком на native |
| `bpc-backend` | нативный x64-бэкенд: кодоген, регистры, PE32+ и ELF64 writer, рантаймы, DLL |
| `bpc-vm` | байткод-виртуальная машина и встроенные функции для тестов/инструментов |
| `bpc-proto` | общие протокольные типы |
| `bpc-sys` | системная граница |
| `bpc-cli` | бинарник `bpc`, все команды, форматтер, фиксер, `explain`, `hlsl`, `graph` |

## Путь компиляции

`.bplus` проходит через **проверяемый конвейер**:

1. `bpc-parser::load_program` — парсинг и рекурсивная загрузка импортов;
2. `bpc-resolver` — разрешение имён и областей;
3. `bpc-typecheck` — типы, borrow checker, раскладка, константы;
4. `bpc-strict::check_strict_with_analysis` — строгие правила и доказанные
   индексы (`bpc strict` вызывает `check_strict` и на этом останавливается);
5. `bpc-hir` — понижение в HIR (`lower_program_with_proven_indices`);
6. `bpc-bir` — понижение в BIR (верификатор `verify_program` существует и
   тестируется отдельно, но CLI-конвейер его не вызывает);
7. `bpc-mir` — понижение в MIR, оптимизация, верификация (`verify_program`);
8. native: `bpc-backend` → байты PE/ELF → запись/запуск; LLVM:
   `bpc-llvm` → `.ll` → `clang -O3 -march=native`. Debug-режим всегда native;
   `--release` выбирает LLVM (если `clang` найден и цель host), иначе native.

`bpc strict` останавливается после шага 4, `bpc check` — после шага 7 без
кодогенерации, `bpc hir`/`bir`/`ir` печатают соответствующее IR.

`pipeline` не исполняется на CPU: он понижается в типизированные HIR-дескрипторы
ресурсов и проходов, по которым `bpc-cli::hlsl` генерирует HLSL.

## Диагностика — это API, а не текст

Компилятор не печатает ошибки внутри проверок. Стадии возвращают
`Result<T, Vec<Diagnostic>>`; `Diagnostic` содержит `id`, `severity`, `stage`,
`message`, `file`, байтовый `span`, опциональные `expected`, `found`, `help`,
`fixes`, `related`, `docs`, `trace_id`. Рендер в human/JSON — отдельный слой
(`bpc-diagnostics::render`, `json`), а `bpc-cli` управляет форматом вывода,
журналом `BPC_DIAG_LOG` и командами `bpc explain` / `bpc fix`.

CLI печатает диагностику так:
`{file}:{start}:{end}: {severity}[{id}]: {message}`, затем только
`  help: ...` и `  fix [{safety}]: {title}`. `expected`, `found`, `related`
в CLI не печатаются; библиотечный `bpc-diagnostics::render_human` использует
формат `{file}:{start}-{end}: {severity}: {id}: {message}` и печатает все поля.

Подробности: [AI_ERRORS.md](AI_ERRORS.md), [ERROR_CODES.md](ERROR_CODES.md),
[schemas/](schemas/).

## Точки входа `bpc`

`crates/bpc-cli/src/commands.rs`:

- `bpc run <file.bplus> [--target windows|linux|x86_64-none] [-o out] [--backend native|llvm] [--release]`
  (а также `--freestanding [--flat] [--base addr] [--entry name]`)
  — собрать и запустить (host-цель по умолчанию; LLVM только для host-цели);
- `bpc build <file.bplus> [те же флаги]` — собрать образ без запуска (по
  умолчанию `<file>.exe`/`.elf`/`.bin`, `-o` переопределяет);
- `bpc emit-llvm <file.bplus> [-o out.ll]` — LLVM IR;
- `bpc check <file>` / `bpc strict <file>` — проверка без кодогенерации;
- `bpc test <file>` — встроенные `test`-блоки;
- `bpc hir|bir|bpl|ir|cfg|dom|loops <file>` — дампы IR и графов MIR;
- `bpc fmt <file> [-w]` / `bpc fix <file> [-w]`;
- `bpc explain <code> [--format=human|json|agent]`;
- `bpc dll <file> [-o out.dll] [-exports a,b]`;
- `bpc hlsl <file> [-o out.hlsl]`;
- `bpc doctor`, `bpc --version`, `bpc --help`.

## Рантаймы и платформы

| Платформа | Формат | Рантайм |
|-----------|--------|---------|
| Windows | PE32+ (`.exe`/`.dll`) | встроенный в `bpc-backend` Win64-рантайм; импорт `kernel32.dll` (16 функций) и `ws2_32.dll` (19 функций) |
| Linux | ELF64 статический `ET_EXEC` | встроенный в `bpc-backend` рантайм на raw syscall'ах, без libc и `PT_INTERP` |

Бэкенд использует Win64-соглашение вызовов (`rcx`, `rdx`, `r8`, `r9` + shadow
space) на Windows и SysV (`rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9`) на Linux.
Форматы PE и ELF пишутся Rust-кодом `bpc-backend` (`pe.rs`, `elf.rs`,
`codegen_pe.rs`, `codegen_dll.rs`).

## Что осталось в `zig/`

Дерево `zig/` — старая Zig 0.14.1-реализация компилятора (frontend, THIR,
x64, линкеры, рантаймы) и её тесты. Она сохранена как историческая и **не
участвует** в сборке текущего `bpc`. Скрипты `build.ps1`, `bpc.bat`,
`.gitlab-ci.yml` и часть `tools/*` также относятся к legacy. Решение об их
удалении/архивации откладывается отдельно.

## Инварианты, которые нельзя ломать

1. Типы возврата функций известны до понижения тел (рекурсия и forward-вызовы).
2. MIR-верификатор запускается в CLI до кодогенерации; падение = баг
   frontend/lowering. BIR-верификатор существует и тестируется отдельно,
   но CLI-конвейер его не вызывает.
3. MIR SSA и регистры согласованы до native-кодогена.
4. Диагностика детерминирована, спаны байтовые, без абсолютных путей и
   каскадных ошибок.
5. Покрытие каталога `bpc explain` совпадает с реально выдаваемыми кодами
   (119 активных кодов; проверяется тестом).
6. `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace` и E2E обеих платформ остаются зелёными.
