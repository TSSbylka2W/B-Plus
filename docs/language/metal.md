# METAL: обычный код

METAL — домен для функций, переменных, структур, указателей и управляющих
конструкций. В отличие от PLAN, здесь нет машины состояний: программа
выполняется сверху вниз от `main`. GPU-часть (`pipeline`, генерация HLSL)
также относится к домену METAL; отдельного GPU-домена в языке нет.

## Минимальная программа

```b+
fn main() {
    print("Hello, B+\n")
}
```

## Состав

| Тема | Документ |
|------|----------|
| Переменные и присваивания | [variables.md](variables.md) |
| Типы и литералы | [types.md](types.md) |
| Операторы | [operators.md](operators.md) |
| `if`, `while`, `for` | [control-flow.md](control-flow.md) |
| Функции и `extern fn` | [functions.md](functions.md) |
| Структуры (WIP) | [structs-enums.md](structs-enums.md) |
| Массивы (WIP) | [collections.md](collections.md) |

## Пример: числа Фибоначчи

```b+
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

fn main() {
    print_i64(fib(10))
}
```

## Пример: FizzBuzz

```b+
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

## Связь с PLAN

Один файл может содержать объявления обоих доменов. Компилятор сам
определяет домен по объявлению: `state` относится к PLAN, `fn` — к METAL.

См. [PLAN](plan.md).
