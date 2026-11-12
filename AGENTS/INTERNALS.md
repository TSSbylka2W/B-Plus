# Внутреннее устройство компилятора

Документ для тех, кто будет менять код. Здесь — что происходит с `.b+` от
первого байта до исполняемого файла, какие файлы за это отвечают и какие
инварианты нельзя ломать.

## 1. Карта пайплайна

```
исходник .b+
    │
    ▼
┌──────────────────────────────┐
│ frontend/syntax              │  лексер, токены, green/red tree
│ frontend/parser              │  AST (ProgramNode)
│ frontend/sema                │  имена, области, встроенные функции
└──────────────────────────────┘
    │
    ├──────────────────────────────┐
    ▼                              ▼
┌──────────────────────┐   ┌──────────────────────────────┐
│ bir_bplus_frontend   │   │ middle/pipeline              │
│ (текстовый путь)     │   │ AST → HIR → THIR → BIR → MIR │
│ AST → BIR            │   │ + верификаторы на каждом шаге│
└──────────────────────┘   └──────────────────────────────┘
    │                              │
    └──────────────┬───────────────┘
                   ▼
              BIR (SSA-ish IR)
                   │  middle/bir/lowering/cpu.zig
                   ▼
              MIR (машинно-независимый)
                   │  backend/mir/passes/verify.zig
                   │  backend/mir/passes/manager.zig
                   ▼
              x64 backend
              targets/x64/isel → regalloc → frame → encoder
                   │
                   ├── COFF → linker/native.zig → PE32+ (.exe)
                   └── ELF  → linker/elf_native.zig → ET_EXEC
```

## 2. Frontend

### 2.1 Лексер и токены

`frontend/syntax/`

- `lexer/scanner.zig` — превращает текст в токены.
- `token/token_kind.zig` — виды токенов.
- `token/keyword.zig` — ключевые слова.
- `token/operator.zig` — операторы.
- `token/token_stream.zig` — поток токенов для парсера.
- `syntax/green/*` — «зелёное» дерево (неизменяемые узлы).
- `syntax/red/*` — «красное» дерево (навигация с позициями).

Ключевые слова B+ (v1): `fn`, `let`, `mut`, `if`, `else`, `while`, `for`,
`return`, `break`, `continue`, `struct`, `enum`, `match`, `state`, `on`,
`transition`, `enter`, `exit`, `guard`, `import`, `as`, `true`, `false`,
`nil`, `and`, `or`, `not`, `in`, `unsafe`, `extern`, `pub`, `self`, `Self`.

Больше 40 ключевых слов не добавлять. Если конструкцию можно выразить
существующими — она не становится ключевым словом.

### 2.2 AST

`frontend/ast.zig` — главные типы:

- `ProgramNode` — корень: функции, состояния, импорты.
- `FunctionNode`, `StateDefNode`, `TransitionNode`, `VariableNode`.
- `MemoryMode` — `smart | precise | none`.
- `InlineHint` — `default | always_inline | no_inline`.
- `OwnershipHint` — `default | owned | borrowed`.

`frontend/parser/parser.zig` — рекурсивный спуск, восстановление после ошибок.

### 2.3 Sema

`frontend/sema/sema.zig`:

- строит области видимости;
- проверяет имена;
- регистрирует встроенные функции (`print`, `print_i64`, `print_f64`,
  `print_str`, `read_i64`, `bplus_exit`, `bplus_malloc`, `bplus_free`,
  `bpc_read_line`, `bpc_str_equal`);
- проверяет типы аргументов и возврата;
- результат — `SemaResult`.

`print(x)` выбирает конкретную функцию по типу аргумента: строка → `print_str`,
`f64` → `print_f64`, указатель → `print_str`, иначе → `print_i64`.

## 3. BIR — среднее представление

`middle/bir/`

### 3.1 Структуры

- `bir.zig` — модуль, функция, блок, инструкция, значение.
- `core/module.zig`, `core/function.zig`, `core/block.zig`,
  `core/instruction.zig`, `core/value.zig`, `core/types.zig`.
- `bir_types.zig` — таблица типов.
- `bir_cfg.zig` — CFG.

