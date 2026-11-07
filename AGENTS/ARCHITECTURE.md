# Архитектура B+

## Общая схема

```
.b+ файл
   │
   ▼
[Rust: driver]  ──► выбор цели, порядок стадий, кэш, ошибки
   │
   ▼
[lexer/parser]  ──► AST (ProgramNode: metal.func_defs, plan.states)
   │
   ▼
[sema + Rust strictness]  ──► имена, типы, владение, исчерпываемость
   │
   ├──────────────► старый текстовый путь: AST → BIR (bir_bplus_frontend)
   │                                   BIR → MIR (bir/lowering/cpu.zig)
   │
   └──────────────► верифицированный путь: HIR → THIR → BIR → MIR
                                        (middle/pipeline + verifier)
   │
   ▼
[MIR]  машинно-независимое представление: vreg'и, блоки, вызовы, память
   │
   ▼
[Zig: x64 backend]  isel → regalloc → frame → машинный код + fixups
   │
   ├── Windows: COFF (backend/object/coff/coff.zig)
   └── Linux:   ELF64 ET_REL (backend/object/elf/elf.zig)
   │
   ▼
[Zig: линкер]  (встроен в bpc, внешние тулы не нужны)
   ├── Windows: COFF + minrt.obj  → PE32+   (linker/native.zig)
   └── Linux:   ELF + linuxrt.obj → ELF EXEC (linker/elf_native.zig)
   │
   ▼
.exe / ELF
```

## Ключевые слои

| Слой | Каталог | Язык | Что делает |
|------|---------|------|------------|
| Driver | `rust/crates/bpc-cli/` (план) | Rust | CLI, порядок стадий, кэш, коды возврата |
| Strictness | `rust/crates/bpc-core/` (план) | Rust | типы, владение, диагностика, обёртка ошибок |
| FFI | `rust/crates/bpc-sys/` (план) | Rust | единственный `unsafe`, C ABI к Zig |
| Frontend | `zig/src/compiler/frontend/` | Zig | AST, парсер, sema, типы, диагностика |
| Middle | `zig/src/compiler/middle/` | Zig | HIR, THIR, BIR, пайплайн, верификаторы |
| Backend | `zig/src/compiler/backend/` | Zig | MIR, isel x64, regalloc, frame, object writers |
| Linkers | `zig/src/linker/` | Zig | PE и ELF линкеры, диспетчер, lld-fallback |
| Runtime | `zig/src/runtime/` | Zig/C | `minrt.c` (Windows), `linuxrt.zig` (Linux), PLAN |
| Tools | `zig/src/tools/` | Zig | test runner |

## Разделение языков

| Язык | Обязанность | Строгость |
|------|-------------|-----------|
| B+ | язык пользователя | как Rust |
| Zig | скорость: кодоген, линкеры, рантаймы | прагматичная |
| Rust | строгость: драйвер, проверки, ошибки | максимальная |

Zig-ядро не обязано быть максимально строгим: его контракт — корректные
байты на выходе. Rust-слой не занимается кодированием инструкций: его
контракт — не пропустить некорректную программу дальше.

Подробности: [RUST_LAYER.md](RUST_LAYER.md), [STRICTNESS.md](STRICTNESS.md).


## Диагностика — это API, а не текст

Ядро не печатает ошибки. Любая стадия возвращает
`Result<T, Vec<Diagnostic>>`, а рендер — отдельный слой:

```
Zig-проверка → status + code + byte span + params
        ↓
bpc-sys → #[repr(C)] структуры
        ↓
bpc-core::Diagnostic → JSON (bpc.diagnostic/1)
        ↓
bpc-cli → human | agent (JSON Lines) | json
```

Это нужно, чтобы ИИ-агент получал точные данные: код, место, ожидание,
фактическое значение, подсказку и машинно-применимую правку. Каскадные
ошибки, абсолютные пути и цветной текст в машинном режиме запрещены.

Подробности: [AI_ERRORS.md](AI_ERRORS.md), [ERROR_CODES.md](ERROR_CODES.md),
[schemas/](schemas/).

## Точки входа `bpc`

`zig/src/main.zig`:

- `bpc run <file.b+>` — собрать и запустить (host-платформа по умолчанию).
- `bpc run <file.b+> --target linux|windows` — кросс-сборка.
- `bpc dll <file.b+>` — PE DLL с экспортами.
- `bpc bpl` / `bpc mir` / `bpc check` — дампы IR и проверка без кодогена.
- `bpc doctor` — самодиагностика компилятора.

## Два пути компиляции

1. **B+ frontend path** (`bir_bplus_frontend` → `bir/lowering/cpu.zig` → MIR).
   Используется для `.b+` в режимах `run`/`dll`. Проще, но текстовый.
2. **Verified pipeline** (`ver_pipeline.runFullVerifiedPipeline`).
   AST → HIR → THIR → BIR → MIR с верификацией на каждом шаге.
   Цель P2 — перевести весь `.b+` на этот путь и удалить текстовый frontend.

## Рантаймы

| Платформа | Файл | Формат | ABI |
|-----------|------|--------|-----|
| Windows | `runtime/minrt.c` → `minrt.obj` | COFF | Win64, импорт kernel32 через IAT |
| Linux | `runtime/linuxrt.zig` → `linuxrt.obj` | ELF64 | Win64-вызовы + raw syscalls |

Оба объекта **встроены в бинарник компилятора** (`@embedFile`), поэтому `bpc`
не ищет их на диске.

## Линкеры

### Windows: `linker/native.zig`

- Парсит COFF: секции, символы (с aux-записями), релокации.
- Склеивает `.text/.rdata/.data`, создаёт IAT/ILT для `kernel32.dll`.
- Undefined-символы превращает в импорт; для прямых вызовов делает thunk
  `jmp [rip+slot]`.
- Пишет PE32+ с фиксированной базой (ASLR off).
- `BPC_USE_LLD=1` — аварийный переход на внешний `lld-link` (только отладка).

### Linux: `linker/elf_native.zig`

- Парсит ET_REL, секции `.text/.rodata/.data/.bss`, `.symtab/.rela.*`.
- Поддерживает релокации: `R_X86_64_64`, `PC32`, `PLT32`, `32`, `32S`, `PC64`,
  `GOTPCREL*` (через собственную GOT).
- Строит два PT_LOAD: R+X (text+rodata) и R+W (data+got+bss).
- Точка входа — `bplus_start` из Linux-рантайма.
- Никакого динамического линкера и libc: статический ET_EXEC.

## Поток данных вызова (важно)

- x64-backend везде использует **Win64-соглашение**: аргументы в `rcx/rdx/r8/r9`,
  shadow space 32 байта.
- Поэтому Linux-рантайм объявляет функции как `callconv(.Win64)`.
- Внутри Linux-рантайма syscall'ы делаются inline-asm'ом, без libc.

## Инварианты, которые нельзя ломать

1. Типы возврата функций известны **до** понижения тел (иначе рекурсия и
   forward-вызовы получают `void` и ломают MIR — уже исправлено).
2. Каждый call-site имеет fixup; линкер обязан учитывать addend релокации.
3. Таблица символов COFF не компактится: индексы в релокациях включают aux.
4. ILT/IAT заканчиваются нулевыми терминаторами.
5. MIR-верификатор запускается перед кодогеном; падение = баг фронтенда/ lowering.
