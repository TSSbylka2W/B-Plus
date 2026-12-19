# Управляющие конструкции

## if / else

```bplus
if x > 5 {
    print("big\n")
} else {
    print("small\n")
}
```

Скобки вокруг условия необязательны:

```bplus
if (x > 5) {
    print("big\n")
}
```

`else if` поддерживается:

```bplus
if x > 10 {
    print("large\n")
} else if x > 5 {
    print("medium\n")
} else {
    print("small\n")
}
```

## while

```bplus
var i: i64 = 0
while i < 3 {
    print_i64(i)
    i = i + 1
}
```

Условие проверяется перед каждой итерацией.

## for

Классическая форма с тремя частями:

```bplus
for i = 1; i <= 15; i = i + 1 {
    print_i64(i)
}
```

Форма с диапазоном:

```bplus
for i in 0..10 {
    print_i64(i)
}
```

Диапазон `a..b` не включает верхнюю границу. Переменная цикла доступна
внутри тела.

## break и continue

```bplus
var i: i64 = 0
while i < 10 {
    i += 1
    if i == 2 { continue }
    if i == 5 { break }
    print_i64(i)
}
```

- `break` завершает ближайший цикл;
- `continue` переходит к следующей итерации.

## Вложенность

```bplus
for i in 0..3 {
    for j in 0..2 {
        print_i64(i * 10 + j)
    }
}
```

## match

```bplus
match value {
    0 => { print_i64(100) }
    1 => { print_i64(200) }
    _ => { print_i64(0) }
}
```

`match` разворачивается в цепочку `if`/`else if`. Поддерживаются
целочисленные шаблоны, варианты enum и ветка `_`/`else`. Ветки могут
содержать `return`, присваивания и другие операторы. `match` работает как
оператор, не как выражение.

## Ограничения

| Возможность | Статус |
|-------------|--------|
| `if` / `else if` / `else` | ✅ |
| `while` | ✅ |
| `for init; cond; update` | ✅ |
| `for x in a..b` | ✅ |
| `break` / `continue` | ✅ |
| `match` (оператор) | ✅ |

## Смотрите также

- [Операторы](operators.md)
- [Функции](functions.md)
