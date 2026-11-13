# Примеры B+

| Файл | Домен | Статус |
|------|-------|--------|
| `hello.b+` | METAL | работает (E2E) |
| `fib.b+` | METAL | работает (E2E) |
| `fizzbuzz.b+` | METAL | работает (E2E) |
| `basics.b+` | METAL | работает (E2E): `+=`, `for in`, escapes |
| `arrays.b+` | METAL | работает (E2E): `[N]i64`, литерал, `xs[i]` |
| `bounds.b+` | METAL | работает (E2E): проверка границ, паника `134` |
| `types_lite.b+` | METAL | работает (E2E): `let`, enum, struct, `match` |
| `struct_literals.b+` | METAL | работает (E2E): литералы структур, порядок полей |
| `plan/lock.b+` | PLAN | работает (E2E): переходы, `exit` |
| `plan/counter.b+` | PLAN | работает (E2E): `-> Self` |
| `plan/guard.b+` | PLAN | работает (E2E): guard'ы `[expr]` |
| `plan/body.b+` | PLAN | работает (E2E): тело перехода и `Self { ... }` |

Сборка и запуск:

```bash
zig\zig-out\bin\bpc.exe run examples\hello.b+
```
