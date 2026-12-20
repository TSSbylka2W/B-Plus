# PLAN: состояния и события

## 1. Модель

PLAN — детерминированная машина состояний:

```text
M = (S, s₀, E, δ, F)
S  — конечное множество состояний state
s₀ — первое объявленное состояние (начальное)
E  — события (имена, fire, stdin, timeout)
δ  — переходы on / always / timeout с guard'ами и телами
F  ⊆ S — финальные состояния final state
```

Программа описывает состояния, переходы и точки входа; `fire` задаёт
порядок событий. Состояние содержит переменные (`var`), переходы `on`,
`always`, `timeout` и блоки `entry`/`exit`.

```bplus
state Red {
    on timer -> Green
    entry { print("RED\n") }
}
```

## 2. Переход по событию

```text
on_decl ::= "on" ident ("[" expr "]")? "->" target ("{" stmt* "}")?
target  ::= ident | "Self"
```

При срабатывании события порядок исполнения:

```text
exit(current) → body(transition) → entry(target)
```

```bplus
state Green {
    on timer -> Yellow
    on pedestrian -> Red
}
```

### 2.1. Guard

Условие в квадратных скобках проверяется до перехода:

```bplus
on open [key == 1] -> Opened
```

Если guard ложен, обработчик пропускается и проверяется следующий `on` с тем
же событием. Обработчики перебираются в порядке объявления; выигрывает
первый прошедший guard (или `on` без guard). Guard компилируется в отдельную
функцию, возвращающую `bool`; он обязан быть чистым (`E0458`).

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

final state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
```

### 2.2. Тело перехода

Тело в фигурных скобках исполняется между `exit` и `entry`:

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

### 2.3. Цель `Self`

`-> Self` остаётся в текущем состоянии: `exit` и `entry` не выполняются,
тело перехода выполняется. Таймер `timeout` перезапускается.

```bplus
state Active {
    on bump -> Self { print("bump\n") }
    entry { print("active\n") }
}

fire bump
```

## 3. Безусловный переход `always`

```text
always_decl ::= "always" ("[" expr "]")? "->" target ("{" stmt* "}")?
```

`always` проверяется сразу после `entry` нового состояния (и после каждого
перехода в него), не ожидая события. Если guard проходит, переход выполняется
и проверка повторяется для нового состояния; иначе машина остаётся в
состоянии и ждёт событие.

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

Инварианты:

- цепочка `always` исполняется до устойчивого состояния (settle);
- цикл из безусловных `always` запрещён строгим чекером (`E0456`);
- guard перепроверяется на каждой итерации;
- `fire` не запускает `always`: события обрабатываются только `on`.

## 4. Таймаут

```text
timeout_decl ::= "timeout" "(" int_literal ")" ("[" expr "]")? "->" target ("{" stmt* "}")?
```

`timeout(N)` срабатывает, если состояние остаётся активным не менее `N` мс.
`N` — целая литеральная константа `1..=600000`, иначе `E0467`. Разрешены
guard и тело:

```bplus
state Wait {
    timeout(5000) [connected] -> Ready {
        print("timed out\n")
    }
}
```

Таймауты проверяются на settle после `always`-переходов и перезапускаются
при входе в состояние или выполнении `-> Self`. При статическом списке
`fire` таймаут срабатывает, только если дедлайн уже прошёл; на финальном
settle машина ждёт наступления дедлайна. Дедлайны считаются по
`monotonic_ms`.

## 5. `entry` и `exit`

```bplus
state Door {
    entry { print("entered\n") }
    exit  { print("left\n") }
    on open -> Opened
}
```

- `entry { ... }` — при входе в состояние;
- `exit { ... }` — перед сменой состояния;
- для `-> Self` оба блока не выполняются.

## 6. События и `fire`

```bplus
fire open
fire knock
```

`fire` перечисляет события в порядке поступления. Компилятор строит
детерминированный диспетчер: на каждое событие выбирается обработчик
текущего состояния. Диспетчеризация состояний — сбалансированное дерево
сравнений; память под таймаут выделяется только состояниям с `timeout(...)`.

### 6.1. `fire stdin`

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

`fire stdin` запускает цикл: `bpc_read_line` читает строку, отбрасывает
`\n`/`\r\n` и сопоставляет с известными событиями. Неизвестная строка
игнорируется, EOF завершает программу. Событие срабатывает, только если
текущее состояние имеет переход по нему.

```console
$ printf 'open\nclose\n' | bpc run stdin_events.bplus
idle
opened
idle
```

## 7. Точки входа и печать

```bplus
entry main {
    print("Starting...\n")
}