BIR-функция состоит из блоков, блок — из инструкций. Значения (`ValueId`)
имеют тип. Инструкции: арифметика, сравнения, вызовы, загрузка/запись,
ветвления, возврат, конвертации.

### 3.2 Текстовый frontend для B+

`middle/bir/bir_bplus_frontend.zig`

- `lowerProgram` — обходит `ProgramNode`.
- `lowerFunction` — тело обычной функции.
- `lowerStateMachine`, `lowerStateEntry`, `lowerStateExit` — PLAN-состояния.
- `lowerStmt`, `lowerExpr`, `lowerIf`, `lowerWhile`, `lowerFor`,
  `lowerBreak`, `lowerContinue`, `lowerCallExpr`, `lowerBodyStr`.

Важная деталь: **типы возврата функций собираются pre-pass'ом** в
`func_return_types` до понижения тел. Иначе рекурсивные и forward-вызовы
получают `void`, и MIR падает с `UndefinedVReg`. Это уже исправлено — не
ломать.

### 3.3 BIR → MIR

`middle/bir/lowering/cpu.zig`

- `lowerModuleToMir(allocator, mod)` — все функции.
- `lowerToMir(allocator, types, bir_func)` — одна функция.
- `lowerStateMachine(...)` — PLAN-машина состояний.

Результат — `[]mir.MFunction`.

## 4. MIR — машинно-независимый слой

`backend/mir/`

- `core/function.zig` — `MFunction`: блоки, vreg'и, инструкции.
- `core/opcode.zig` — опкоды.
- `core/operand.zig` — операнды (vreg, immediate, memory).
- `core/value.zig` — значения.
- `mir.zig` — публичный интерфейс.

### 4.1 Пассы

`backend/mir/passes/`

- `verify.zig` — верификатор MIR. Запускается до кодогена. Проверяет:
  - что каждый используемый vreg определён;
  - корректность вызовов (число аргументов);
  - корректность возвратов;
  - CFG-инварианты.
- `cleanup/copy_prop.zig` — распространение копий.
- `cleanup/dce.zig` — удаление мёртвого кода.
- `cleanup/peephole.zig` — локальные упрощения.
- `memory/addr_fold.zig` — свёртка адресов.
- `ssa/ssa_destroy.zig` — выход из SSA.
- `manager.zig` — порядок пассов.

Ошибка верификатора — это баг фронтенда или lowering'а, а не «шум».

## 5. x64 backend

`backend/targets/x64/`

### 5.1 Выбор инструкций

- `isel.zig` — диспетчер.
- `isel/integer.zig`, `isel/float.zig`, `isel/memory.zig`,
  `isel/control.zig`, `isel/conversions.zig`, `isel/calls`.
- `isel/plan.zig` — план на функцию.
- `isel/spill.zig` — вставка spill/reload.

### 5.2 Регистры и кадр

- `regalloc/allocator.zig`, `classes.zig`, `liveness.zig`, `spill.zig`.
- `frame/frame.zig` — пролог/эпилог, выравнивание стека.
- `abi.zig` — Win64 ABI: `rcx/rdu/xmm`-регистры, shadow space 32 байта.

### 5.3 Кодирование

- `encoder.zig`, `encoder/x64enc.zig` — байты инструкций.
- `codebuffer.zig` — буфер кода.
- `branches.zig` — ветвления и fixup'ы.
- `layout.zig` — раскладка.
- `lowering/lower.zig` — `emitCode`, `emitModule`, `emitSingleFunction`.
  Возвращает `EmitResult`:
  - `code` — машинный код;
  - `name_to_offset` — карта имён;
  - `call_fixups` — позиции rel32 для вызовов;
  - `func_starts` — начала функций.

## 6. Эмиттеры объектов

### 6.1 COFF (Windows)

`backend/object/coff/coff.zig`, `emitCoff(mfuncs)`:

1. `mir_x64.emitCode` → код + fixups.
2. Секция `.text` со всеми функциями.
3. Таблица символов: функции + undefined-импорты.
4. Релокации `REL32` для каждого call-site.
5. Заголовки COFF, строковая таблица.

