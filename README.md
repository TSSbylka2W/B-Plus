# B+ 0.2.2 — компилятор языка B+ (Frontend → HIR → THIR → BIR → MIR → Targets)

> English version: second half of this file.

**B+** компилирует `.b+` файлы напрямую в машинный код x64 и упаковывает в Windows PE (.exe/.dll).
Никаких ассемблеров, линкеров, LLVM — весь кодогенератор и оптимизатор написаны с нуля на Zig.

## Документация

Документация разбита на несколько документов со ссылками друг на друга.

- [docs/README.md](docs/README.md) — индекс всей документации;
- [AGENTS/README.md](AGENTS/README.md) — точка входа для ИИ-агентов;
- [docs/LANGUAGE.md](docs/LANGUAGE.md) — спека языка;
- [docs/ROADMAP.md](docs/ROADMAP.md) — дорожная карта до продакшена;
- [AGENTS/ARCHITECTURE.md](AGENTS/ARCHITECTURE.md) — устройство компилятора;
- [AGENTS/COMMANDS.md](AGENTS/COMMANDS.md) — все команды.
- [GitLab Releases](https://gitlab.com/vibecodersru/B-Plus/-/releases) — готовые архивы `bpc` для Windows и Linux.

### Что нового в 0.2.2

- Исправлена раскладка стека: spill-слоты больше не перекрывают массивы
  (`[N]i64`), корректная сортировка вставками на малых массивах
- Переписан регалокатор без splitting по vreg; loop-carried значения больше
  не рематериализуются как константы
- Short-circuit для `&&` и `||`
- Бенчмарки против Rust/C++: `benchmarks/` + `benchmarks/rust/`
- Версия `0.2.2` в `bpc --version`

### Что нового в 0.2.1

- Проверка границ массивов `[N]T`: `panic: index out of bounds`, код выхода `134`
- Литералы структур: `var p = Point { x: 10, y: 20 }` (любой порядок полей, zero-fill)
- Комментарии `//` и `--` в любой строке тела функции, включая строчные
- Версия `0.2.1` в `bpc --version`
- E2E: 17 кейсов, покрывающих METAL и PLAN, Windows и ELF-образы

- Новая архитектура: Frontend → HIR → BIR → MIR → Targets
- Разделение слоёв: frontend / middle(BIR) / backend(MIR) / targets
- Новый BIR Core: типизированные Module, Function, Block, Value, Instruction, TypeSystem
- BIR Optimizer и Analysis: PassManager, CFG, AnalysisManager
- Новый MIR Core: MFunction, MBlock, MInst, Operand, Opcode, Phi
- Target Backend: common + x64 (ISel, encoder, frame manager, regalloc)
- Рефакторинг MIR: CMP/SETCC, 4-operand IDiv, новый Ret, CondCode для FCmp
- Исправлены critical edge, Phi lowering и проблемы vreg
- Полный pipeline: BIR → MIR → x64 → executable
- Парсер теперь syntax-only: убран Dialect из парсера, валидация домена перенесена на этап HIR
- AST реорганизован: `ProgramNode { common, plan, metal }` — общие конструкции, план и метал отдельно
- Единый файл `.b+` для обоих доменов (ранее `.plan` / `.metal` отдельно)
- Слой Frontend: парсер не знает о доменах, принимает весь синтаксис, валидация на HIR
- Слой Middle (BIR): верификатор разбит на 7 модулей (verify/cfg, verify/ssa, verify/phi, verify/function, verify/types, verify/memory, verify/instructions), CFG строится из терминаторов на лету
- Слой Backend (MIR): CMP_FLAGS+SETCC, 4-operand IDiv, Ret как union, CondCode для FCmp
- Слой Targets: common + x64 (ISel, encoder, frame manager, regalloc)
- BIR Verifier: модульная система верификации из 7 модулей (CFG, SSA, phi, функции, типы, память, инструкции)
- Структурированная диагностика: коды ошибок, контекст инструкций, список ошибок для интеграции с тулами
- CFG bounds checking: некорректные адреса переходов ловятся вместо panic
- SSA verification: тесты на use-before-def и нарушение доминантности
- Исправлены E2E тесты верификатора: правильный порядок инструкций (терминатор последний), phi incoming через alloc.dupe
- Исправлен buildCFG: проверка границ перед доступом к блокам по индексу
- **HIR Unification**: удалён `middle/hir/` (дублирующий tree-based HIR). `StateItem`, `KernelItem`, `HirAttr`, `DispatchSize` перенесены в единый `frontend/hir/item.zig`. Pipeline: `AST → Unified HIR → TIR → BIR → MIR → x64`
- **THIR (Typed HIR)** — новый слой между HIR и BIR. Статически типизированная IR: `ValueDef` (ty, storage, expr), `ThirExpr` (18 вариантов), `ThirStmt` (9 вариантов), `Terminator` (6 вариантов), `CastKind` (16 вариантов). Pipeline расширен: `AST → Unified HIR → THIR → BIR → MIR → x64`
- **HIR → THIR lowering**: `LowerContext` с привязкой `ValueId → ExprId`, `classifyCast()` для определения kind кастов, трансляция state/event declarations
- **THIR → BIR lowering**: модель `ValueBinding` (ssa/stack_slot/address) для корректного SSA. Indirection `ValueId → ExprId → Expr` вместо прямого индекса. `emitPhi`, `param_map`, проекции Place с отслеживанием типов
- **Memory/ownership**: исправлен контракт владения `MFunction` — backend мутирует переданные mfuncs, защита от shallow-copy deinit и use-after-free при `emitModule`
- **Тесты**: `test-thir`, `test-thir-to-bir`, `test-backend`, `test-cpu`, `test-fuzz`; новый `src/compiler/test_exports.zig` — единый экспорт compiler modules, исправлены Zig module boundaries
- **Backend validation**: MIR verification, x64 IR verification, register/operand/instruction validation
- **`bpc check`**: прогон программы через все верифицируемые слои (Parser → HIR → THIR → BIR → MIR → x64) без кодогенерации; `PASS`/`FAIL` по слоям
- **`bpc doctor`**: health-check компилятора — рантайм, линкер, полный верифицируемый pipeline на встроенной программе, итог `Compiler stability: OK`

---

## Что такое B+

**B+** — это язык программирования, который превращает написанный код прямо в готовую программу для Windows (.exe или .dll).
В отличие от многих языков, B+ не использует внешние компиляторы или линкеры — весь процесс сборки выполняет собственный компилятор.

Код B+ хранится в файлах с расширением: `example.b+`

В B+ есть два основных режима программирования:

### PLAN — описание логики состояний

PLAN нужен, когда программа должна работать как набор состояний и переключаться между ними по событиям.

Например:
- меню игры
- состояния персонажа
- игровые режимы
- сетевые протоколы
- обработчики событий

```rust
state Locked {
    on open [key == 1] -> Opened
    entry {
        print("locked\n")
    }
}

state Opened {
    on close -> Locked
    entry {
        print("opened\n")
    }
}
```

Что здесь происходит:
- Программа начинает в состоянии `Locked`
- Если приходит событие `open` и есть ключ (`key == 1`) — переходит в `Opened`
- При входе в состояние выполняется код внутри `entry`

### METAL — обычное программирование

METAL предназначен для создания обычного кода:
- функций
- алгоритмов
- вычислений
- работы с памятью
- низкоуровневых систем

```rust
fn fibonacci(n: i64) -> i64 {
    if n <= 1 {
        return n;
    }

    return fibonacci(n - 1) + fibonacci(n - 2);
}
```

Этот код создаёт функцию вычисления чисел Фибоначчи.

### Один язык — два подхода

PLAN и METAL используют один синтаксис B+, но предназначены для разных задач:

| Режим | Назначение |
|-------|------------|
| PLAN | логика состояний и событий |
| METAL | алгоритмы и системный код |

Компилятор сам определяет, к какому режиму относится код.

B+ объединяет простоту языков высокого уровня с контролем системного программирования, позволяя создавать как игровую логику, так и низкоуровневые программы.

Самый простой способ проверить, что компилятор работает:

1. Создайте или возьмите любой файл B+, например:

```
hello.b+
```

2. Перетащите файл **`hello.b+`** мышкой прямо на **`bpc.bat`**.

3. Компилятор автоматически:
   - скомпилирует программу;
   - создаст рядом файл **`hello.exe`**;
   - сразу запустит его.

Если после перетаскивания появился `hello.exe` и программа выполнилась — значит компилятор установлен и работает правильно.

---

## Содержание

1. [Быстрый старт](#1-быстрый-старт)
2. [Команды компилятора](#2-команды-компилятора)
3. [Синтаксис языка (.b+)](#3-синтаксис-языка)
4. [METAL](#4-metal)
5. [Типы данных](#5-типы-данных)
6. [Примеры](#6-примеры)
7. [Оптимизатор BIR — бенчмарки и архитектура](#7-оптимизатор-bir--бенчмарки-и-архитектура)
8. [Сборка из исходников](#8-сборка-из-исходников)
9. [Структура проекта](#9-структура-проекта)
10. [Лицензия](#10-лицензия)
11. [Контакты](#11-контакты)

---

## 1. Быстрый старт

Перетащи файл `.b+` на `bpc.bat` — скомпилирует в `.exe` и запустит.

Или через консоль:
```bash
zig\zig-out\bin\bpc.exe run hello.b+
```

### Самый простой способ проверить, что компилятор работает

1. Создайте файл `hello.b+` в папке `C:\B-Plus`:

```
state Hello {
    entry { print("Hello World!\n") }
}
```

2. Перетащите файл **`hello.b+`** мышкой прямо на **`bpc.bat`**.

3. Компилятор автоматически:
   - скомпилирует программу;
   - создаст рядом файл **`hello.exe`**;
   - сразу запустит его.

Если после перетаскивания появился `hello.exe` и программа выполнилась — значит компилятор установлен и работает правильно.

---

## 2. Команды компилятора

### Синтаксис

```text
bpc run   <входной.b+>              — скомпилировать и сразу запустить
bpc dll   <входной.b+>              — скомпилировать в DLL
bpc hlsl  <входной.b+>              — сгенерировать HLSL шейдер
bpc mir   <входной.b+>              — сгенерировать COFF .obj
bpc bpl   <входной.b+>              — понизить B+ до BIR и вывести
bpc ir    <входной.b+>              — вывести BIR pipeline
bpc cfg   <входной.b+>              — вывести граф потока управления
bpc dom   <входной.b+>              — вывести дерево доминирования
bpc loops <входной.b+>              — вывести иерархию циклов
bpc check <входной.b+>              — проверить все слои без кодогенерации
bpc strict <входной.b+>             — строгий чекер
bpc test  <тест.bpt>                — запустить тест
```

#### `bpc dll <input.b+> [-o <output.dll>] [-exports <name1,name2,...>]`

Компилирует `.b+` файл в DLL с таблицей экспорта. Все `export entry` или
перечисленные в `-exports` становятся экспортируемыми функциями.

| Шаг | Описание |
|-----|----------|
| 1 | Читает файл `.b+` целиком в память |
| 2 | Разбирает (парсит) исходный код в AST |
| 3 | Генерирует машинный код x64 с DllMain (возвращает TRUE) |
| 4 | Создаёт таблицу импорта (kernel32.dll + runtime) |
| 5 | Строит таблицу экспорта (Export Directory Table, EAT, ENPT, EOT) с сортировкой ENPT по алфавиту (требование Windows для `GetProcAddress`) |
| 6 | Упаковывает всё в формат PE (DLL), секция `.text` — RWX (`0xE0000020`) |
| 7 | Записывает результат на диск |

**Примеры:**
```bash
bpc dll test.b+ -o test.dll -exports Init,Update
bpc dll module.b+
```

#### `bpc hlsl <input.b+> [-o <output.hlsl>]`

Генерирует HLSL-скелет из описания pipeline в `.b+`.

| Шаг | Описание |
|-----|----------|
| 1 | Читает файл `.b+` целиком в память |
| 2 | Разбирает `pipeline Name { resource ... pass ... }` |
| 3 | Понижает описание в BIR (`bir/lowering/lower.zig`) |
| 4 | Проверяет BIR верификатором |
| 5 | Генерирует HLSL (`bir_hlsl.zig`) и пишет файл |

**Пример:**
```bash
bpc hlsl pipeline.b+ -o pipeline.hlsl
```

Тот же BIR можно посмотреть командами `bpc ir`, `bpc cfg`, `bpc dom`,
`bpc loops`. Эти команды (как и `bpc hlsl`) работают с GPU-pipeline описанием
`pipeline Name { resource ... pass ... }` — пример: `examples/gpu/blur.b+`.

#### `bpc run <input.b+>`

Что делает:

| Шаг | Описание |
|-----|----------|
| 1 | Компилирует `<input>.exe` |
| 2 | Запускает полученный `.exe` |
| 3 | Перехватывает stdout и печатает в консоль |
| 4 | Возвращает код завершения программы |

**Примеры:**
```bash
bpc run traffic.b+    — компилирует и сразу запускает
bpc run hello.b+      — компилирует и сразу запускает
```

#### `bpc check <input.b+>`

Проверяет программу через все верифицируемые слои компилятора (Parser → HIR → THIR → BIR → MIR → x64) без кодогенерации. Выводит `PASS` для каждого слоя.

```bash
bpc check hello.b+    — проверить программу, не компилируя
```

Код возврата: `0` — все слои проверены, `1` — ошибка (указывается слой).

#### `bpc doctor`

Health-check компилятора: наличие встроенных рантаймов (`minrt.obj`, `linuxrt.obj`), наличие собственного PE/ELF-линкера, прогон встроенной программы через полный верифицируемый pipeline.

```bash
bpc doctor            — проверка здоровья компилятора
```

### Коды возврата

| Код | Значение |
|-----|----------|
| 0 | Успех |
| 1 | Ошибка: неверные аргументы или файл не найден |
| >0 | Код завершения скомпилированной программы (при использовании `run`) |

### Примечания

- Компилятор **не использует** внешние ассемблеры, линкеры или LLVM — весь машинный код генерируется самостоятельно.
- Команда `bpc run` компилирует в `.exe` и сразу запускает.

---

## 3. Синтаксис языка

Справочник разбит по темам, чтобы каждую конструкцию можно было читать
отдельно:

| Тема | Документ |
|------|----------|
| Состояния, события, guard, тело перехода | [docs/language/plan.md](docs/language/plan.md) |
| Переменные и присваивания | [docs/language/variables.md](docs/language/variables.md) |
| Типы и литералы | [docs/language/types.md](docs/language/types.md) |
| Операторы | [docs/language/operators.md](docs/language/operators.md) |
| `if`, `while`, `for` | [docs/language/control-flow.md](docs/language/control-flow.md) |
| Функции | [docs/language/functions.md](docs/language/functions.md) |
| Массивы и срезы | [docs/language/collections.md](docs/language/collections.md) |
| Структуры и enum | [docs/language/structs-enums.md](docs/language/structs-enums.md) |
| Комментарии | [docs/language/comments.md](docs/language/comments.md) |
| Ошибки и диагностика | [docs/language/diagnostics.md](docs/language/diagnostics.md) |

Полный индекс: [docs/language/README.md](docs/language/README.md).

### 3.1 Минимальный пример PLAN

```b+
state Hello {
    entry { print("Hello, world!\n") }
}
```

### 3.2 Минимальный пример METAL

```b+
fn main() {
    print("Hello, B+\n")
}
```

## 4. METAL

METAL — обычный код: функции, переменные, `if`/`while`/`for`, операторы.
Подробный обзор: [docs/language/metal.md](docs/language/metal.md).

## 5. Типы данных

| Тип | Размер (байт) |
|-----|---------------|
| `i8`, `u8`, `byte`, `bool` | 1 |
| `i16`, `u16`, `short`, `half` | 2 |
| `i32`, `u32` | 4 |
| `i64`, `u64`, `int`, `uint` | 8 |
| `f32`, `float` | 4 |
| `f64` | 8 |
| `*T` | 8 |

Подробно: [docs/language/types.md](docs/language/types.md).

---

## 6. Примеры

### Светофор

```b+
state Green {
    on timer -> Yellow
    entry { print("GREEN\n") }
}

state Yellow {
    on timer -> Red
    entry { print("YELLOW\n") }
}

state Red {
    on timer -> Green
    entry { print("RED\n") }
}

fire timer
fire timer
fire timer
```

### Счётчик (METAL)

```b+
fn main() {
    var sum: i64 = 0
    for i in 0..4 {
        sum += i
    }
    print_i64(sum)
}
```

### Охраняемый переход

```b+
state Door {
    on open [false] -> Broken
    on knock [true] -> Opened
    entry { print("locked\n") }
    exit  { print("unlock\n") }
}

state Opened {
    entry { print("opened\n") }
}

state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
```

---
## 7. Оптимизатор BIR — бенчмарки и архитектура

### Архитектура backend

Backend компилятора построен по архитектуре, аналогичной LLVM:

```
BIR (SSA)  ──── MIR (Machine IR)  ──── x64 Machine Code
  │                    │                        │
  ├─ mem2reg           ├─ SSA destruction        ├─ Linear Scan RA
  ├─ cfgsimplify        ├─ addr_fold (LEA)        ├─ Frame Manager
  ├─ SCCP               ├─ copy propagation       ├─ Instruction Encoder
  ├─ InstCombine         ├─ DCE                    └─ COFF/PE
  ├─ ConstantFolding     └─ peephole
  ├─ GVN
  ├─ LICM
  ├─ Unroll
  └─ DCE
```

### BIR Optimization Pipeline

| Проход | Описание |
|--------|----------|
| **mem2reg** | Продвижение памяти в SSA-регистры |
| **cfgsimplify** | Упрощение графа потока управления |
| **SCCP** | Распространение условных констант |
| **InstCombine** | Алгебраические тождества, свёртка сравнений |
| **ConstantFolding** | Вычисление константных выражений, max/min |
| **GVN** | Глобальная свёртка значений (CSE для commutative ops) |
| **LICM** | Вынос инвариантов из циклов |
| **Unroll** | Развёртка коротких циклов |
| **DCE** | Удаление мёртвого кода |

### MIR Optimization Pipeline

| Проход | Описание |
|--------|----------|
| **SSA Destruction** | Замена phi на mov через CopyProp |
| **AddrFold** | Синтез LEA из адресной арифметики [base+index*scale+disp] |
| **Copy Propagation** | Распространение копий (3 итерации) |
| **DCE** | Удаление мёртвого кода |
| **Peephole** | Константная свёртка, оптимизация сравнений |

### Бенчмарки оптимизаций

## 8. Сборка из исходников

Требуется только [Zig](https://ziglang.org/) **0.14.1** (проверенная версия).
Ассемблер, внешний линкер, LLVM, MSVC и Windows SDK не нужны: PE/ELF пишутся
собственным кодом компилятора.

Если `ziglang.org` недоступен, тулчейн можно поставить с PyPI-зеркала:

```powershell
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1 -Source pypi
```

```bash
cd zig
zig build          # собирает рантайм src/runtime/minrt.obj и компилятор bpc.exe
```

Рантайм `src/runtime/minrt.obj` — генерируемый артефакт: он собирается из
`src/runtime/minrt.c`, поэтому чистый клон репозитория собирается без ручных шагов.
Пересобрать рантайм отдельно:

```bash
cd zig
zig build runtime
# или без zig build:
powershell -ExecutionPolicy Bypass -File ../tools/build_runtime.ps1
```

Тесты:

```bash
cd zig
zig build test
```

Проверка окружения (рантаймы, PE/ELF-линкер, все слои компилятора):

```bash
zig\zig-out\bin\bpc.exe doctor
```

После сборки:

```bash
zig\zig-out\bin\bpc.exe run example.b+
```

---

## 9. Структура проекта

### Архитектура компилятора

```
Frontend (парсер, AST, семантика)
    │
    ▼
HIR (High-Level IR) — BIR SSA
    │  mem2reg → cfgsimplify → SCCP → InstCombine → ConstantFolding
    │  → GVN → Unroll → LICM → ForwardStoreToLoad → DeadStoreElimination → DCE
    ▼
MIR (Machine IR) — target-independent
    │  SSA Destroy → AddrFold → CopyProp → Peephole ×3 → DCE
    ▼
Targets (code generation)
    │  ISEL → RegAlloc → Encoding
    ▼
Object (PE/COFF → .exe)
```

---

## 10. Лицензия

MIT License

```text
MIT License

Copyright (c) 2025 bylka2W

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 11. Контакты

- **GitHub**: [github.com/bylka2W](https://github.com/bylka2W)
- **Репозиторий**: [github.com/bylka2W/B-Plus](https://github.com/bylka2W/B-Plus)
- **GitVerse**: [gitverse.ru/bylka2W/B-Plus](https://gitverse.ru/bylka2W/B-Plus)
- **GitFlic**: [gitflic.ru/project/bylka2w/b-plus](https://gitflic.ru/project/bylka2w/b-plus)
- **GitLab**: [gitlab.com/bylka2W/b-plus](https://gitlab.com/bylka2W/b-plus)
- **Автор**: bylka2W

---

---

# B+ 0.2.2 — the B+ language compiler (Frontend → HIR → THIR → BIR → MIR → Targets)

**B+** compiles `.b+` files directly to x64 machine code and packages them into Windows PE executables (.exe/.dll).
No assemblers, linkers, or LLVM — the entire code generator and optimizer are written from scratch in Zig.

### What's new in 0.2.2

- Fixed stack-slot layout: spill slots no longer overlap `[N]i64` arrays,
  insertion sort on small arrays now produces correct results
- Register allocator rewritten without per-vreg splitting; loop-carried values
  are no longer rematerialised as constants
- Short-circuit evaluation for `&&` and `||`
- Benchmarks against Rust/C++: `benchmarks/` + `benchmarks/rust/`
- Version `0.2.2` via `bpc --version`

### What's new in 0.2.1

- Array bounds checks `[N]T`: `panic: index out of bounds`, exit code `134`
- Struct literals: `var p = Point { x: 10, y: 20 }` (any field order, zero-fill)
- `//` and `--` comments on any body line, including trailing comments
- Version `0.2.1` via `bpc --version`
- E2E: 17 cases covering METAL and PLAN, Windows and ELF images

- **Frontend → HIR → BIR → MIR → Targets architecture** — full compiler migration to a
  multi-level architecture inspired by LLVM/rustc with strictly one-way dependency flow.
- **frontend / middle / backend split** — compiler source moved from flat `compiler/parser/`
  and `compiler/backend/bir/` into `compiler/frontend/`, `compiler/middle/bir/`,
  `compiler/backend/mir/`, `compiler/backend/targets/`.
- **BIR core module** — new `bir/core/` with typed `Module`, `Function`, `Block`, `Value`,
  `Instruction` and a `TypeSystem`.
- **BIR optimizer framework** — `bir/optimizer/` with `PassManager` and `PassResult` for
  building optimization pipelines.
- **BIR analysis** — `bir/analysis/` with `AnalysisManager` and `cfg.zig` (CFG construction).
- **MIR core module** — `mir/core/` with typed `MFunction`, `MBlock`, `MInst`, `MOperand`,
  `MOpcode`, `PhiInst`, `PhiIncoming`.
- **Targets abstraction** — `targets/common/` (shared target) and `targets/x64/` with
  instruction selection (`isel/`), encoder, frame manager, register allocator.
- **Critical edge fix** — fixed `testCriticalEdgePhi` hang: epilogue now emitted after each
  block ending with `ret`, preventing infinite loop when critical edge splitting places
  blocks after a return block.
- **MIR instruction model refactoring** — CMP_FLAGS + SETCC: `CmpInst` no longer writes a
  destination (FLAGS-only); new `SetCCInst` materializes the comparison result into a vreg.
  `IDivInst` is now 4-operand (dividend, divisor, quotient, remainder). `RetInst` is a
  union (void/value). `FCmpInst` uses `CondCode` enum instead of raw `u8`.
- **Safe defaults for unregistered vregs** — all `orelse unreachable` in x64 ISel replaced
  with safe defaults (`.gpr` / `.i64`), preventing panics when vreg registration is
  missing.
- **9/9 BIR → MIR → x64 → execute E2E tests pass** (was 7/8).
- **BIR Verifier overhaul** — modular verification system with 7 specialized verifier modules
  (CFG correctness, SSA form, phi nodes, function invariants, type checking, memory safety,
  instruction validity).
- **HIR Unification**: removed `middle/hir/` (duplicate tree-based HIR). `StateItem`,
  `KernelItem`, `HirAttr`, `DispatchSize` moved into unified `frontend/hir/item.zig`.
  Pipeline: `AST → Unified HIR → TIR → BIR → MIR → x64`
- **Structured diagnostics** — error codes, per-instruction context, structured error lists
  for tooling integration.
- **CFG bounds checking** — out-of-range branch targets are now caught and reported instead
  of panicking.
- **SSA verification** — tests for use-before-def detection and dominance violation detection.
- **Verifier E2E test fixes** — correct instruction ordering (terminator must be last), phi
  incoming slices use `alloc.dupe`, return values use phi.
- **buildCFG bounds check** — CFG construction validates block indices before access.
- **Parser is now syntax-only** — `Dialect` removed from parser; domain validation moved to HIR lowering stage.
- **AST restructured** — `ProgramNode { common, plan, metal }` separating shared constructs from domain-specific ones.
- **Unified `.b+` extension** for both domains (previously separate `.plan` / `.metal`).
- **Frontend layer** — parser is domain-agnostic, accepts all syntax, validation happens at HIR.
- **Middle layer (BIR)** — verifier split into 7 modules under `verify/` directory (cfg, ssa, phi, function, types, memory, instructions); CFG built on-demand from terminators.
- **Backend layer (MIR)** — CMP_FLAGS+SETCC, 4-operand IDiv, Ret as union, CondCode for FCmp.
- **Targets layer** — common + x64 (ISel, encoder, frame manager, regalloc).

---

## What is B+

**B+** is a programming language that turns written code directly into a ready Windows program (.exe or .dll).
Unlike many languages, B+ doesn't use external compilers or linkers — the entire build process is handled by its own compiler.

B+ code is stored in files with the extension: `example.b+`

B+ has two main programming modes:

### PLAN — state logic description

PLAN is used when a program should work as a set of states and switch between them by events.

For example:
- game menus
- character states
- game modes
- network protocols
- event handlers

```rust
state Locked {
    on open [key == 1] -> Opened
    entry {
        print("locked\n")
    }
}

state Opened {
    on close -> Locked
    entry {
        print("opened\n")
    }
}
```

What happens here:
- The program starts in state `Locked`
- If event `open` arrives and there is a key (`key == 1`) — transitions to `Opened`
- When entering a state, the code inside `entry` is executed

### METAL — regular programming

METAL is designed for writing regular code:
- functions
- algorithms
- computations
- memory management
- low-level systems

```rust
fn fibonacci(n: i64) -> i64 {
    if n <= 1 {
        return n;
    }

    return fibonacci(n - 1) + fibonacci(n - 2);
}
```

This code creates a Fibonacci number calculation function.

### One language — two approaches

PLAN and METAL use the same B+ syntax but are designed for different tasks:

| Mode | Purpose |
|------|---------|
| PLAN | state and event logic |
| METAL | algorithms and systems code |

The compiler determines automatically which mode the code belongs to.

B+ combines the simplicity of high-level languages with the control of systems programming, allowing you to create both game logic and low-level programs.

---

## Table of Contents

1. [Quick Start](#1-quick-start)
2. [Compiler Commands](#2-compiler-commands)
3. [Language Syntax](#3-language-syntax)
4. [METAL](#4-metal)
5. [Data Types](#5-data-types)
6. [Examples](#6-examples)
7. [BIR Optimizer — Benchmarks & Architecture](#7-bir-optimizer--benchmarks--architecture)
8. [Building from Source](#8-building-from-source)
9. [Project Structure](#9-project-structure)
10. [License](#10-license)
11. [Contact](#11-contact)

---

## 1. Quick Start

Drag a `.b+` file onto `bpc.bat` — it compiles to `.exe` and runs it.

Or from the command line:
```bash
zig\zig-out\bin\bpc.exe run hello.b+
```

### Quick verification that the compiler works

1. Create a file `hello.b+` in the `C:\B-Plus` folder:

```
state Hello {
    entry { print("Hello World!\n") }
}
```

2. Drag the **`hello.b+`** file onto **`bpc.bat`**.

3. The compiler will automatically:
   - compile the program;
   - create a **`hello.exe`** file next to it;
   - run it immediately.

If `hello.exe` appeared and the program ran — the compiler is installed and working correctly.

---

## 2. Compiler Commands

### Syntax

```text
bpc run   <input.b+>              — compile and run immediately
bpc dll   <input.b+>              — compile to DLL
bpc hlsl  <input.b+>              — generate HLSL shader code
bpc mir   <input.b+>              — generate COFF .obj
bpc bpl   <input.b+>              — lower B+ to BIR and dump
bpc ir    <input.b+>              — dump BIR pipeline
bpc cfg   <input.b+>              — dump control flow graph
bpc dom   <input.b+>              — dump dominator tree
bpc loops <input.b+>              — dump loop hierarchy
bpc check <input.b+>              — verify all layers without codegen
bpc strict <input.b+>             — strict checker
bpc test  <test.bpt>              — run test
```

#### `bpc hlsl <input.b+> [-o <output.hlsl>]`

Generates an HLSL skeleton from a `.b+` pipeline description.

| Step | Description |
|------|-------------|
| 1 | Reads the entire `.b+` file |
| 2 | Parses `pipeline Name { resource ... pass ... }` |
| 3 | Lowers the pipeline description to BIR (`bir/lowering/lower.zig`) |
| 4 | Verifies BIR |
| 5 | Generates HLSL (`bir_hlsl.zig`) and writes the file |

**Example:**
```bash
bpc hlsl pipeline.b+ -o pipeline.hlsl
```

The same BIR can be inspected with `bpc ir`, `bpc cfg`, `bpc dom`, and
`bpc loops`. Like `bpc hlsl`, these commands read a GPU pipeline description
`pipeline Name { resource ... pass ... }` — see `examples/gpu/blur.b+`.

#### `bpc run <input.b+>`

What it does:

| Step | Description |
|------|-------------|
| 1 | Compiles `<input>.exe` |
| 2 | Runs the resulting `.exe` |
| 3 | Captures stdout and prints to console |
| 4 | Returns the program exit code |

**Examples:**
```bash
bpc run traffic.b+    — compiles and runs immediately
bpc run hello.b+      — compiles and runs immediately
```

### Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Error: invalid args or file not found |
| >0 | Exit code of the compiled program (when using `run`) |

### Notes

- The compiler does **not** use external assemblers, linkers, or LLVM — all machine code is self-generated.
- `bpc run` compiles to `.exe` and runs it immediately.

---

## 3. Language Syntax

The reference is split by topic:

| Topic | Document |
|-------|----------|
| States, events, guards, transition bodies | [docs/language/en/plan.md](docs/language/en/plan.md) |
| Variables and assignments | [docs/language/en/variables.md](docs/language/en/variables.md) |
| Types and literals | [docs/language/en/types.md](docs/language/en/types.md) |
| Operators | [docs/language/en/operators.md](docs/language/en/operators.md) |
| `if`, `while`, `for` | [docs/language/en/control-flow.md](docs/language/en/control-flow.md) |
| Functions | [docs/language/en/functions.md](docs/language/en/functions.md) |
| Arrays and slices | [docs/language/en/collections.md](docs/language/en/collections.md) |
| Structs and enums | [docs/language/en/structs-enums.md](docs/language/en/structs-enums.md) |
| Comments | [docs/language/en/comments.md](docs/language/en/comments.md) |
| Errors and diagnostics | [docs/language/en/diagnostics.md](docs/language/en/diagnostics.md) |

Full index: [docs/language/en/README.md](docs/language/en/README.md).

### 3.1 Minimal PLAN example

```b+
state Hello {
    entry { print("Hello, world!\n") }
}
```

### 3.2 Minimal METAL example

```b+
fn main() {
    print("Hello, B+\n")
}
```

## 4. METAL

METAL is regular code: functions, variables, `if`/`while`/`for`, operators.
Overview: [docs/language/en/metal.md](docs/language/en/metal.md).

## 5. Data Types

| Type | Size (bytes) |
|------|--------------|
| `i8`, `u8`, `byte`, `bool` | 1 |
| `i16`, `u16`, `short`, `half` | 2 |
| `i32`, `u32` | 4 |
| `i64`, `u64`, `int`, `uint` | 8 |
| `f32`, `float` | 4 |
| `f64` | 8 |
| `*T` | 8 |

Details: [docs/language/en/types.md](docs/language/en/types.md).

---

## 6. Examples

### Traffic Light

```b+
state Green {
    on timer -> Yellow
    entry { print("GREEN\n") }
}

state Yellow {
    on timer -> Red
    entry { print("YELLOW\n") }
}

state Red {
    on timer -> Green
    entry { print("RED\n") }
}

fire timer
fire timer
fire timer
```

### Counter (METAL)

```b+
fn main() {
    var sum: i64 = 0
    for i in 0..4 {
        sum += i
    }
    print_i64(sum)
}
```

### Guarded Transition

```b+
state Door {
    on open [false] -> Broken
    on knock [true] -> Opened
    entry { print("locked\n") }
    exit  { print("unlock\n") }
}

state Opened {
    entry { print("opened\n") }
}

state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
```

---
## 7. BIR Optimizer — Benchmarks & Architecture

### Backend Architecture

The compiler backend follows an LLVM-like architecture:

```
BIR (SSA)  ──── MIR (Machine IR)  ──── x64 Machine Code
  │                    │                        │
  ├─ mem2reg           ├─ SSA destruction        ├─ Linear Scan RA
  ├─ cfgsimplify        ├─ addr_fold (LEA)        ├─ Frame Manager
  ├─ SCCP               ├─ copy propagation       ├─ Instruction Encoder
  ├─ InstCombine         ├─ DCE                    └─ COFF/PE
  ├─ ConstantFolding     └─ peephole
  ├─ GVN
  ├─ LICM
  ├─ Unroll
  └─ DCE
```

### BIR Optimization Pipeline

| Pass | Description |
|------|-------------|
| **mem2reg** | Promote memory to SSA registers |
| **cfgsimplify** | Control flow graph simplification |
| **SCCP** | Sparse conditional constant propagation |
| **InstCombine** | Algebraic identities, comparison folding |
| **ConstantFolding** | Constant expression evaluation, max/min |
| **GVN** | Global value numbering (CSE for commutative ops) |
| **LICM** | Loop-invariant code motion |
| **Unroll** | Short loop unrolling |
| **DCE** | Dead code elimination |

### MIR Optimization Pipeline

| Pass | Description |
|------|-------------|
| **SSA Destruction** | Replace phi with mov via CopyProp |
| **AddrFold** | LEA synthesis from address arithmetic [base+index*scale+disp] |
| **Copy Propagation** | Copy propagation (3 iterations) |
| **DCE** | Dead code elimination |
| **Peephole** | Constant folding, comparison optimization |

### Optimization Benchmarks

| Test | Without opts | With opts | Savings |
|------|-------------|-----------|---------|
| P1: Arithmetic chain (mul/div pow2, mul -1) | 91 B, 14 instrs | 51 B, 10 instrs | **44.0%** |
| P2: Dead branch (SCCP: if(true) → else) | 74 B, 8 instrs, 4 blocks | — 4 instrs, 2 blocks | branch eliminated |
| P3: Redundant CSE (5+3 computed 3×) | 74 B, 8 instrs | 26 B, 2 instrs | **64.9%** |
| P4: Stress (200 vregs, chain of adds) | 2026 B, 402 instrs | 26 B, 2 instrs | **98.7%** |
| P5: max/min constant folding | 107 B, 8 instrs | 26 B, 2 instrs | **75.7%** |

### E2E Tests

17 end-to-end tests (parser → HIR → THIR → BIR → MIR → x64 → execute or ELF image check), plus the codegen tests below:

- Integer arithmetic: add, sub, mul, div, neg, not, and/or/xor
- Branching: if/else, phi nodes
- Stress: 200 and 500 vregs, spills
- Strength reduction: mul→shl, div→shr, mul -1→neg
- SCCP: dead branches, constant folding
- InstCombine: double neg, add/sub cancellation
- Floating point: f32/f64 add, mul, sub, div, neg
- Conversions: int↔float, sext, zext, trunc
- min/max: CMOVcc (branchless)

---

## 8. Building from Source

Requires [Zig](https://ziglang.org/) (master, >= 0.14).

```bash
cd zig
zig build
```

Or directly:

```bash
cd zig
zig build-exe src/main.zig -femit-bin=bpc.exe
```

After building:

```bash
bpc.exe run example.b+
```

---

## 9. Project Structure

### Compiler Architecture

```
Frontend (parser, AST, semantic analysis)
    │
    ▼
HIR (High-Level IR) — BIR SSA
    │  mem2reg → cfgsimplify → SCCP → InstCombine → ConstantFolding
    │  → GVN → Unroll → LICM → ForwardStoreToLoad → DeadStoreElimination → DCE
    ▼
MIR (Machine IR) — target-independent
    │  SSA Destroy → AddrFold → CopyProp → Peephole ×3 → DCE
    ▼
Targets (code generation)
    │  ISEL → RegAlloc → Encoding
    ▼
Object (PE/COFF → .exe)
```

### Source Tree

The compiler source is organized into four layers:

- **Frontend** (`compiler/frontend/`) — parser, AST, semantic analysis
- **Middle** (`compiler/middle/bir/`) — BIR core, optimizer, analysis, verification
- **Backend** (`compiler/backend/mir/`, `targets/`) — MIR optimization, x64 code generation
- **GPU** (`compiler/gpu/`) — GPU shader compilation (HLSL, DXIL)

---

## 10. License

MIT License

```text
MIT License

Copyright (c) 2025 bylka2W

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 11. Contact

- **GitHub**: [github.com/bylka2W](https://github.com/bylka2W)
- **Repository**: [github.com/bylka2W/B-Plus](https://github.com/bylka2W/B-Plus)
- **GitVerse**: [gitverse.ru/bylka2W/B-Plus](https://gitverse.ru/bylka2W/B-Plus)
- **GitFlic**: [gitflic.ru/project/bylka2w/b-plus](https://gitflic.ru/project/bylka2w/b-plus)
- **GitLab**: [gitlab.com/bylka2W/b-plus](https://gitlab.com/bylka2W/b-plus)
- **Author**: bylka2W

---

## 12. Repository sync

The same tree is mirrored to both GitLab projects:

- A: [gitlab.com/vibecodersru/B-Plus](https://gitlab.com/vibecodersru/B-Plus) (id `88630394`)
- B: [gitlab.com/bylka2W/b-plus](https://gitlab.com/bylka2W/b-plus) (id `84733338`)

Cloning either project gives the full source tree. A read-only GitLab token is read from `.gitlab/token` (or the `GITLAB_TOKEN` environment variable) and is never committed.

```powershell
powershell -ExecutionPolicy Bypass -File push.ps1
powershell -ExecutionPolicy Bypass -File push.ps1 -DryRun
powershell -ExecutionPolicy Bypass -File tools\sync.ps1 -Task status
powershell -ExecutionPolicy Bypass -File tools\clone.ps1 -Project A -Destination C:\work\b-plus
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1
```

`push.ps1` sends the working tree to both projects through the GitLab Commits API (binary files in base64), compares tree SHA-256 and prints `SYNC OK` only when the two projects match exactly. If git is available, `tools\git-setup.ps1` configures a single remote with two push URLs, so any `git push origin <branch>` reaches both projects.
