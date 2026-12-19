# PLAN: состояния и события

PLAN — детерминированная машина состояний. Программа описывает состояния,
переходы и точки входа, а `fire` задаёт порядок событий.

## Состояние

```bplus
state Red {
    on timer -> Green
    entry { print("RED\n") }
}
```

Состояние содержит:

- переменные (`var`);
- переходы `on` и `always`;
- блоки `entry` и `exit`.

## Переход по событию

```bplus
on <событие> -> <ЦелевоеСостояние>
```

Событие — имя, которое передаётся в `fire`. При переходе сначала выполняется
`exit` текущего состояния, затем тело перехода, затем `entry` целевого
состояния.

```bplus
state Green {
    on timer -> Yellow
    on pedestrian -> Red
}
```

## Guard

Условие в квадратных скобках выполняется перед переходом:

```bplus
on open [key == 1] -> Opened
```

Если условие ложно, обработчик пропускается и проверяется следующий `on` с тем
же событием. Обработчики пробуются в порядке объявления, первый прошедший guard
(или `on` без guard) выигрывает. Guard компилируется в отдельную функцию,
возвращающую `bool`.

```bplus
state Door {
    on open [false] -> Broken
    on knock [true] -> Opened
    entry { print("locked\n") }
    exit { print("unlock\n") }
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

## Тело перехода

Тело в фигурных скобках выполняется между `exit` и `entry`:

```bplus
state Idle {
    on activate -> Active { print("switching\n") }
    entry { print("idle\n") }
    exit { print("leaving idle\n") }
}

state Active {
    entry { print("active\n") }
}

fire activate
```

## Цель Self

`-> Self` остаётся в текущем состоянии. `exit` и `entry` не вызываются,
но тело перехода выполняется:

```bplus
state Active {
    on bump -> Self { print("bump\n") }
    entry { print("active\n") }
}

fire bump
```

## Безусловный переход

```bplus
always -> <ЦелевоеСостояние>
```

`always` проверяется сразу после `entry` нового состояния (и после каждого
перехода в него), не ожидая события. Если condition в скобках проходит,
переход выполняется и проверка повторяется уже для нового состояния; иначе
машина остаётся в состоянии и ждёт события.

```bplus
state Boot {
    var attempts = 0
    always [attempts < 2] -> Retry {
        attempts += 1
    }
    on go -> Ready
}

state Retry {
    always -> Boot
}
```

Цепочка `always` выполняется до устойчивого состояния. Цикл `always` должен
иметь guard, иначе программа зациклится; цикл с guard перепроверяет условие на
каждой итерации.

`fire` не запускает `always`: события обрабатываются только переходами `on`.

## Вход и выход

```bplus
state Door {
    entry { print("entered\n") }
    exit  { print("left\n") }
    on open -> Opened
}
```

- `entry { ... }` — при входе в состояние;
- `exit { ... }` — перед сменой состояния.

Для `-> Self` эти блоки не выполняются.

## Порядок событий

```bplus
fire open
fire knock
```

`fire` перечисляет события в том порядке, в котором они должны прийти.
Компилятор строит детерминированный диспетчер: на каждое событие выбирается
обработчик текущего состояния.

## События из stdin

Вместо статического списка `fire` можно читать события построчно из stdin:

```bplus
state Idle {
    on open -> Opened
    entry { print("idle\n") }
}

state Opened {
    on close -> Idle
    entry { print("opened\n") }
}

fire stdin
```

`fire stdin` запускает цикл: `bpc_read_line` читает строку, `\n`/`\r\n`
отбрасываются, и строка сопоставляется с известными событиями программы.
Неизвестная строка игнорируется, конец ввода (EOF) завершает программу.
Событие срабатывает только если текущее состояние имеет переход по нему.

```console
$ printf 'open\nclose\n' | bpc run stdin_events.bplus
idle
opened
idle
```

## Точки входа

```bplus
entry main {
    print("Starting...\n")
}
```

`entry` выполняется один раз при старте программы. В PLAN-программе
`entry main` вызывается до запуска машины: сначала выполняется его тело, затем
`entry` начального состояния.

```bplus
export entry Plugin_Init {
    print("init\n")
}
```

`export entry` — экспортируемая функция для DLL (`bpc dll -exports`).

## Печать

```bplus
print("строка")
```

Поддерживаются escape-последовательности `\n`, `\r`, `\t`, `\\`, `\"`.

```bplus
state Hello {
    entry { print("Hello, world!\n") }
}
```

## Полный пример

```bplus
state Locked {
    on open [false] -> Broken
    on knock [true] -> Opened
    entry { print("locked\n") }
    exit  { print("unlock\n") }
}

state Opened {
    entry { print("opened\n") }
    exit  { print("lock\n") }
    on close -> Locked
}

state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
fire close
```

## Ограничения

| Возможность | Статус | Комментарий |
|-------------|--------|-------------|
| `state`, `on`, `always` | ✅ | проверено E2E |
| `entry`, `exit` | ✅ | проверено E2E |
| guard `[expr]` | ✅ | проверено E2E |
| тело перехода `{ ... }` | ✅ | проверено E2E |
| `-> Self` | ✅ | проверено E2E |
| `fire` | ✅ | детерминированный порядок |
| переменные состояния между переходами | ✅ | слоты, проверено E2E |
| `stdin` → события | ✅ | `fire stdin`, проверено E2E |

Переменные состояния сохраняют значения между переходами и разными `fire`.
Переменные, объявленные внутри одного обработчика, остаются локальными.

## Смотрите также

- [Переменные](../language/variables.md)
- [Типы](../language/types.md)
- [Операторы](../language/operators.md)
- [Управляющие конструкции](../language/control-flow.md)
