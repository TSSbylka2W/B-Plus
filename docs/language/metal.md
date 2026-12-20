# METAL: обычный код

## 1. Определение

METAL — домен функций, переменных, типов, структур, указателей и
управляющих конструкций. Машины состояний здесь нет: исполнение начинается в
`main` и идёт сверху вниз. GPU-часть (`pipeline`, генерация HLSL) также
относится к METAL; отдельного GPU-домена в языке нет.

```bplus
fn main() {
    print("Hello, B-Plus\n")
}
```

## 2. Состав домена

| Тема | Документ |
|------|----------|
| Переменные и присваивания | [variables.md](variables.md) |
| Типы и литералы | [types.md](types.md) |
| Операторы | [operators.md](operators.md) |
| `if`, `while`, `for`, `match`, `when` | [control-flow.md](control-flow.md) |
| Функции, `extern fn`, generics, async, comptime | [functions.md](functions.md) |
| Структуры, enum, view | [structs-enums.md](structs-enums.md) |
| Массивы и срезы | [collections.md](collections.md) |

## 3. Примеры

### 3.1. Числа Фибоначчи

```bplus
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

fn main() {
    print_i64(fib(10))
}
```

Для рекурсии вне `#[total]` требуется `#[depth(N)]` (`1 ≤ N ≤ 4096`), иначе
`E0425`. См. [functions.md](functions.md).

### 3.2. FizzBuzz

```bplus
fn main() {
    for i = 1; i <= 15; i = i + 1 {
        if i % 15 == 0 {
            print("FizzBuzz\n")
        } else if i % 3 == 0 {
            print("Fizz\n")
        } else if i % 5 == 0 {
            print("Buzz\n")
        } else {
            print_i64(i)
        }
    }
}
```

## 4. Связь с PLAN

Один файл может содержать объявления обоих доменов; компилятор определяет
домен по виду объявления: `state` — PLAN, `fn` и `pipeline` — METAL. См.
[plan.md](plan.md).

## 5. Stage 9: единый конвейер

`state`, `pipeline`, `fn` и METAL проходят через один строгий чекер
`bpc-strict`; исполняемые `fn`/`state` используют общий бэкенд
`HIR → BIR → MIR → native/LLVM`, а `pipeline` понижается в HIR-дескрипторы
ресурсов и проходов для GPU/HLSL.

Инварианты:

- статические диапазоны `i64[0..N]`, `#[total]`, `decreases`, контракты
  `requires`/`ensures`, `#[must_use]`, `#![forbid(unsafe)]` проверяются внутри
  `state` (переменные, `entry`/`exit`, тела и guard'ы переходов) и `pipeline`;
- присваивания переменным `state` проверяются по объявленному диапазону
  (`E0445`); guard перехода уточняет диапазон для его тела;
- проходы `pipeline.passes` по умолчанию `#[no_alloc]`: `mem_alloc` или
  транзитивно выделяющая функция отклоняются с `E0513`; аллокации допустимы в
  ресурсах и обычных функциях; превышение лимита стека в ресурсе/проходе —
  `E0426`;
- реляционный анализ запоминает `if a < b`, `a <= b` и выводит границы
  разности `b - a` без ручных контрактов; связь сбрасывается при изменении
  любой из переменных;
- `state` понижаются в исполняемый автомат HIR/BIR/MIR с сохранением
  доказанных диапазонов, `total` и `noalias` для буферов; LLVM IR получает
  `noalias` и `!alias.scope`;
- для счётных циклов (`while i > 0 { i -= 1 }`, `while i < n { i += 1 }`)
  мера `decreases` выводится автоматически; рекурсивным `#[total]`-функциям
  нужен явный `decreases(...)`.

Эталон: `examples/stage9_unified.bplus` (native и `emit-llvm`).

## 6. Голое железо (freestanding)

`--freestanding` (или `--target x86_64-none`) отключает сисколлы, импорты и
рантайм PE/ELF. Доступны `asm!`/привилегированные встроенные функции,
типизированный MMIO (`std/mmio.bplus`), `#[stack_limit(N)]` и не-сисколл
builtin'ы (арифметика, память/арены, атомики, `mmio_*`). `--flat` выдаёт
плоский бинарник, `--base` задаёт адрес загрузки, `--entry` — точку входа.
Пример: `examples/freestanding_kernel.bplus`.
