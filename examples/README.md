# Примеры B+

| Файл | Домен | Статус |
|------|-------|--------|
| `hello.b+` | METAL | работает (E2E) |
| `fib.b+` | METAL | работает (E2E) |
| `fizzbuzz.b+` | METAL | работает (E2E) |
| `basics.b+` | METAL | работает (E2E): `+=`, `for in`, escapes |
| `arrays.b+` | METAL | работает (E2E): `[N]i64`, литерал, `xs[i]` |
| `slices.b+` | METAL | работает (E2E): `[]T`, коэрция `[N]T → []T`, `len` |
| `bounds.b+` | METAL | работает (E2E): проверка границ, паника `134` |
| `bounds_fail.b+` | METAL | ожидается паника `134` (E2E): выход за границу `[N]T` |
| `types_lite.b+` | METAL | работает (E2E): `let`, enum, struct, `match` |
| `struct_literals.b+` | METAL | работает (E2E): литералы структур, порядок полей |
| `references.b+` | METAL | работает (E2E): `&mut`, `*p`, ссылки на поля |
| `floats.b+` | METAL | работает (E2E): `f64`/`f32`, SSE2-арифметика, касты |
| `imports.b+` | METAL | работает (E2E): `import "imports/lib/math.b+"`, вызов функции из модуля |
| `plan/lock.b+` | PLAN | работает (E2E): переходы, `exit` |
| `plan/counter.b+` | PLAN | работает (E2E): `-> Self` |
| `plan/guard.b+` | PLAN | работает (E2E): guard'ы `[expr]` |
| `plan/body.b+` | PLAN | работает (E2E): тело перехода и `Self { ... }` |
| `plan/statevar.b+` | PLAN | работает (E2E): переменные состояния между переходами |
| `plan/stdin_events.b+` | PLAN | работает (E2E): `fire stdin` |
| `plan/always.b+` | PLAN | работает (E2E): `always` после `entry` и переходов |
| `plan/guards_chain.b+` | PLAN | работает (E2E): несколько `on` с guard по порядку |
| `plan/prelude.b+` | PLAN | работает (E2E): код до объявления состояний |
| `gpu/blur.b+` | GPU | pipeline: `bpc hlsl`, `bpc ir/cfg/dom/loops` |

Сборка и запуск:

```bash
zig\zig-out\bin\bpc.exe run examples\hello.b+
```
