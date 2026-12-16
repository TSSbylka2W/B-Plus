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
- [docs/ZERO_COPY.md](docs/ZERO_COPY.md) — план zero-copy фундамента (раскладка, endian, сеть);
- [AGENTS/ARCHITECTURE.md](AGENTS/ARCHITECTURE.md) — устройство компилятора;
- [AGENTS/COMMANDS.md](AGENTS/COMMANDS.md) — все команды.
- [releases/](releases/README.md) — готовые архивы `bpc` для Windows и Linux в репозитории.

### Что нового

Актуальная версия — **0.2.2**. Кратко: исправлены размер стекового фрейма,
кодировка SSE `MOVQ` и арифметика `f64`, добавлен short-circuit для `&&` и `||`,
появились бенчмарки против C, C++, Zig, Rust и Python.

- Заметки о релизе и отчёт о тестах: [`releases/0.2.2/`](releases/0.2.2/NOTES.md)
- История всех версий: [`releases/HISTORY.md`](releases/HISTORY.md)
- Архивы `bpc` для Windows и Linux: [`releases/`](releases/README.md)
- Бенчмарки: [`benchmarks/RESULTS.md`](benchmarks/RESULTS.md)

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
11. [Бенчмарки](#11-бенчмарки)
12. [Контакты](#12-контакты)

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
bpc check <входной.b+>              — проверить все слои без кодогенерации
bpc strict <входной.b+>             — строгий чекер
bpc ir    <входной.b+>              — вывести MIR
bpc hir   <входной.b+>              — вывести HIR
bpc bir   <входной.b+>              — вывести BIR
bpc cfg   <входной.b+>              — вывести граф потока управления MIR
bpc dom   <входной.b+>              — вывести дерево доминирования MIR
bpc loops <входной.b+>              — вывести иерархию циклов MIR
bpc fmt   <входной.b+> [-w]         — отформатировать исходник B+ (или перезаписать с -w)
bpc fix   <входной.b+> [-w]         — применить безопасные исправления диагностик (или перезаписать с -w)
bpc explain <код> [--format=human|json|agent] — объяснить код ошибки
bpc doctor                          — самопроверка компилятора и бэкендов
bpc --version                       — версия компилятора
bpc dll   <входной.b+>              — скомпилировать в DLL
bpc hlsl  <входной.b+>              — сгенерировать HLSL шейдер
bpc mir   <входной.b+>              — сгенерировать COFF .obj
bpc bpl   <входной.b+>              — понизить B+ до BIR и вывести
bpc test  <входной.b+>              — запустить встроенные test-блоки
```

#### `bpc dll <input.b+> [-o <output.dll>] [-exports <name1,name2,...>]`

Компилирует `.b+` файл в Windows DLL (PE32+) с таблицей экспорта. Функции
с пометкой `export fn` и перечисленные в `-exports` становятся экспортируемыми
функциями; имена в таблице сортируются по алфавиту, точка входа — `DllMain`,
возвращающий `TRUE`. По умолчанию результат пишется в `<input>.dll`.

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
| 3 | Понижает pipeline в HIR (Parser → Resolver → Typecheck → HIR) |
| 4 | Проверяет типы ресурсов, ссылки `read`/`write` и аргументы `dispatch` |
| 5 | Генерирует HLSL и пишет в файл или stdout |

Поддерживаются ресурсы `type = input`, `transient`, `output`, `texture`,
`texture2d`, `rwtexture`, `rwtexture2d`, `structured`, `rwstructured` с
типами `Texture2D<float4>`, `RWTexture2D<float4>`, `StructuredBuffer<float4>`,
`RWStructuredBuffer<float4>` и раздельными регистрами `tN`/`uN`. Каждый pass
получает необязательный `#include` из `shader`, `[numthreads(x, y, z)]` из
`dispatch` (по умолчанию `1, 1, 1`) и функцию
`void <pass>(uint3 tid : SV_DispatchThreadID)` с чтениями через `.Load` и
записями в `RW*`-ресурсы. Запись в read-only ресурс, неизвестный тип или
ресурс и неверные аргументы `dispatch` — ошибка. Без `-o` результат
печатается в stdout.

**Пример:**
```bash
bpc hlsl pipeline.b+ -o pipeline.hlsl
```

Тот же MIR можно посмотреть командами `bpc ir`, `bpc cfg`, `bpc dom`,
`bpc loops`; `bpc hir` и `bpc bir` показывают промежуточные представления,
а `bpc strict` запускает строгий чекер.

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

Проверяет программу через все верифицируемые слои компилятора (Parser → Resolver → Typecheck → Strict → HIR → BIR → MIR) без кодогенерации и выводит `ok`.

```bash
bpc check hello.b+    — проверить программу, не компилируя
```

Код возврата: `0` — все слои проверены, `1` — ошибка (указывается слой).

#### `bpc fmt <input.b+> [-w|--write]`

Форматирует исходник B+ по токенам: четыре пробела на уровень отступа, пробелы
вокруг операторов, пустые блоки `{}`, `} else {` и заголовки `for` в одну
строку; комментарии сохраняются. Перед форматированием проверяется синтаксис.
По умолчанию результат печатается в stdout, с `-w`/`--write` файл
перезаписывается на месте. Форматирование идемпотентно.

```bash
bpc fmt hello.b+          — вывести отформатированный код
bpc fmt -w hello.b+       — перезаписать файл
```

#### `bpc fix <input.b+> [-w|--write]`

Применяет безопасные (`safe`) исправления из диагностик frontend'а и повторяет
проверку, пока находятся новые исправления (до 8 проходов). Поддерживаются:
вставка пропущенных закрывающих `)`, `]`, `}`, удаление недостижимых
операторов и ветвей `match`, добавление `mut` к `let`-привязке, в которую
идёт запись. Конфликтующие правки пропускаются, небезопасные не применяются.
По умолчанию исправленный исходник печатается в stdout, с `-w`/`--write`
файл перезаписывается на месте.

```bash
bpc fix broken.b+          — вывести исправленный код
bpc fix broken.b+ -w       — перезаписать файл
```

#### `bpc explain <код> [--format=human|json|agent]`

Печатает описание кода ошибки из справочника (`AGENTS/ERROR_CODES.md`):
заголовок, слой, шаблон сообщения, подсказку и пример. Код можно указывать
как `E0301`, `e0301` или `301`; форматы `json` и `agent` дают одинаковый
JSON (`"schema":"bpc.explain/1"`). Неизвестный или некорректный код —
ошибка использования с кодом возврата `1`.

```bash
bpc explain E0301                 — человекочитаемое описание
bpc explain 104 --format=json     — JSON-описание
```

`bpc bpl <file>` — псевдоним `bpc bir <file>`.

#### `bpc doctor`

Health-check компилятора: прогоняет встроенную программу через фронтенд и проверяет сборку образов PE и ELF.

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

## 11. Бенчмарки

Полный отчёт с таблицами по каждому тесту (среднее / минимум / максимум и разброс)
лежит в [`benchmarks/RESULTS.md`](benchmarks/RESULTS.md). Здесь — сводка.

Среднее время в миллисекундах, меньше — лучше. Замеряется вся жизнь процесса,
включая старт и печать. 1 прогревочный прогон отбрасывается, затем 5 замеров.

| Тест | B+ | C | C++ | Zig | Rust | Python |
|------|-----:|-----:|-----:|-----:|-----:|-------:|
| `collatz` | 2 615.3 | 157.3 | 154.3 | 415.4 | 140.5 | 27 582.5 |
| `fib` | 28.2 | 17.3 | 15.8 | 14.1 | 16.2 | 632.0 |
| `loop_sum` | 229.4 | 28.8 | 30.1 | 29.2 | 30.1 | 4 764.7 |
| `matmul` | 9.6 | 7.5 | 7.2 | 5.6 | 12.4 | 148.2 |
| `sieve` | 6.9 | 8.0 | 7.3 | 5.9 | 8.4 | 49.2 |
| `sort` | 39.4 | 10.0 | 9.2 | 7.5 | 9.4 | 1 131.5 |

Относительно C (`1.00x` — как C, `10.00x` — в десять раз медленнее):

| Тест | B+ | C++ | Zig | Rust | Python |
|------|-----:|-----:|-----:|-----:|-------:|
| `collatz` | 16.62x | 0.98x | 2.64x | 0.89x | 175.32x |
| `fib` | 1.63x | 0.91x | 0.82x | 0.93x | 36.44x |
| `loop_sum` | 7.98x | 1.05x | 1.02x | 1.05x | 165.72x |
| `matmul` | 1.28x | 0.96x | 0.75x | 1.65x | 19.74x |
| `sieve` | 0.86x | 0.92x | 0.74x | 1.05x | 6.15x |
| `sort` | 3.95x | 0.92x | 0.75x | 0.94x | 113.28x |

Все шесть языков на каждом тесте печатают один и тот же контрольный результат,
так что сравнение честное: прогон сверяет вывод и помечает расхождение флагом `!`.

Железо и тулчейны: Intel Xeon E5-2696 v4 (22 ядра / 44 потока), 31.8 ГБ, Windows
10 19045. C и C++ собраны `zig cc -O3` / `zig c++ -O3 -std=c++17` (gcc, clang и MSVC
на машине нет), Zig — `-O ReleaseFast`, Rust — `rustc -O`, Python — CPython 3.12.8
(без PyPy).

Честные оговорки:

- У B+ в 0.2.2 нет оптимизатора: нет инлайнинга, нет преобразований циклов, нет
  свёртки констант между инструкциями. У C, C++, Zig и Rust за спиной LLVM -O3,
  и большая часть отрыва — именно это.
- B+ проверяет границы каждого обращения к массиву через вызов рантайма
  `bpc_bounds_check`. Это сделано намеренно и входит в измеренную стоимость.
- Строка `sieve` — единственная, где B+ быстрее C. Тест короткий (6–8 мс),
  разброс по замерам доходит до 37%, так что разница в пределах шума: считать
  это «B+ быстрее C» нельзя.
- На `matmul` у Rust разброс 227%: один из замеров сильно выбился, минимум 7.8 мс
  ближе к остальным языкам, чем среднее 12.4 мс.
- Отчёт перегенерируется командой `powershell -ExecutionPolicy Bypass -File benchmarks\compare.ps1`.

---

## 12. Контакты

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

### What's new

The current release is **0.2.2**: fixed stack-slot layout and register
allocation, short-circuit `&&`/`||`, and benchmarks against Rust.

- Release notes and test report: [`releases/0.2.2/`](releases/0.2.2/NOTES.md)
- Full version history: [`releases/HISTORY.md`](releases/HISTORY.md)
- `bpc` archives for Windows and Linux: [`releases/`](releases/README.md)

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
11. [Benchmarks](#11-benchmarks)
12. [Contact](#12-contact)
13. [Repository sync](#13-repository-sync)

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
bpc check <input.b+>              — verify all layers without codegen
bpc strict <input.b+>             — strict checker
bpc ir    <input.b+>              — dump MIR
bpc hir   <input.b+>              — dump HIR
bpc bir   <input.b+>              — dump BIR
bpc cfg   <input.b+>              — dump MIR control flow graph
bpc dom   <input.b+>              — dump MIR dominator tree
bpc loops <input.b+>              — dump MIR loop hierarchy
bpc fmt   <input.b+> [-w]         - format B+ source (or rewrite with -w)
bpc fix   <input.b+> [-w]         - apply safe diagnostic fixes (or rewrite with -w)
bpc explain <code> [--format=human|json|agent] - explain an error code
bpc doctor                        — compiler and backend self-check
bpc --version                     — print compiler version
bpc dll   <input.b+>              — compile to DLL
bpc hlsl  <input.b+>              — generate HLSL shader code
bpc mir   <input.b+>              — generate COFF .obj
bpc bpl   <input.b+>              — lower B+ to BIR and dump
bpc test  <input.b+>              — run inline test blocks
```

#### `bpc hlsl <input.b+> [-o <output.hlsl>]`

Generates an HLSL skeleton from a `.b+` pipeline description.

| Step | Description |
|------|-------------|
| 1 | Reads the entire `.b+` file |
| 2 | Parses `pipeline Name { resource ... pass ... }` |
| 3 | Lowers the pipeline to HIR (Parser → Resolver → Typecheck → HIR) |
| 4 | Validates resource types, `read`/`write` references and `dispatch` arguments |
| 5 | Generates HLSL and writes the file or stdout |

Resource types `input`, `transient`, `output`, `texture`, `texture2d`,
`rwtexture`, `rwtexture2d`, `structured` and `rwstructured` map to
`Texture2D<float4>`, `RWTexture2D<float4>`, `StructuredBuffer<float4>` and
`RWStructuredBuffer<float4>` with separate `tN`/`uN` registers. Each pass gets
an optional `#include` from `shader`, `[numthreads(x, y, z)]` from `dispatch`
(default `1, 1, 1`) and `void <pass>(uint3 tid : SV_DispatchThreadID)` with
`.Load` reads and `RW*` stores. Writing to a read-only resource, unknown types
or resources and invalid `dispatch` arguments are errors. Without `-o` the
result goes to stdout.

**Example:**
```bash
bpc hlsl pipeline.b+ -o pipeline.hlsl
```

The same MIR can be inspected with `bpc ir`, `bpc cfg`, `bpc dom`, and
`bpc loops`; `bpc hir` and `bpc bir` dump the intermediate representations,
and `bpc strict` runs the strict checker.

#### `bpc fmt <input.b+> [-w|--write]`

Formats B+ source token by token: four spaces per indent level, spaces around
operators, empty blocks `{}`, `} else {` chains and one-line `for` headers;
comments are preserved. Syntax is validated before formatting. The result is
printed to stdout by default; `-w`/`--write` rewrites the file in place.
Formatting is idempotent.

```bash
bpc fmt hello.b+          — print formatted source
bpc fmt -w hello.b+       — rewrite the file
```

#### `bpc fix <input.b+> [-w|--write]`

Applies safe fixes attached to frontend diagnostics and re-runs the pipeline
until no further safe fixes are found (at most eight rounds). Supported fixes:
inserting missing closing `)`, `]`, `}`, removing unreachable statements and
`match` arms, and adding `mut` to an immutable `let` binding that is assigned
to. Conflicting edits are skipped and unsafe fixes are never applied. The fixed
source is printed to stdout by default; `-w`/`--write` rewrites the file.

```bash
bpc fix broken.b+          - print fixed source
bpc fix broken.b+ -w       - rewrite the file
```

#### `bpc explain <code> [--format=human|json|agent]`

Prints the catalog entry for an error code (`AGENTS/ERROR_CODES.md` title,
stage, message template, help and example). Codes may be written as `E0301`,
`e0301` or `301`; `json` and `agent` emit the same JSON object
(`"schema":"bpc.explain/1"`). An unknown or malformed code is a usage error
with exit code `1`.

```bash
bpc explain E0301                 — human-readable entry
bpc explain 104 --format=json     — JSON entry
```

`bpc bpl <file>` is an alias for `bpc bir <file>`.

#### `bpc dll <input.b+> [-o <output.dll>] [-exports <name1,name2,...>]`

Compiles a `.b+` file into a Windows PE32+ DLL with an export table.
Functions marked `export fn` and names listed in `-exports` are exported;
export names are sorted alphabetically and the entry point is a `DllMain`
returning `TRUE`. The default output is `<input>.dll`. An unknown function
in `-exports` is reported as an error.

```bash
bpc dll test.b+ -o test.dll -exports Init,Update
bpc dll module.b+
```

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

## 11. Benchmarks

The full report with a separate table per test (average / min / max and the spread)
lives in [`benchmarks/RESULTS.md`](benchmarks/RESULTS.md). The summary:

Average time in milliseconds, lower is better. The whole process lifetime is
measured, startup and printing included. One warm-up run is discarded, then five
runs are measured.

| Test | B+ | C | C++ | Zig | Rust | Python |
|------|-----:|-----:|-----:|-----:|-----:|-------:|
| `collatz` | 2,615.3 | 157.3 | 154.3 | 415.4 | 140.5 | 27,582.5 |
| `fib` | 28.2 | 17.3 | 15.8 | 14.1 | 16.2 | 632.0 |
| `loop_sum` | 229.4 | 28.8 | 30.1 | 29.2 | 30.1 | 4,764.7 |
| `matmul` | 9.6 | 7.5 | 7.2 | 5.6 | 12.4 | 148.2 |
| `sieve` | 6.9 | 8.0 | 7.3 | 5.9 | 8.4 | 49.2 |
| `sort` | 39.4 | 10.0 | 9.2 | 7.5 | 9.4 | 1,131.5 |

Relative to C (`1.00x` = as fast as C, `10.00x` = ten times slower):

| Test | B+ | C++ | Zig | Rust | Python |
|------|-----:|-----:|-----:|-----:|-------:|
| `collatz` | 16.62x | 0.98x | 2.64x | 0.89x | 175.32x |
| `fib` | 1.63x | 0.91x | 0.82x | 0.93x | 36.44x |
| `loop_sum` | 7.98x | 1.05x | 1.02x | 1.05x | 165.72x |
| `matmul` | 1.28x | 0.96x | 0.75x | 1.65x | 19.74x |
| `sieve` | 0.86x | 0.92x | 0.74x | 1.05x | 6.15x |
| `sort` | 3.95x | 0.92x | 0.75x | 0.94x | 113.28x |

All six languages print the same checksum for every test, so the comparison is
fair: the runner compares the printed output and flags any disagreement with `!`.

Hardware and toolchains: Intel Xeon E5-2696 v4 (22 cores / 44 threads), 31.8 GB,
Windows 10 19045. C and C++ are built with `zig cc -O3` / `zig c++ -O3 -std=c++17`
(there is no gcc, clang or MSVC on the machine), Zig with `-O ReleaseFast`, Rust
with `rustc -O`, Python with CPython 3.12.8 (no PyPy).

Honest caveats:

- B+ 0.2.2 has no optimizer: no inlining, no loop transformations, no constant
  folding across instructions. C, C++, Zig and Rust all sit on LLVM -O3, and most
  of the gap is exactly that.
- B+ bounds-checks every array access through a runtime call (`bpc_bounds_check`).
  That is deliberate and is part of the measured cost.
- `sieve` is the one row where B+ beats C. The test is short (6–8 ms) and the
  spread reaches 37%, so the difference is inside the noise: it must not be read
  as "B+ is faster than C".
- On `matmul` the Rust spread is 227%: one run was a clear outlier, and the 7.8 ms
  minimum is closer to the other languages than the 12.4 ms average.
- Regenerate the report with `powershell -ExecutionPolicy Bypass -File benchmarks\compare.ps1`.

---

## 12. Contact

- **GitHub**: [github.com/bylka2W](https://github.com/bylka2W)
- **Repository**: [github.com/bylka2W/B-Plus](https://github.com/bylka2W/B-Plus)
- **GitVerse**: [gitverse.ru/bylka2W/B-Plus](https://gitverse.ru/bylka2W/B-Plus)
- **GitFlic**: [gitflic.ru/project/bylka2w/b-plus](https://gitflic.ru/project/bylka2w/b-plus)
- **GitLab**: [gitlab.com/bylka2W/b-plus](https://gitlab.com/bylka2W/b-plus)
- **Author**: bylka2W

---

## 13. Repository sync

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