Грабли: символы с aux-записями нельзя компактить — индексы в релокациях
включают aux.

### 6.2 ELF (Linux)

`backend/object/elf/elf.zig`, `emitElf(mfuncs)`:

1. `.text` — код.
2. `.rela.text` — `R_X86_64_PC32`, addend `-4`.
3. `.symtab`, `.strtab`, `.shstrtab`.
4. `ET_REL`, `EM_X86_64`.

Грабли: индекс символа в релокации **начинается с 1** (0 — null-символ).
Раньше из-за этого вызовы указывали на пустой символ; теперь `sym = idx + 1`.

## 7. Линкеры

### 7.1 PE — `linker/native.zig`

Вход: список COFF-объектов (пользовательский + `minrt.obj`).

1. Парсинг заголовков и секций.
2. Склейка `.text`, `.rdata`, `.data`, `.bss`.
3. Резолвинг символов: defined / undefined.
4. Undefined → импорт из `kernel32.dll`.
5. Построение `ILT` и `IAT` (обязательны нулевые терминаторы).
6. Thunk `jmp [rip+slot]` для прямых вызовов импортов.
7. Применение релокаций:
   - `ADDR64` (0x0001)
   - `ADDR32` (0x0002)
   - `ADDR32NB` (0x0003)
   - `REL32` (0x0004) и `REL32_1..5`
   - `SECTION` (0x000A)
   - `SECREL` (0x000B)
8. Запись PE32+:
   - `DOS`-заголовок;
   - `PE\0\0`;
   - `COFF`-заголовок;
   - `Optional Header` (PE32+);
   - таблицы секций;
   - каталог импорта;
   - каталог релокаций (пустой, ASLR off).

База: `0x140000000`. Subsystem: `3` (console) или `2` (windows).

### 7.2 ELF — `linker/elf_native.zig`

Вход: список `ET_REL`-объектов (пользовательский + `linuxrt.obj`).

1. Парсинг `e_shoff`, секций, `.symtab`/`.strtab`.
2. Классификация секций: `text | rodata | data | bss | skip`.
3. Раскладка по двум сегментам.
4. Сбор GOT-ссылок (`GOTPCREL*`).
5. Резолвинг глобальных/слабых символов.
6. Применение релокаций.
7. Запись `ET_EXEC` + двух `PT_LOAD`.

Важно: у `.symtab` поле `sh_info` — это **не индекс секции**, а индекс
первого глобального символа. Использовать `sh_link` для `.strtab`.
Это была реальная ошибка, из-за которой `linuxrt.obj` не читался.

## 8. Рантаймы

### 8.1 Windows — `runtime/minrt.c`

- Компилируется один раз в `minrt.obj`, вшивается в `bpc`.
- `__declspec(dllexport)` для всех функций.
- Импортирует только `kernel32.dll`.
- `bplus_start` вызывает `main`, затем `ExitProcess`.
- Пауза «Press any key» отключается переменной `BPC_RUN`.

### 8.2 Linux — `runtime/linuxrt.zig`

- `no_std`, без libc.
- Все экспорты — `callconv(.Win64)`, потому что backend использует Win64 ABI.
- Syscall'ы: `read` (0), `write` (1), `mmap` (9), `exit` (60).
- Свой `itoa` и формат `f64` без libc.
- `bplus_start` вызывает `main` и делает `exit`.

Пересборка: `zig build runtime-linux`.

## 9. PLAN (второй поддомен)

`compiler/plan/` и `runtime/plan/`

- `plan/ir/plan.zig` — IR состояний.
- `plan/lowering/from_ast.zig` — AST → PLAN IR.
- `plan/lowering/plan_to_bir.zig` — PLAN IR → BIR.
- `plan/codegen/plan_codegen.zig` — генерация диспетчера.
- `plan/analysis/verifier.zig` — проверки (детерминизм, жизненный цикл,
  достижимость, dispatch).
- `runtime/plan/*` — среда исполнения: контекст, машина, CLI-адаптер, C-ABI.

P3 реализует полноценный event loop в `plan_to_bir.zig`:

- слоты переменных состояний: `main` аллоцирует `*T` и передаёт их в
  entry/exit/guard/transition-хуки, поэтому значения живут между переходами;
- статическая цепочка `fire`: `fire_events` резолвится во время компиляции,
  на каждое событие выбирается обработчик текущего состояния; несколько `on`
  с guard для одного события образуют цепочку проверок в порядке объявления;
- `fire stdin`: `main` читает строки через `bpc_read_line`, сравнивает их с
  известными событиями через `bpc_str_equal`; EOF завершает цикл;
- guard-функции `bool`, `-> Self` без повторного `exit`/`entry`, тела переходов;
- `always`: после `entry` состояния (и после каждого перехода в него)
  генерируется цепочка проверок guard'ов и переходов; цепочка разворачивается
  на этапе компиляции, цикл замыкается обратным ребром на уже созданный
  `always_check_*`, поэтому guard перепроверяется на каждой итерации;
- пользовательский `entry main` переименовывается в `__plan_user_main` и
  вызывается из сгенерированного `main` до инициализации машины.

`__plan_event_dispatch` больше не заглушка: legacy MIR-путь
(`cpu.zig::lowerStateMachine` + `isel/plan.zig::selectEventDispatch`) читает
числовой id события через `read_i64`. Name-based диспетчер строится только в
verified pipeline.

## 10. Верифицированный пайплайн

`compiler/middle/pipeline/pipeline.zig`

- `runVerifiedPipeline` — AST → HIR → THIR → BIR → MIR с верификацией.
- `runFullVerifiedPipeline` — плюс machine IR.
- `CheckReporter` — отчёт по стадиям.

`compiler/verifier/verified_*.zig` — обёртки, гарантирующие, что дальше
передаётся проверенная структура.

Цель P2 — перевести `.b+` полностью на этот путь и удалить текстовый
`bir_bplus_frontend`.

## 11. Пример: что происходит с `hello.b+`

```b+
fn main() {
    print("Hello, B+")
}
```

1. Лексер: `fn`, `main`, `(`, `)`, `{`, `print`, строка, `}`.
2. Парсер: `ProgramNode` с одной функцией `main`.
3. Sema: `print` — встроенная, аргумент — строка → `print_str`.
4. BIR: функция `main`, блок `entry`, инструкция `call print_str("...")`.
5. MIR: `call` с указателем на строку в `.rdata`.
6. x64: пролог, загрузка адреса строки, `call` + fixup, эпилог.
7. COFF/ELF: код + релокация на `print_str`.
8. Линкер: `print_str` резолвится в рантайме, строка — в `.rdata`.
9. Результат: `Hello, B+`.

## 12. Инварианты

1. Типы возврата функций известны до понижения тел.
2. Каждый call-site имеет fixup; линкер учитывает addend.
3. COFF-символы с aux не компактятся.
4. `ILT`/`IAT` заканчиваются нулями.
5. ELF-релокация ссылается на символ по индексу `idx + 1`.
6. `.symtab.sh_link` — строковая таблица, `sh_info` — не секция.
7. Linux-рантайм — только Win64 ABI и raw syscall'ы.
8. MIR-верификатор всегда запускается перед кодогеном.
9. Никаких комментариев в коде.
10. Один исходник — обе платформы.

## 13. Где что искать

| Задача | Файлы |
|--------|-------|
| Новый синтаксис | `frontend/syntax/*`, `frontend/parser/*`, `frontend/ast.zig` |
| Новая встроенная функция | `frontend/sema/sema.zig`, `runtime/minrt.c`, `runtime/linuxrt.zig` |
| Ошибка lowering'а | `middle/bir/bir_bplus_frontend.zig`, `middle/bir/lowering/cpu.zig` |
| Ошибка кодогена | `backend/targets/x64/isel/*`, `encoder/*` |
| Ошибка COFF | `backend/object/coff/coff.zig`, `linker/native.zig` |
| Ошибка ELF | `backend/object/elf/elf.zig`, `linker/elf_native.zig` |
| Ошибка рантайма | `runtime/minrt.c`, `runtime/linuxrt.zig` |
| PLAN | `compiler/plan/*`, `runtime/plan/*` |