export entry Plugin_Init {
    print("init\n")
}
```

`entry` выполняется один раз при старте. В PLAN-программе `entry main`
вызывается до запуска машины: сначала его тело, затем `entry` начального
состояния. `export entry` экспортируется из DLL (`bpc dll -exports`).

`print("строка")` поддерживает escape-последовательности `\n`, `\r`, `\t`,
`\\`, `\"`.

## 8. Полный пример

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

final state Broken {
    entry { print("broken\n") }
}

fire open
fire knock
fire close
```

## 9. Финальные состояния и проверки графа

Первое объявленное состояние — начальное. Состояние без исходящих переходов
терминально, только если объявлено `final`:

```bplus
final state Done {
    entry { print("done\n") }
}
```

Строгий чекер строит граф состояний и отклоняет:

| Код | Условие |
|-----|---------|
| `E0454` | состояние недостижимо из начального по `on`/`always`/`timeout` (`Self` возвращает в то же состояние; guard считается потенциально истинным) |
| `E0455` | не-`final` состояние без исходящих переходов |
| `E0456` | достижимый цикл целиком из безусловных `always` (включая `always -> Self`) |
| `E0457` | переход события после более раннего безусловного перехода того же события в том же состоянии никогда не будет выбран (shadowed) |
| `E0458` | guard нечистый: присваивание, доступ к глобальной переменной, эффектный builtin или транзитивно нечистая функция |
| `E0459` | `fire` события без `on`-обработчика ни в одном достижимом состоянии (`fire stdin` исключён) |
| `E0467` | длительность `timeout(...)` не целая литеральная константа в `1..=600000` |

Проверки `always`-циклов, shadowed-переходов и `fire` рассматривают только
достижимые состояния и исполнимые переходы.

`bpc graph <file>` печатает диаграмму состояний PLAN и стадии pipeline в
Mermaid (`stateDiagram-v2` / `flowchart`); `bpc graph <file> --html
[-o out.html]` пишет самодостаточную HTML-страницу со встроенным SVG,
таблицами переходов и проходов. Для pipeline страница перечисляет
независимые пары проходов: общий читаемый буфер, разные записываемые буферы,
без конфликтов. Примеры: `examples/plan/always.bplus`,
`examples/stage9_unified.bplus`.

Область видимости переменных состояния: переменная состояния видна только
внутри своего `state`; из другого состояния обращение запрещено resolver'ом.
Переменные внутри одного обработчика локальны.

## 10. Статус

| Возможность | Статус | Комментарий |
|-------------|--------|-------------|
| `state`, `on`, `always` | ✅ | E2E |
| `entry`, `exit` | ✅ | E2E |
| guard `[expr]` | ✅ | E2E, `E0458` |
| тело перехода `{ ... }` | ✅ | E2E |
| `-> Self` | ✅ | E2E |
| `fire` | ✅ | детерминированный порядок |
| переменные состояния между переходами | ✅ | слоты, E2E |
| `stdin` → события | ✅ | `fire stdin`, E2E |
| `timeout(ms) -> State` | ✅ | `monotonic_ms`, `E0467`, E2E |
| `final state` | ✅ | `E0454`–`E0459` |
| `bpc graph [--mermaid\|--html]` | ✅ | PLAN и pipeline |

Примеры: `examples/plan/lock.bplus`, `counter.bplus`, `guard.bplus`,
`guards_chain.bplus`, `body.bplus`, `statevar.bplus`, `stdin_events.bplus`,
`always.bplus`, `prelude.bplus`, `examples/plan_timeout.bplus`.

## 11. Смотрите также

- [Переменные](variables.md)
- [Типы](types.md)
- [Операторы](operators.md)
- [Управляющие конструкции](control-flow.md)
