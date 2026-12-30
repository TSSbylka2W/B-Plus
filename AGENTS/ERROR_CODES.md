# Каталог кодов ошибок B-Plus

Актуальный справочник диагностик Rust-компилятора B-Plus (`bpc 0.0.0.10`)
для исходников `.bplus`. Источник истины — каталог команды `bpc explain`
в `crates/bpc-cli/src/explain_*.rs`; этот файл синхронизирован с ним.

В компиляторе **187** активных кодов (каталог содержит 187 записей). Полноту каталога
проверяет unit-тест `explain_tests.rs`: `ACTIVE_CODES` должен точно
совпадать с множеством кодов в `explain_*.rs`, которое реально выдаёт
компилятор. Если вы
добавляете или удаляете диагностику, обновите `explain_*.rs`, этот файл
и таблицы в `docs/language/diagnostics.md` /
`docs/language/en/diagnostics.md`.

## Как читать запись

- **Код** — стабильный идентификатор вида `E0001`; на него ссылается
  `docs` в JSON-диагностике (`AGENTS/ERROR_CODES.md#E0001`).
- **Слой** — строка `stage` из карточки `bpc explain` (`parse`, `sema`,
  `type`, `layout`, `strict`, `frontend`, `hir`, `bir`, `mir`). Это
  отдельная классификация каталога; в JSON-диагностике поле `stage`
  использует перечисление `Diagnostic::Stage` (`lexer`, `parser`,
  `frontend`, `hir`, `thir`, `bir`, `mir`, `backend`, `linker`,
  `internal`).
- **Шаблон сообщения** — канонический текст из каталога; в конкретной
  диагностике подстановки `{...}` заменяются значениями из исходника,
  а у одного кода может быть несколько близких формулировок.
- **Подсказка** — рекомендуемое действие (`help` в диагностике).
- **Где выдаётся** — основные файлы компилятора, где формируется код.
- **Пример** — минимальная конструкция, которая демонстрирует правило.

## Диапазоны кодов

| Диапазон | Назначение | Кодов |
|----------|------------|-------|
| `E00xx` | Парсер | 2 |
| `E01xx` | Имена, объявления и импорт | 4 |
| `E02xx` | Семантические ссылки: состояния и поля | 2 |
| `E03xx` | Типы, раскладка, константы и заимствования | 32 |
| `E04xx` | Строгая проверка, трейты, диапазоны и ресурсы | 63 |
| `E05xx` | Понижение HIR и расширенная строгая проверка | 10 |
| `E06xx` | BIR: понижение и верификация | 4 |
| `E07xx` | MIR: понижение и верификация | 2 |

## Указатель по кодам

### E00xx — Парсер

| Код | Название | Слой |
|-----|----------|------|
|[E0001](#E0001) | unexpected token | `parse` |
| [E0002](#E0002) | source nesting too deep | `parse` |

### E01xx — Имена, объявления и импорт

| Код | Название | Слой |
|-----|----------|------|
| [E0101](#E0101) | unknown name | `sema` |
| [E0102](#E0102) | duplicate declaration | `sema` |
| [E0104](#E0104) | unresolved import | `sema` |
| [E0107](#E0107) | duplicate function | `sema` |

### E02xx — Семантические ссылки: состояния и поля

| Код | Название | Слой |
|-----|----------|------|
| [E0201](#E0201) | invalid semantic target | `sema` |
| [E0202](#E0202) | unknown field | `sema` |

### E03xx — Типы, раскладка, константы и заимствования

| Код | Название | Слой |
|-----|----------|------|
| [E0301](#E0301) | type mismatch | `type` |
| [E0302](#E0302) | invalid operands | `type` |
| [E0303](#E0303) | invalid unary operation or cast | `type` |
| [E0304](#E0304) | not callable | `type` |
| [E0305](#E0305) | wrong argument count | `type` |
| [E0306](#E0306) | argument type mismatch | `type` |
| [E0307](#E0307) | return type mismatch | `type` |
| [E0308](#E0308) | cannot index value | `type` |
| [E0309](#E0309) | index is not an integer | `type` |
| [E0310](#E0310) | unknown struct field | `type` |
| [E0311](#E0311) | misplaced try operator | `type` |
| [E0312](#E0312) | loop control outside loop | `type` |
| [E0313](#E0313) | condition is not bool | `type` |
| [E0314](#E0314) | match arm type mismatch | `type` |
| [E0315](#E0315) | invalid assignment target | `type` |
| [E0317](#E0317) | range bound is not an integer | `type` |
| [E0320](#E0320) | invalid layout attribute | `layout` |
| [E0321](#E0321) | invalid alignment | `layout` |
| [E0322](#E0322) | layout overflow or recursion | `layout` |
| [E0323](#E0323) | field view bounds violation | `layout` |
| [E0324](#E0324) | implicit endian conversion | `type` |
| [E0325](#E0325) | packed struct in GPU resource | `layout` |
| [E0326](#E0326) | big-endian field in GPU resource | `layout` |
| [E0327](#E0327) | invalid GPU layout | `layout` |
| [E0328](#E0328) | constant array index out of bounds | `type` |
| [E0329](#E0329) | constant division by zero | `type` |
| [E0330](#E0330) | duplicate struct field initializer | `type` |
| [E0331](#E0331) | constant expression overflow | `type` |
| [E0332](#E0332) | constant shift amount out of range | `type` |
| [E0333](#E0333) | conflicting borrow | `type` |
| [E0334](#E0334) | invalid reference lifetime | `type` |
| [E0335](#E0335) | non-exhaustive when expression | `parse` |

### E04xx — Строгая проверка, трейты, диапазоны и ресурсы

| Код | Название | Слой |
|-----|----------|------|
| [E0401](#E0401) | non-exhaustive match | `strict` |
| [E0402](#E0402) | unreachable match arm | `strict` |
| [E0403](#E0403) | duplicate match arm | `strict` |
| [E0404](#E0404) | integer literal out of range | `strict` |
| [E0405](#E0405) | unreachable statement | `strict` |
| [E0406](#E0406) | missing return on a path | `strict` |
| [E0411](#E0411) | index not provably in bounds | `strict` |
| [E0412](#E0412) | unsafe integer arithmetic | `strict` |
| [E0413](#E0413) | linear resource misuse | `strict` |
| [E0414](#E0414) | read before initialization | `strict` |
| [E0415](#E0415) | thread writes shared global | `strict` |
| [E0416](#E0416) | unchecked error result | `strict` |
| [E0417](#E0417) | invalid reference storage or escape | `strict` |
| [E0418](#E0418) | network wait while lock is held | `strict` |
| [E0419](#E0419) | incomplete network send | `strict` |
| [E0420](#E0420) | unjoined child task | `strict` |
| [E0421](#E0421) | unbounded allocation or buffer | `strict` |
| [E0422](#E0422) | missing network timeout | `strict` |
| [E0423](#E0423) | kernel buffer still in flight | `strict` |
| [E0424](#E0424) | discarded boolean result | `strict` |
| [E0425](#E0425) | unproven termination | `strict` |
| [E0426](#E0426) | stack frame over budget | `strict` |
| [E0427](#E0427) | abort mechanism in total function | `strict` |
| [E0428](#E0428) | in-flight kernel handle or buffer reused | `strict` |
| [E0429](#E0429) | leaked linear resource | `strict` |
| [E0430](#E0430) | missing capability | `strict` |
| [E0431](#E0431) | capability constructor outside root | `strict` |
| [E0432](#E0432) | plain free of secret buffer | `strict` |
| [E0433](#E0433) | secret data printed | `strict` |
| [E0434](#E0434) | secret data compared or branched on | `strict` |
| [E0435](#E0435) | thread borrow conflict | `strict` |
| [E0436](#E0436) | non-Send value sent to thread | `strict` |
| [E0437](#E0437) | catch-all in critical enum match | `strict` |
| [E0438](#E0438) | trait effect contract violated | `strict` |
| [E0439](#E0439) | pure or total trait impl is unproven | `strict` |
| [E0440](#E0440) | invalid trait or impl | `frontend` |
| [E0441](#E0441) | arena pointer escapes | `strict` |
| [E0442](#E0442) | invalid arena budget | `strict` |
| [E0443](#E0443) | unsatisfied trait bound | `frontend` |
| [E0444](#E0444) | invalid static range | `parse` |
| [E0445](#E0445) | value outside static range | `strict` |
| [E0446](#E0446) | total arithmetic may overflow | `strict` |
| [E0447](#E0447) | total function calls non-total function | `strict` |
| [E0448](#E0448) | unproven index in total function | `strict` |
| [E0449](#E0449) | unsafe division in total function | `strict` |
| [E0450](#E0450) | native FFI forbidden | `strict` |
| [E0451](#E0451) | mutex locked twice | `strict` |
| [E0452](#E0452) | invalid stack limit attribute | `strict` |
| [E0453](#E0453) | mutex lock order violation | `strict` |
| [E0454](#E0454) | unreachable plan state | `strict` |
| [E0455](#E0455) | dead-end plan state | `strict` |
| [E0456](#E0456) | unconditional always cycle | `strict` |
| [E0457](#E0457) | shadowed transition | `strict` |
| [E0458](#E0458) | impure transition guard | `strict` |
| [E0459](#E0459) | fire without reachable handler | `strict` |
| [E0460](#E0460) | untrusted data reaches unsafe sink | `strict` |
| [E0461](#E0461) | secret data sent over network | `strict` |
| [E0462](#E0462) | heap budget exceeded or unproven | `strict` |
| [E0463](#E0463) | local endpoint requires NetLocal | `strict` |
| [E0464](#E0464) | secret-dependent branch or comparison | `strict` |
| [E0465](#E0465) | nonce reused or not generated | `strict` |
| [E0466](#E0466) | invalid hot-path or core-pinning attribute | `strict` |
| [E0467](#E0467) | invalid state timeout | `strict` |
| [E0468](#E0468) | non-finite float value | `strict` |
| [E0469](#E0469) | unsafe float operation in total function | `strict` |
| [E0470](#E0470) | missing or invalid test provider | `strict` |

### E05xx — Понижение HIR и расширенная строгая проверка

| Код | Название | Слой |
|-----|----------|------|
| [E0501](#E0501) | unresolved declaration in lowering | `hir` |
| [E0502](#E0502) | invalid integer literal in lowering | `hir` |
| [E0503](#E0503) | unknown field in lowering | `hir` |
| [E0504](#E0504) | unknown enum variant in lowering | `hir` |
| [E0510](#E0510) | non-exhaustive match | `strict` |
| [E0511](#E0511) | unproven decreases clause | `strict` |
| [E0512](#E0512) | contract not satisfied | `strict` |
| [E0513](#E0513) | effect promise violated | `strict` |
| [E0514](#E0514) | ignored must-use value | `strict` |
| [E0515](#E0515) | unsafe construct forbidden | `strict` |
| [E0520](#E0520) | heap allocation outside init_alloc or repeated | `strict` |
| [E0521](#E0521) | runtime bounds check in loop | `strict` |
| [E0522](#E0522) | unaligned buffer in hot, GPU, or SIMD code | `strict` |
| [E0523](#E0523) | unclear call or parameter style | `strict` |
| [E0524](#E0524) | hot-path function is not vectorized | `mir` |
| [E0525](#E0525) | test without a real assertion | `strict` |
| [E0526](#E0526) | stub function ignores parameters | `strict` |
| [E0527](#E0527) | ignored return value or masked error | `strict` |
| [E0528](#E0528) | hardcoded test constant | `strict` |
| [E0529](#E0529) | test survives degenerate mutation | `strict` |
| [E0530](#E0530) | bloated magic allocation without a size formula | `strict` |
| [E0531](#E0531) | copy-paste or duplicated function body | `strict` |
| [E0532](#E0532) | parameter has no real dataflow use | `strict` |
| [E0533](#E0533) | cast hack or unproven narrowing cast | `strict` |
| [E0534](#E0534) | magic number in logic or indexing | `strict` |
| [E0535](#E0535) | spaghetti control flow exceeds depth or complexity limit | `strict` |
| [E0536](#E0536) | empty branch body | `strict` |
| [E0537](#E0537) | hidden copy of a large aggregate | `strict` |
| [E0538](#E0538) | hot struct cache-line layout is ragged | `strict` |
| [E0539](#E0539) | var is mutable without a real mutation | `strict` |
| [E0540](#E0540) | constant name repeats its numeric value | `strict` |
| [E0541](#E0541) | garbage identifier name | `strict` |
| [E0542](#E0542) | dead single-use local constant | `strict` |
| [E0543](#E0543) | fake parameter use | `strict` |
| [E0544](#E0544) | function body exceeds length limit | `strict` |
| [E0545](#E0545) | unbounded while loop | `strict` |
| [E0546](#E0546) | magic string literal in logic | `strict` |
| [E0547](#E0547) | boolean trap parameter | `strict` |
| [E0548](#E0548) | allocation inside loop | `strict` |
| [E0549](#E0549) | silent error fallback stub | `strict` |
| [E0550](#E0550) | parameter bloat | `strict` |
| [E0551](#E0551) | accidental quadratic nested loop | `strict` |
| [E0552](#E0552) | ambiguous unit constant | `strict` |
| [E0553](#E0553) | unproven division denominator | `strict` |
| [E0554](#E0554) | trivial test input | `strict` |
| [E0555](#E0555) | manual buffer offset arithmetic | `strict` |
| [E0556](#E0556) | overflow-prone bounds check | `strict` |
| [E0557](#E0557) | unchecked write without capacity guard | `strict` |
| [E0558](#E0558) | identical if/else branches | `strict` |

### E06xx — BIR: понижение и верификация

| Код | Название | Слой |
|-----|----------|------|
| [E0601](#E0601) | invalid BIR place or block | `bir` |
| [E0602](#E0602) | out-of-range BIR register or block | `bir` |
| [E0603](#E0603) | unsupported construct in BIR | `bir` |
| [E0604](#E0604) | loop control outside loop in BIR | `bir` |

### E07xx — MIR: понижение и верификация

| Код | Название | Слой |
|-----|----------|------|
| [E0701](#E0701) | invalid MIR lowering | `mir` |
| [E0702](#E0702) | out-of-range MIR id | `mir` |

## Диагностики

## E00xx — Парсер

<a id="E0001"></a>

### E0001 — unexpected token

- **Слой:** `parse`
- **Где выдаётся:** `crates/bpc-parser/src/closures.rs`, `crates/bpc-parser/src/derive/types.rs`, `crates/bpc-parser/src/mono.rs`, `crates/bpc-parser/src/parser/mod.rs`
- **Шаблон сообщения:**

```text
expected {expected}, found {found}
```

**Подсказка:** insert or remove the token described by expected/found

**Пример:**

```bplus
fn main( {
```

<a id="E0002"></a>

### E0002 — source nesting too deep

- **Слой:** `parse`
- **Где выдаётся:** `crates/bpc-parser/src/parser/mod.rs`
- **Шаблон сообщения:**

```text
source nesting is too deep
```

**Подсказка:** simplify deeply nested expressions, blocks, types or patterns

**Пример:**

```bplus
fn main() { (((((1))))) }
```

## E01xx — Имена, объявления и импорт

<a id="E0101"></a>

### E0101 — unknown name

- **Слой:** `sema`
- **Где выдаётся:** `crates/bpc-resolver/src/resolver/expr.rs`, `crates/bpc-resolver/src/resolver/mod.rs`
- **Шаблон сообщения:**

```text
cannot find '{name}' in this scope
```

**Подсказка:** declare it before use or check the spelling

**Пример:**

```bplus
fn main() { print_i64(missing) }
```

<a id="E0102"></a>

### E0102 — duplicate declaration

- **Слой:** `sema`
- **Где выдаётся:** `crates/bpc-resolver/src/resolver/expr.rs`, `crates/bpc-resolver/src/resolver/mod.rs`
- **Шаблон сообщения:**

```text
'{name}' is already declared
```

**Подсказка:** rename the declaration or remove the duplicate

**Пример:**

```bplus
fn main() { let x = 1; let x = 2 }
```

<a id="E0104"></a>

### E0104 — unresolved import

- **Слой:** `sema`
- **Где выдаётся:** `crates/bpc-parser/src/module_loader.rs`
- **Шаблон сообщения:**

```text
cannot resolve import '{path}'
```

**Подсказка:** check that the imported file exists relative to this file

**Пример:**

```bplus
import "missing.bplus"
```

<a id="E0107"></a>

### E0107 — duplicate function

- **Слой:** `sema`
- **Где выдаётся:** `crates/bpc-resolver/src/resolver/mod.rs`
- **Шаблон сообщения:**

```text
function '{name}' is already declared
```

**Подсказка:** rename one of the functions or remove the duplicate

**Пример:**

```bplus
fn f() {}
fn f() {}
```

## E02xx — Семантические ссылки: состояния и поля

<a id="E0201"></a>

### E0201 — invalid semantic target

- **Слой:** `sema`
- **Где выдаётся:** `crates/bpc-resolver/src/resolver/expr.rs`, `crates/bpc-resolver/src/resolver/items.rs`
- **Шаблон сообщения:**

```text
transition target '...' is not a state
```

**Подсказка:** use a declared state name or Self

**Пример:**

```bplus
state A { on tick -> Missing }
```

<a id="E0202"></a>

### E0202 — unknown field

- **Слой:** `sema`
- **Где выдаётся:** `crates/bpc-resolver/src/resolver/expr.rs`
- **Шаблон сообщения:**

```text
no field '{name}' on type '{type}'
```

**Подсказка:** use a field declared in the struct

**Пример:**

```bplus
Point { x: 1, missing: 2 }
```

## E03xx — Типы, раскладка, константы и заимствования

<a id="E0301"></a>

### E0301 — type mismatch

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`, `crates/bpc-typecheck/src/checker/expr.rs`, `crates/bpc-typecheck/src/checker/expr_control.rs`, `crates/bpc-typecheck/src/checker/flow.rs`, `crates/bpc-typecheck/src/checker/stmt.rs`
- **Шаблон сообщения:**

```text
expected {expected}, found {found}
```

**Подсказка:** change the value to match the expected type

**Пример:**

```bplus
var x: i64 = "text"
```

<a id="E0302"></a>

### E0302 — invalid operands

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/flow.rs`, `crates/bpc-typecheck/src/checker/ops.rs`
- **Шаблон сообщения:**

```text
operator `{symbol}` cannot be applied to `{left}` and `{right}`
```

**Подсказка:** use matching numeric types or an explicit cast

**Пример:**

```bplus
var s: string = "a"; var n = s + 1
```

<a id="E0303"></a>

### E0303 — invalid unary operation or cast

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/flow.rs`, `crates/bpc-typecheck/src/checker/unary.rs`
- **Шаблон сообщения:**

```text
cannot cast value of type `{from}` to `{to}`
```

**Подсказка:** cast between scalar types

**Пример:**

```bplus
let p: Point = 1 as Point
```

<a id="E0304"></a>

### E0304 — not callable

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/ops/ops_call.rs`
- **Шаблон сообщения:**

```text
value of type `{type}` is not callable
```

**Подсказка:** call a function or a function value

**Пример:**

```bplus
fn main() { var x = 1; x() }
```

<a id="E0305"></a>

### E0305 — wrong argument count

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`, `crates/bpc-typecheck/src/checker/ops/ops_call.rs`, `crates/bpc-typecheck/src/checker/stmt.rs`
- **Шаблон сообщения:**

```text
function expects {expected} argument(s), found {found}
```

**Подсказка:** pass the exact number of arguments declared by the function

**Пример:**

```bplus
fn f(a: i64) {}
f(1, 2)
```

<a id="E0306"></a>

### E0306 — argument type mismatch

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/ops/ops_call.rs`
- **Шаблон сообщения:**

```text
`len` expects an array or slice, found `{type}`
```

**Подсказка:** pass a value matching the parameter type

**Пример:**

```bplus
len(1)
```

<a id="E0307"></a>

### E0307 — return type mismatch

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/flow.rs`
- **Шаблон сообщения:**

```text
function must return a value of type `{type}`
```

**Подсказка:** return a value matching the declared return type

**Пример:**

```bplus
fn f() -> i64 { return }
```

<a id="E0308"></a>

### E0308 — cannot index value

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`
- **Шаблон сообщения:**

```text
value of type `{type}` cannot be indexed
```

**Подсказка:** index into an array or slice value

**Пример:**

```bplus
var x: i64 = 1; print_i64(x[0])
```

<a id="E0309"></a>

### E0309 — index is not an integer

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`
- **Шаблон сообщения:**

```text
array index must be an integer, found `{type}`
```

**Подсказка:** use an integer expression as the index

**Пример:**

```bplus
print_i64(xs[true])
```

<a id="E0310"></a>

### E0310 — unknown struct field

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`
- **Шаблон сообщения:**

```text
type `{type}` has no field `{name}`
```

**Подсказка:** use a field declared in the struct

**Пример:**

```bplus
print_i64(point.missing)
```

<a id="E0311"></a>

### E0311 — misplaced try operator

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
`?` may only be used in a function returning `Result` or `Option`
```

**Подсказка:** return `Result` or `Option` from this function, or handle the error with `match`

**Пример:**

```bplus
fn main() { let x: i64 = 1? }
```

<a id="E0312"></a>

### E0312 — loop control outside loop

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
loop control keyword used outside of a loop
```

**Подсказка:** use `break` or `continue` only inside a loop

**Пример:**

```bplus
fn main() { break }
```

<a id="E0313"></a>

### E0313 — condition is not bool

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/expr_control.rs`, `crates/bpc-typecheck/src/checker/items.rs`, `crates/bpc-typecheck/src/checker/ops.rs`, `crates/bpc-typecheck/src/checker/stmt.rs`
- **Шаблон сообщения:**

```text
expected bool, found `{type}`
```

**Подсказка:** use a boolean expression as the condition

**Пример:**

```bplus
if 1 { }
```

<a id="E0314"></a>

### E0314 — match arm type mismatch

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/expr_control.rs`
- **Шаблон сообщения:**

```text
match arms must have the same type
```

**Подсказка:** make all match arms return the same type

**Пример:**

```bplus
match x { 0 => 1, _ => "a" }
```

<a id="E0315"></a>

### E0315 — invalid assignment target

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/flow.rs`
- **Шаблон сообщения:**

```text
cannot assign to immutable binding `{name}`
```

**Подсказка:** declare the binding with `var` or `let mut`

**Пример:**

```bplus
fn main() { let x = 1; x = 2 }
```

<a id="E0317"></a>

### E0317 — range bound is not an integer

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/stmt.rs`
- **Шаблон сообщения:**

```text
range bound must be an integer, found `{type}`
```

**Подсказка:** use integer expressions for both range bounds

**Пример:**

```bplus
for i in 0..true { }
```

<a id="E0320"></a>

### E0320 — invalid layout attribute

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/layout/attrs.rs`
- **Шаблон сообщения:**

```text
unknown, duplicate or malformed layout attribute
```

**Подсказка:** use #[repr(C)], #[packed] or #[align(N)] with a valid argument

**Пример:**

```bplus
#[repr(Rust)] struct S { x: i64 }
```

<a id="E0321"></a>

### E0321 — invalid alignment

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/layout/attrs.rs`, `crates/bpc-typecheck/src/layout/builder.rs`
- **Шаблон сообщения:**

```text
alignment is not a power of two or lowers the natural alignment
```

**Подсказка:** use a power of two in 1..=4096 and do not combine #[align] with #[packed]

**Пример:**

```bplus
#[repr(C)] #[align(2)] struct S { x: u64 }
```

<a id="E0322"></a>

### E0322 — layout overflow or recursion

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/layout/builder.rs`
- **Шаблон сообщения:**

```text
struct layout size overflows 64-bit size or is recursive
```

**Подсказка:** reduce the field size or break the cycle with a reference

**Пример:**

```bplus
#[repr(C)] struct A { b: B }
```

<a id="E0323"></a>

### E0323 — field view bounds violation

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/layout/builder.rs`
- **Шаблон сообщения:**

```text
field `{field}` at offset {offset} with size {size} exceeds Bytes<{limit}>
```

**Подсказка:** keep every field within the declared Bytes<N> bounds

**Пример:**

```bplus
field Header : Bytes<8> { wide: u64 @ 4 }
```

<a id="E0324"></a>

### E0324 — implicit endian conversion

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
cannot implicitly convert between big-endian and native integers
```

**Подсказка:** use an explicit cast such as `x as be_u32` or `x as u32`

**Пример:**

```bplus
fn f(x: be_u32) -> u32 { return x }
```

<a id="E0325"></a>

### E0325 — packed struct in GPU resource

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/layout/gpu.rs`
- **Шаблон сообщения:**

```text
packed struct cannot be used in a GPU resource
```

**Подсказка:** remove #[packed] and use #[repr(C)] with natural GPU alignment

**Пример:**

```bplus
#[packed] struct S { x: f32 } pipeline P { resource r { type = structured element = S } }
```

<a id="E0326"></a>

### E0326 — big-endian field in GPU resource

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/layout/gpu/types.rs`
- **Шаблон сообщения:**

```text
big-endian type is not allowed in a GPU resource
```

**Подсказка:** use a little-endian integer type and convert explicitly in the compute pass

**Пример:**

```bplus
#[repr(C)] struct S { x: be_u32 }
```

<a id="E0327"></a>

### E0327 — invalid GPU layout

- **Слой:** `layout`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/gpu.rs`, `crates/bpc-typecheck/src/layout/gpu.rs`, `crates/bpc-typecheck/src/layout/gpu/types.rs`
- **Шаблон сообщения:**

```text
GPU struct size, alignment or element declaration is invalid
```

**Подсказка:** use #[repr(C)] with natural alignment and pad structured elements to a multiple of 16 bytes

**Пример:**

```bplus
#[repr(C)] struct S { x: f32 }
```

<a id="E0328"></a>

### E0328 — constant array index out of bounds

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`
- **Шаблон сообщения:**

```text
array index {value} is out of bounds for length {length}
```

**Подсказка:** use an index in 0..length

**Пример:**

```bplus
fn main() { let xs = [1, 2]; let y = xs[2] }
```

<a id="E0329"></a>

### E0329 — constant division by zero

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/ops.rs`
- **Шаблон сообщения:**

```text
constant division by zero in `/` or `%`
```

**Подсказка:** the divisor is zero at compile time

**Пример:**

```bplus
fn main() { let x = 10 / 0 }
```

<a id="E0330"></a>

### E0330 — duplicate struct field initializer

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/aggregate.rs`
- **Шаблон сообщения:**

```text
field is specified more than once
```

**Подсказка:** remove the duplicate field initializer

**Пример:**

```bplus
struct P { x: i64 } fn main() { let p = P { x: 1, x: 2 } }
```

<a id="E0331"></a>

### E0331 — constant expression overflow

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/ops.rs`, `crates/bpc-typecheck/src/checker/unary.rs`
- **Шаблон сообщения:**

```text
constant expression overflows the integer type
```

**Подсказка:** use a wider integer type or an explicit cast

**Пример:**

```bplus
fn main() { let x: i8 = 100 + 100 }
```

<a id="E0332"></a>

### E0332 — constant shift amount out of range

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/ops.rs`
- **Шаблон сообщения:**

```text
shift amount is negative or at least the type bit width
```

**Подсказка:** use a shift amount between 0 and the bit width minus one

**Пример:**

```bplus
fn main() { let x = 1 << 64 }
```

<a id="E0333"></a>

### E0333 — conflicting borrow

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/borrow.rs`
- **Шаблон сообщения:**

```text
cannot borrow or access a place while a conflicting borrow is active
```

**Подсказка:** end the conflicting borrow before reading, writing, or borrowing again

**Пример:**

```bplus
fn take(a: &mut i64, b: &mut i64) {} fn main() { var x: i64 = 1; take(&mut x, &mut x) }
```

<a id="E0334"></a>

### E0334 — invalid reference lifetime

- **Слой:** `type`
- **Где выдаётся:** `crates/bpc-typecheck/src/checker/borrow_lifetime.rs`
- **Шаблон сообщения:**

```text
reference does not live long enough
```

**Подсказка:** return an owned value or keep the borrow within the lifetime of the borrowed variable

**Пример:**

```bplus
fn f() -> &i64 { var x: i64 = 1; return &x } fn main() { }
```

<a id="E0335"></a>

### E0335 — non-exhaustive when expression

- **Слой:** `parse`
- **Где выдаётся:** `crates/bpc-parser/src/parser/expr_when.rs`
- **Шаблон сообщения:**

```text
when expression must end with a `_ => value` fallback arm
```

**Подсказка:** add a final `_ => value` arm

**Пример:**

```bplus
fn main() { let x = 1 when { x > 0 => 2 } }
```

## E04xx — Строгая проверка, трейты, диапазоны и ресурсы

<a id="E0401"></a>

### E0401 — non-exhaustive match

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
non-exhaustive match, missing variants: {list}
```

**Подсказка:** add arms for every enum variant or a `_` arm

**Пример:**

```bplus
match color { Red => 1 }
```

<a id="E0402"></a>

### E0402 — unreachable match arm

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
match arm is unreachable after a catch-all pattern
```

**Подсказка:** remove the arm or move the catch-all pattern last

**Пример:**

```bplus
match x { _ => 1, 0 => 2 }
```

<a id="E0403"></a>

### E0403 — duplicate match arm

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
duplicate match arm pattern
```

**Подсказка:** remove the arm that repeats an earlier pattern

**Пример:**

```bplus
match x { 0 => 1, 0 => 2, _ => 3 }
```

<a id="E0404"></a>

### E0404 — integer literal out of range

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/mod.rs`
- **Шаблон сообщения:**

```text
integer literal `{text}` does not fit in `{type}`
```

**Подсказка:** use a wider integer type or a smaller literal

**Пример:**

```bplus
var x: i8 = 300
```

<a id="E0405"></a>

### E0405 — unreachable statement

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
unreachable statement after unconditional exit
```

**Подсказка:** remove the statement or move it before the exit

**Пример:**

```bplus
fn f() -> i64 { return 1; print(2) }
```

<a id="E0406"></a>

### E0406 — missing return on a path

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/mod.rs`
- **Шаблон сообщения:**

```text
function `{name}` may finish without returning a value
```

**Подсказка:** return a value on every control-flow path

**Пример:**

```bplus
fn f(c: bool) -> i64 { if c { return 1 } }
```

<a id="E0411"></a>

### E0411 — index not provably in bounds

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/place_bounds.rs`
- **Шаблон сообщения:**

```text
index may be outside the array bounds
```

**Подсказка:** guard the index so 0 <= index < length is provable

**Пример:**

```bplus
fn main() { var xs: [3]i64 = [1, 2, 3]; var i: i64 = 3; print_i64(xs[i]) }
```

<a id="E0412"></a>

### E0412 — unsafe integer arithmetic

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/expr_ops.rs`, `crates/bpc-strict/src/checker/rules/place_compound.rs`
- **Шаблон сообщения:**

```text
divisor of `/` may be zero
```

**Подсказка:** guard the operation so the divisor is nonzero or the result cannot overflow

**Пример:**

```bplus
fn divide(a: i64, b: i64) -> i64 { return a / b }
```

<a id="E0413"></a>

### E0413 — linear resource misuse

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/expr.rs`, `crates/bpc-strict/src/checker/rules/helpers.rs`, `crates/bpc-strict/src/checker/rules/place.rs`, `crates/bpc-strict/src/checker/rules/state.rs`
- **Шаблон сообщения:**

```text
resource is not released on every path
```

**Подсказка:** release the resource on every path or transfer ownership explicitly

**Пример:**

```bplus
fn main() { let fd: i64 = file_open("x", 0); if fd < 0 { return } }
```

<a id="E0414"></a>

### E0414 — read before initialization

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/expr.rs`, `crates/bpc-strict/src/checker/rules/place_bounds.rs`
- **Шаблон сообщения:**

```text
variable is read before it is initialized
```

**Подсказка:** initialize the value on every path before reading it

**Пример:**

```bplus
fn main() { var x: i64; print_i64(x) }
```

<a id="E0415"></a>

### E0415 — thread writes shared global

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/place_assign.rs`
- **Шаблон сообщения:**

```text
thread worker writes a shared global directly
```

**Подсказка:** use an atomic operation or transfer ownership to the worker

**Пример:**

```bplus
var SHARED: i64 = 0
fn work() -> i64 { SHARED = 1 return 0 }
```

<a id="E0416"></a>

### E0416 — unchecked error result

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/helpers.rs`, `crates/bpc-strict/src/checker/rules/place_store.rs`, `crates/bpc-strict/src/checker/rules/state.rs`
- **Шаблон сообщения:**

```text
unchecked negative error status is used without validation
```

**Подсказка:** compare the result with a constant (for example `res >= 0`) first

**Пример:**

```bplus
fn main() { write_file("x", "y") }
```

<a id="E0417"></a>

### E0417 — invalid reference storage or escape

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/flow_top.rs`, `crates/bpc-strict/src/checker/rules/mod.rs`, `crates/bpc-strict/src/checker/rules/place_assign.rs`, `crates/bpc-strict/src/checker/rules/place_return.rs`
- **Шаблон сообщения:**

```text
references cannot be stored in globals
```

**Подсказка:** store an owned value or pass the reference to a function

**Пример:**

```bplus
var GLOBAL: i64 = 1
var STORED: &i64 = &GLOBAL
```

<a id="E0418"></a>

### E0418 — network wait while lock is held

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/calls.rs`, `crates/bpc-strict/src/checker/rules/net_rules.rs`
- **Шаблон сообщения:**

```text
network wait is not allowed while a lock is held
```

**Подсказка:** release the mutex with `mutex_unlock` before waiting on the network

**Пример:**

```bplus
fn main() { var m: i64 = 0; mutex_lock(m); net_recv(0, 0, 1); mutex_unlock(m) }
```

<a id="E0419"></a>

### E0419 — incomplete network send

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/helpers.rs`, `crates/bpc-strict/src/checker/rules/net_rules.rs`, `crates/bpc-strict/src/checker/rules/state.rs`
- **Шаблон сообщения:**

```text
network send obligation is abandoned before completion
```

**Подсказка:** compare the send result with the full byte count on every path

**Пример:**

```bplus
fn main() { var s: i64 = net_tcp_connect_timeout(80, 1000); if s < 0 { return } let set: i64 = net_set_timeout(s, 1000); if set < 0 { return } let n: i64 = net_send(s, 0, 4); if n < 0 { return } let c: i64 = net_close(s); }
```

<a id="E0420"></a>

### E0420 — unjoined child task

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/helpers.rs`
- **Шаблон сообщения:**

```text
task is not joined on every path
```

**Подсказка:** call `thread_join` on the task handle or transfer ownership

**Пример:**

```bplus
fn work() -> i64 { return 0 }
fn main() { let t: i64 = thread_spawn(work, 0) }
```

<a id="E0421"></a>

### E0421 — unbounded allocation or buffer

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/net_rules.rs`, `crates/bpc-strict/src/checker/rules/secret.rs`
- **Шаблон сообщения:**

```text
allocation size is not provably within the hard limit
```

**Подсказка:** guard the size with a constant upper bound before the call

**Пример:**

```bplus
fn main() { let p: i64 = mem_alloc(20000000); if p == 0 { return } mem_free(p) }
```

<a id="E0422"></a>

### E0422 — missing network timeout

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/net_rules.rs`
- **Шаблон сообщения:**

```text
network call has no timeout configured for this socket
```

**Подсказка:** call `net_set_timeout(fd, timeout_ms)` on every path before waiting

**Пример:**

```bplus
fn main() { var fd: i64 = net_tcp_connect(80); }
```

<a id="E0423"></a>

### E0423 — kernel buffer still in flight

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/net_inflight.rs`, `crates/bpc-strict/src/checker/rules/state.rs`
- **Шаблон сообщения:**

```text
buffer is still in flight in an asynchronous kernel operation
```

**Подсказка:** prove completion with `net_iocp_wait` before freeing the buffer or closing the socket

**Пример:**

```bplus
fn main() { let iocp: i64 = net_iocp_create(); if iocp < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { let c: i64 = net_close(iocp); return } let r: i64 = net_iocp_recv(iocp, buf, 32); if r < 0 { return } mem_free(buf); let c: i64 = net_close(iocp); }
```

<a id="E0424"></a>

### E0424 — discarded boolean result

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/totality.rs`
- **Шаблон сообщения:**

```text
boolean result is discarded without being used
```

**Подсказка:** use the boolean in a condition, return it, or bind it to a variable

**Пример:**

```bplus
fn main() { 1 == 2 }
```

<a id="E0425"></a>

### E0425 — unproven termination

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/totality.rs`
- **Шаблон сообщения:**

```text
function is recursive or loop has no reachable `break`
```

**Подсказка:** replace recursion with a bounded loop and guard every infinite loop with a `break`

**Пример:**

```bplus
fn fib(n: i64) -> i64 { if n <= 1 { return n; } return fib(n - 1) + fib(n - 2); } fn main() { }
```

<a id="E0426"></a>

### E0426 — stack frame over budget

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/totality.rs`
- **Шаблон сообщения:**

```text
function stack frame exceeds the hard limit
```

**Подсказка:** move large arrays and structs to bounded heap allocations

**Пример:**

```bplus
fn f() { let big: [9000]i64 } fn main() { }
```

<a id="E0427"></a>

### E0427 — abort mechanism in total function

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/totality.rs`
- **Шаблон сообщения:**

```text
abort mechanism `assert` is not allowed in total functions
```

**Подсказка:** handle the condition with control flow or return an error status

**Пример:**

```bplus
#[total] fn check(ok: bool) { assert(ok) } fn main() { let ok: bool = true; check(ok) }
```

<a id="E0428"></a>

### E0428 — in-flight kernel handle or buffer reused

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/net_inflight.rs`
- **Шаблон сообщения:**

```text
buffer or kernel handle is used while an asynchronous operation is in flight
```

**Подсказка:** wait for kernel completion with `net_iocp_wait` or `io_uring_wait` before touching the buffer or handle

**Пример:**

```bplus
fn main() { let iocp: i64 = net_iocp_create(); if iocp < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { let c: i64 = net_close(iocp); return } let r: i64 = net_iocp_recv(iocp, buf, 32); if r < 0 { return } let w: i64 = mem_write_u8(buf, 0, 1); if w < 0 { return } let done: i64 = net_iocp_wait(iocp, 0, 1000); if done == 1 { } mem_free(buf); let c: i64 = net_close(iocp); }
```

<a id="E0429"></a>

### E0429 — leaked linear resource

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/calls.rs`, `crates/bpc-strict/src/checker/rules/expr_ops.rs`, `crates/bpc-strict/src/checker/rules/helpers.rs`, `crates/bpc-strict/src/checker/rules/place_assign.rs`
- **Шаблон сообщения:**

```text
freshly acquired resource is discarded without release
```

**Подсказка:** bind the resource to a variable, release it on every path, or pass it to a closing function

**Пример:**

```bplus
fn main() { mem_alloc(8) }
```

<a id="E0430"></a>

### E0430 — missing capability

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/capabilities_calls.rs`, `crates/bpc-strict/src/checker/rules/capabilities_walk.rs`
- **Шаблон сообщения:**

```text
network, filesystem, global, or FFI operation requires a missing capability
```

**Подсказка:** add a capability parameter of this type and pass a capability value from the entry root

**Пример:**

```bplus
fn serve() { let fd: i64 = net_tcp_listen(0); if fd < 0 { return } let c: i64 = net_close(fd); if c < 0 { return } } fn main() { }
```

<a id="E0431"></a>

### E0431 — capability constructor outside root

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/capabilities_calls.rs`
- **Шаблон сообщения:**

```text
capability constructor `cap_net` is only allowed in a trusted entry root
```

**Подсказка:** call `cap_*()` from main, entry, state, pipeline, fire, or a global initializer

**Пример:**

```bplus
fn acquire() -> Net { return cap_net() } fn main() { }
```

<a id="E0432"></a>

### E0432 — plain free of secret buffer

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/secret.rs`
- **Шаблон сообщения:**

```text
secret buffer cannot be released with `mem_free`
```

**Подсказка:** wipe the secret buffer with `mem_free_secret(ptr, len)` instead

**Пример:**

```bplus
fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); mem_free(p) }
```

<a id="E0433"></a>

### E0433 — secret data printed

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/secret.rs`
- **Шаблон сообщения:**

```text
secret data cannot be printed or written to output
```

**Подсказка:** keep secret material out of logs and console output

**Пример:**

```bplus
fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); print(p as string); mem_free_secret(p, 16) }
```

<a id="E0434"></a>

### E0434 — secret data compared or branched on

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/secret.rs`
- **Шаблон сообщения:**

```text
comparison, branching, or division of secret data is not allowed
```

**Подсказка:** use `mem_const_eq` for secret comparisons and keep secret values out of branches

**Пример:**

```bplus
fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let b: i64 = mem_read_u8(p, 0); if b == 65 { print_i64(1) } mem_free_secret(p, 16) }
```

<a id="E0435"></a>

### E0435 — thread borrow conflict

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/thread_scope.rs`
- **Шаблон сообщения:**

```text
thread borrow of a parent local conflicts with another access
```

**Подсказка:** borrow only parent locals, join the previous thread, and avoid concurrent writes to one address

**Пример:**

```bplus
fn work() -> i64 { return 0 } fn main() { var x: i64 = 1; let t: i64 = thread_spawn(work, (&mut x) as i64); let u: i64 = thread_spawn(work, (&x) as i64); thread_join(t); thread_join(u) }
```

<a id="E0436"></a>

### E0436 — non-Send value sent to thread

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/expr.rs`, `crates/bpc-strict/src/checker/rules/thread_scope.rs`
- **Шаблон сообщения:**

```text
value passed to thread_spawn is not `Send` or `Sync`
```

**Подсказка:** pass owned scalar values, copy `Sync` data, or encode bytes explicitly

**Пример:**

```bplus
fn work(p: i64) -> i64 { return p } fn main() { var x: i64 = 1; let p: *i64 = (&mut x) as *i64; let t: i64 = thread_spawn(work, p); }
```

<a id="E0437"></a>

### E0437 — catch-all in critical enum match

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/expr.rs`
- **Шаблон сообщения:**

```text
critical enum match must name every variant explicitly
```

**Подсказка:** replace the catch-all arm with one arm per enum variant

**Пример:**

```bplus
fn f(o: Option<i64>) { match o { _ => { print_i64(0) } } } fn main() { }
```

<a id="E0438"></a>

### E0438 — trait effect contract violated

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/traits.rs`
- **Шаблон сообщения:**

```text
implementation of a pure or capability-limited trait uses forbidden effects
```

**Подсказка:** remove the effect or declare the matching capability(...) contract on the trait

**Пример:**

```bplus
var G: i64 = 0 pure trait Read { fn read(x: i64) -> i64; } impl Read for i64 { fn read(x: i64) -> i64 { return G + x } } fn main() { }
```

<a id="E0439"></a>

### E0439 — pure or total trait impl is unproven

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/traits.rs`
- **Шаблон сообщения:**

```text
impl of a pure or total trait is recursive or uses an abort mechanism
```

**Подсказка:** replace recursion with a bounded loop and handle failure explicitly

**Пример:**

```bplus
total trait Walk { fn walk(x: i64) -> i64; } impl Walk for i64 { fn walk(x: i64) -> i64 { return Walk.walk(x - 1) } } fn main() { }
```

<a id="E0440"></a>

### E0440 — invalid trait or impl

- **Слой:** `frontend`
- **Где выдаётся:** `crates/bpc-parser/src/traits.rs`, `crates/bpc-parser/src/traits/validate.rs`
- **Шаблон сообщения:**

```text
trait declaration or implementation is malformed, incomplete, or does not match its trait
```

**Подсказка:** declare one trait, implement every required item with matching signatures, and remove unknown items

**Пример:**

```bplus
trait Codec { fn encode(x: i64) -> i64; } impl Codec for i64 { } fn main() { }
```

<a id="E0441"></a>

### E0441 — arena pointer escapes

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/arena/arena_expr.rs`
- **Шаблон сообщения:**

```text
pointer or reference to arena data escapes its arena lifetime
```

**Подсказка:** keep arena pointers inside the function and out of returns, aggregates, globals and threads

**Пример:**

```bplus
fn leak() -> *u8 { let a: Arena<64> = arena_new() return arena_alloc(&mut a, 8) } fn main() { }
```

<a id="E0442"></a>

### E0442 — invalid arena budget

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/arena.rs`
- **Шаблон сообщения:**

```text
arena capacity must be between 1 and 65536 bytes
```

**Подсказка:** choose an Arena<N> capacity between 1 and 65536 bytes

**Пример:**

```bplus
fn main() { let a: Arena<100000> = arena_new() let p: *u8 = arena_alloc(&mut a, 8) print_i64(p[0] as i64) }
```

<a id="E0443"></a>

### E0443 — unsatisfied trait bound

- **Слой:** `frontend`
- **Где выдаётся:** `crates/bpc-parser/src/traits/bounds.rs`
- **Шаблон сообщения:**

```text
type does not implement the trait required by a generic bound
```

**Подсказка:** implement the trait for the concrete type or instantiate with a type that implements it

**Пример:**

```bplus
trait Codec { fn encode(x: Self) -> i64; } fn apply<T: Codec>(x: T) -> i64 { return Codec.encode(x) } struct Pair { a: i64 } fn main() { print_i64(apply::<Pair>(Pair { a: 1 })) }
```

<a id="E0444"></a>

### E0444 — invalid static range

- **Слой:** `parse`
- **Где выдаётся:** `crates/bpc-parser/src/mono/mono_helpers.rs`, `crates/bpc-parser/src/parser/ty.rs`, `crates/bpc-parser/src/parser/ty_range.rs`
- **Шаблон сообщения:**

```text
invalid static range `{base}[{lo}..{hi}]`
```

**Подсказка:** use an integer base type and bounds within that type with lo < hi

**Пример:**

```bplus
fn f(x: i64[10..10]) { } fn main() { }
```

<a id="E0445"></a>

### E0445 — value outside static range

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/ranges.rs`
- **Шаблон сообщения:**

```text
{subject} may fall outside the declared static range `{range}`
```

**Подсказка:** prove the value lies inside the static range or change the type annotation

**Пример:**

```bplus
fn f() { let x: i64[0..10] = 10; print_i64(x) } fn main() { }
```

<a id="E0446"></a>

### E0446 — total arithmetic may overflow

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/expr_ops.rs`, `crates/bpc-strict/src/checker/rules/place.rs`, `crates/bpc-strict/src/checker/rules/place_compound.rs`
- **Шаблон сообщения:**

```text
arithmetic in a total function may overflow
```

**Подсказка:** narrow operands with static ranges so the result fits the integer type

**Пример:**

```bplus
total trait Math { fn inc(x: i64) -> i64; } impl Math for i64 { fn inc(x: i64) -> i64 { return x + 1 } } fn main() { }
```

<a id="E0447"></a>

### E0447 — total function calls non-total function

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/ranges.rs`
- **Шаблон сообщения:**

```text
total function calls `{name}` which is not marked total
```

**Подсказка:** mark the callee with #[total] or keep the total computation self-contained

**Пример:**

```bplus
fn helper(x: i64[0..10]) -> i64[0..20] { return x + 1 } total trait Walk { fn walk(x: i64[0..10]) -> i64[0..20]; } impl Walk for i64 { fn walk(x: i64[0..10]) -> i64[0..20] { return helper(x) } } fn main() { }
```

<a id="E0448"></a>

### E0448 — unproven index in total function

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/place_bounds.rs`
- **Шаблон сообщения:**

```text
cannot prove this index is within bounds in a total function
```

**Подсказка:** use a static range or guard the index so 0 <= index < length is provable

**Пример:**

```bplus
#[total] fn first(xs: [4]i64, idx: i64) -> i64 { return xs[idx] } fn main() { }
```

<a id="E0449"></a>

### E0449 — unsafe division in total function

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/expr_ops.rs`, `crates/bpc-strict/src/checker/rules/place_compound.rs`
- **Шаблон сообщения:**

```text
divisor of `/` may be zero in a total function
```

**Подсказка:** use a static range that excludes zero or guard the divisor before dividing

**Пример:**

```bplus
#[total] fn quot(a: i64[0..100], b: i64) -> i64 { return a / b } fn main() { }
```

<a id="E0450"></a>

### E0450 — native FFI forbidden

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/capabilities_calls.rs`
- **Шаблон сообщения:**

```text
native FFI builtin `{name}` is forbidden in B-Plus code
```

**Подсказка:** remove the FFI call; use checked syscalls, files, sockets, or built-in drivers instead

**Пример:**

```bplus
fn main() { let h: i64 = dll_open("kernel32.dll") }
```

<a id="E0451"></a>

### E0451 — mutex locked twice

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/lifecycle.rs`
- **Шаблон сообщения:**

```text
mutex is already locked in this scope
```

**Подсказка:** release the mutex with `mutex_unlock` before locking it again

**Пример:**

```bplus
var M: i64 = 0 fn main() { mutex_lock(M); mutex_lock(M); mutex_unlock(M); mutex_unlock(M) }
```

<a id="E0452"></a>

### E0452 — invalid stack limit attribute

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/totality.rs`
- **Шаблон сообщения:**

```text
invalid `#[stack_limit(...)]` bound
```

**Подсказка:** use one `#[stack_limit(N)]` attribute with 1 <= N <= 65536

**Пример:**

```bplus
#[stack_limit(0)] fn isr() { } fn main() { }
```

<a id="E0453"></a>

### E0453 — mutex lock order violation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/lifecycle.rs`, `crates/bpc-strict/src/checker/rules/lock_rank.rs`
- **Шаблон сообщения:**

```text
mutexes are not acquired in strictly increasing rank order
```

**Подсказка:** declare one rank per mutex with `mutex_rank` and acquire locks in increasing rank order

**Пример:**

```bplus
var A: i64 = 0 var B: i64 = 0 fn main() { mutex_rank(A, 1); mutex_rank(B, 2); mutex_lock(B); mutex_lock(A); mutex_unlock(A); mutex_unlock(B) }
```

<a id="E0454"></a>

### E0454 — unreachable plan state

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/plan.rs`, `crates/bpc-strict/src/plan_graph.rs`
- **Шаблон сообщения:**

```text
state `{name}` is unreachable from initial state `{initial}`
```

**Подсказка:** add a transition into this state or remove the dead state

**Пример:**

```bplus
state Idle { on go -> Idle } state Ghost { on back -> Idle }
```

<a id="E0455"></a>

### E0455 — dead-end plan state

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/plan.rs`, `crates/bpc-strict/src/plan_graph.rs`
- **Шаблон сообщения:**

```text
state `{name}` has no outgoing transitions and is not marked `final`
```

**Подсказка:** add a transition or declare `final state {name} { ... }`

**Пример:**

```bplus
state Idle { on go -> Stuck } state Stuck { }
```

<a id="E0456"></a>

### E0456 — unconditional always cycle

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/plan.rs`, `crates/bpc-strict/src/plan_graph.rs`
- **Шаблон сообщения:**

```text
unguarded `always` transition from `{from}` to `{to}` is part of a cycle
```

**Подсказка:** add a guard, a fallback event, or break the cycle

**Пример:**

```bplus
state Loop { always -> Self }
```

<a id="E0457"></a>

### E0457 — shadowed transition

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/plan.rs`, `crates/bpc-strict/src/plan_graph.rs`
- **Шаблон сообщения:**

```text
transition `{event}` in state `{state}` is shadowed by an earlier unguarded transition
```

**Подсказка:** reorder the transitions, guard the earlier one, or remove the redundant transition

**Пример:**

```bplus
state A { on go -> B on go -> A } final state B { on back -> A }
```

<a id="E0458"></a>

### E0458 — impure transition guard

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/effects_guard.rs`, `crates/bpc-strict/src/checker/rules/extended/effects.rs`, `crates/bpc-strict/src/checker/rules/extended/effects_builtins.rs`
- **Шаблон сообщения:**

```text
guard of transition `{event}` in state `{state}` is impure
```

**Подсказка:** move side effects into the transition body or use a pure guard expression

**Пример:**

```bplus
fn bump() -> bool { print_i64(1) return true } state A { on go [bump()] -> Self } fire go
```

<a id="E0459"></a>

### E0459 — fire without reachable handler

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/plan.rs`, `crates/bpc-strict/src/plan_graph.rs`
- **Шаблон сообщения:**

```text
fire event `{event}` has no `on` handler in any reachable state
```

**Подсказка:** add an `on {event} -> ...` handler in a reachable state or remove the `fire`

**Пример:**

```bplus
state Idle { on tick -> Idle } fire missing
```

<a id="E0460"></a>

### E0460 — untrusted data reaches unsafe sink

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/taint.rs`, `crates/bpc-strict/src/checker/rules/calls.rs`
- **Шаблон сообщения:**

```text
untrusted network data reaches `{name}` without validation
```

**Подсказка:** validate the data with `sanitize_string` or `sanitize_i64` before using it in a filesystem or command sink

**Пример:**

```bplus
fn main() { let fd: i64 = net_tcp_listen(0); if fd < 0 { return } let buf: i64 = mem_alloc(64); if buf == 0 { return } let n: i64 = net_recv(fd, buf, 32); if n <= 0 { mem_free(buf); return } let w: i64 = write_file("x", buf as string); if w < 0 { print_i64(w) } mem_free(buf) }
```

<a id="E0461"></a>

### E0461 — secret data sent over network

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/secret.rs`, `crates/bpc-strict/src/checker/rules/calls.rs`
- **Шаблон сообщения:**

```text
secret data cannot be sent over the network
```

**Подсказка:** encrypt secret material first and send only the ciphertext, or keep it local

**Пример:**

```bplus
fn main() { var fd: i64 = 3; let p: i64 = mem_alloc(16); if p == 0 { return } mem_mark_secret(p); let r: i64 = net_udp_send_to(fd, p, 8, 53); if r < 0 { print_i64(r) } mem_free_secret(p, 16) }
```

<a id="E0462"></a>

### E0462 — heap budget exceeded or unproven

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/heap_budget.rs`
- **Шаблон сообщения:**

```text
heap allocation exceeds or cannot be proven within the function's `#[heap_budget]`
```

**Подсказка:** allocate with a constant size, keep allocations out of loops, and stay within the declared bound

**Пример:**

```bplus
#[heap_budget(16)] fn f() -> i64 { let p: i64 = mem_alloc(32); if p == 0 { return 0 } mem_free(p); return 1 } fn main() { print_i64(f()) }
```

<a id="E0463"></a>

### E0463 — local endpoint requires NetLocal

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/net_rules.rs`, `crates/bpc-strict/src/checker/rules/calls.rs`
- **Шаблон сообщения:**

```text
outbound connection to a local or private endpoint requires `NetLocal` capability
```

**Подсказка:** add a `NetLocal` capability parameter; public-only clients must not pass local ranges

**Пример:**

```bplus
fn client(cap: Net) { let fd: i64 = net_tcp_connect_timeout(80, 1000); if fd < 0 { return } let c: i64 = net_close(fd); if c < 0 { return } } fn main() { }
```

<a id="E0464"></a>

### E0464 — secret-dependent branch or comparison

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/secret.rs`, `crates/bpc-strict/src/checker/rules/calls.rs`
- **Шаблон сообщения:**

```text
secret-dependent {what} leaks timing information
```

**Подсказка:** route secret checks through `secret_eq_ct` or `mem_eq_secret` instead of branches or ordinary comparisons

**Пример:**

```bplus
fn main() { let a: i64 = mem_alloc(16); let b: i64 = mem_alloc(16); if a == 0 || b == 0 { return } mem_mark_secret(a); if a == b { print_i64(1) } mem_free_secret(a, 16); mem_free_secret(b, 16) }
```

<a id="E0465"></a>

### E0465 — nonce reused or not generated

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/calls.rs`, `crates/bpc-strict/src/checker/rules/secret.rs`
- **Шаблон сообщения:**

```text
nonce buffer was not generated by `csprng_fill` or is reused after consumption
```

**Подсказка:** fill a fresh nonce buffer with `csprng_fill` and call `nonce_consume` exactly once before encryption

**Пример:**

```bplus
fn main() { let p: i64 = mem_alloc(16); if p == 0 { return } nonce_consume(p, 16); mem_free(p) }
```

<a id="E0466"></a>

### E0466 — invalid hot-path or core-pinning attribute

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hot_path.rs`
- **Шаблон сообщения:**

```text
function has an invalid `#[pin_core(...)]` or `#[hot_path]` attribute or exceeds the hot-path stack budget
```

**Подсказка:** use one `#[pin_core(N)]` with 0 <= N <= 63, use argument-free `#[hot_path]`, and keep hot-path frames within 4096 bytes or set `#[stack_limit(N)]`

**Пример:**

```bplus
#[pin_core(64)] fn hot() -> i64 { return 1 } fn main() { print_i64(hot()) }
```

<a id="E0467"></a>

### E0467 - invalid state timeout

- **Stage:** `strict`
- **Source:** `crates/bpc-strict/src/checker/rules/plan.rs`
- **Message:**

```text
state timeout must be a constant literal between 1 and 600000 milliseconds
```

**Help:** use `timeout(N)` with a literal 1 <= N <= 600000

**Example:**

```bplus
state Wait { timeout(0) -> Wait }
```

<a id="E0468"></a>

### E0468 — non-finite float value

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/expr_support.rs`, `crates/bpc-strict/src/checker/rules/float_rules.rs`
- **Шаблон сообщения:**

```text
floating-point literal, operation, or cast produces NaN or infinity
```

**Подсказка:** use a finite literal, bound the operands, and avoid zero divisors or overflow

**Пример:**

```bplus
fn main() { let x: f64 = 0.0 / 0.0; print_i64(x as i64) }
```

<a id="E0469"></a>

### E0469 — unsafe float operation in total function

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/float_rules.rs`
- **Шаблон сообщения:**

```text
total float arithmetic, cast, or return may produce NaN, infinity, or an out-of-range integer
```

**Подсказка:** guard or bound operands so the floating-point result is finite and fits the target type

**Пример:**

```bplus
#[total] fn half(x: f64) -> f64 { return x / 2.0 } fn main() { }
```

<a id="E0470"></a>

### E0470 — missing or invalid test provider

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/providers.rs`
- **Шаблон сообщения:**

```text
test requires a capability or test control that its `provide` block does not cover
```

**Подсказка:** add a matching provider such as `Fs.Mem`, `Net.Mock`, `Clock.Manual`, or `Random.Fixed(seed)` to `provide`

**Пример:**

```bplus
test "reads" provide { Fs.Mem } { let x: i64 = read_file("note.txt") } fn main() { }
```

## E05xx — Понижение HIR и расширенная строгая проверка

<a id="E0501"></a>

### E0501 — unresolved declaration in lowering

- **Слой:** `hir`
- **Где выдаётся:** `crates/bpc-hir/src/lower/aggregate.rs`, `crates/bpc-hir/src/lower/items.rs`, `crates/bpc-hir/src/lower/pipeline.rs`, `crates/bpc-hir/src/lower/top.rs`
- **Шаблон сообщения:**

```text
`{name}` has no resolved declaration
```

**Подсказка:** declare the item at module scope

**Пример:**

```bplus
fn main() { missing() }
```

<a id="E0502"></a>

### E0502 — invalid integer literal in lowering

- **Слой:** `hir`
- **Где выдаётся:** `crates/bpc-hir/src/lower/pattern.rs`
- **Шаблон сообщения:**

```text
integer literal `{text}` cannot be parsed
```

**Подсказка:** use a decimal, hexadecimal, octal or binary integer literal

**Пример:**

```bplus
let x = 0xZZ
```

<a id="E0503"></a>

### E0503 — unknown field in lowering

- **Слой:** `hir`
- **Где выдаётся:** `crates/bpc-hir/src/lower/aggregate.rs`, `crates/bpc-hir/src/lower/expr.rs`
- **Шаблон сообщения:**

```text
field `{name}` was not found on the struct
```

**Подсказка:** use a field declared in the struct

**Пример:**

```bplus
print_i64(point.missing)
```

<a id="E0504"></a>

### E0504 — unknown enum variant in lowering

- **Слой:** `hir`
- **Где выдаётся:** `crates/bpc-hir/src/lower/expr.rs`, `crates/bpc-hir/src/lower/pattern.rs`
- **Шаблон сообщения:**

```text
enum variant `{name}` was not found
```

**Подсказка:** use a variant declared in the enum

**Пример:**

```bplus
let c = Color::Purple
```

<a id="E0510"></a>

### E0510 — non-exhaustive match

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/match_check.rs`
- **Шаблон сообщения:**

```text
non-exhaustive match: missing pattern: {pattern}
```

**Подсказка:** add the missing arm or a wildcard `_` arm

**Пример:**

```bplus
enum Color { Red, Green, Blue } fn f(c: Color) -> i64 { match c { Color.Red => { return 1 } Color.Green => { return 2 } } }
```

<a id="E0511"></a>

### E0511 — unproven decreases clause

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/decreases.rs`
- **Шаблон сообщения:**

```text
total function has loops or recursion without a provable `decreases` measure
```

**Подсказка:** add `decreases(expr)` and update the measure toward its bound in each loop or recursive call

**Пример:**

```bplus
#[total] fn count(n: i64) -> i64 { var i: i64 = n; while i > 0 { i -= 1 } return i } fn main() { }
```

<a id="E0512"></a>

### E0512 — contract not satisfied

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/contracts.rs`, `crates/bpc-strict/src/checker/rules/extended/contracts_walk.rs`
- **Шаблон сообщения:**

```text
`requires` or `ensures` contract is not provably satisfied
```

**Подсказка:** guard the call site or establish the postcondition before returning

**Пример:**

```bplus
fn need(x: i64) requires(x > 0) { } fn main() { need(0) }
```

<a id="E0513"></a>

### E0513 — effect promise violated

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/effects.rs`
- **Шаблон сообщения:**

```text
function declared `pure`, `#[no_alloc]`, or `#[no_io]` performs a forbidden effect
```

**Подсказка:** remove the effectful operation or drop the effect attribute

**Пример:**

```bplus
pure fn f() { print_i64(1) } fn main() { }
```

<a id="E0514"></a>

### E0514 — ignored must-use value

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/must_use.rs`
- **Шаблон сообщения:**

```text
return value of a must-use function, Result/Option, or status builtin is ignored
```

**Подсказка:** bind the result, check it, or explicitly consume it

**Пример:**

```bplus
#[must_use] fn f() -> i64 { return 1 } fn main() { f() }
```

<a id="E0515"></a>

### E0515 — unsafe construct forbidden

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/extended/unsafe_check.rs`
- **Шаблон сообщения:**

```text
raw pointer or `unsafe` identifier is forbidden by `#![forbid(unsafe)]`
```

**Подсказка:** remove the unsafe construct or the crate-level `forbid(unsafe)` attribute

**Пример:**

```bplus
#![forbid(unsafe)] fn f(p: *i64) { } fn main() { }
```

<a id="E0520"></a>

### E0520 — heap allocation outside init_alloc or repeated

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/alloc.rs`
- **Шаблон сообщения:**

```text
allocation inside `{name}` is forbidden: mem_alloc is allowed only once in an #[init_alloc] function
```

**Подсказка:** preallocate one aligned start arena once before any loop in an #[init_alloc] function, then pass a view or slice instead of calling mem_alloc

**Пример:**

```bplus
fn load() -> i64 { let raw: i64 = mem_alloc(64); if raw == 0 { return 0 } mem_free(raw); return 1 } fn main() { print_i64(load()) }
```

<a id="E0521"></a>

### E0521 — runtime bounds check in loop

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/place_bounds.rs`
- **Шаблон сообщения:**

```text
cannot prove this index is within bounds inside a loop; runtime BoundsCheck is forbidden
```

**Подсказка:** iterate with a static range `i64[0..N]` or guard the index so 0 <= index < length is provable without runtime BoundsCheck

**Пример:**

```bplus
fn sum_all(values: [4]i64, count: i64) -> i64 { var total: i64 = 0; var index: i64 = 0; while index < count { total += values[index]; index += 1 } return total } fn main() { }
```

<a id="E0522"></a>

### E0522 — unaligned buffer in hot, GPU, or SIMD code

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/align.rs`
- **Шаблон сообщения:**

```text
struct `{name}` participates in hot-path, GPU, or SIMD work but is not 64-byte aligned
```

**Подсказка:** add #[align(64)] to the struct and wrap anonymous buffers as Aligned<64, T>; attributes cannot align function parameters or locals

**Пример:**

```bplus
struct Samples { values: [4]i64 } #[hot_path] fn first(samples: Samples) -> i64 { return samples.values[0] } fn main() { }
```

<a id="E0523"></a>

### E0523 — unclear call or parameter style

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/calls.rs`
- **Шаблон сообщения:**

```text
call to `{name}` with {count} arguments must use named arguments `param: value`
```

**Подсказка:** write every argument as `param: value`, use descriptive parameter names, and mark public functions `pure` or `needs { ... }`

**Пример:**

```bplus
fn mix(first: i64, second: i64, third: i64) -> i64 { return first + second + third } fn main() { print_i64(mix(1, 2, 3)) }
```

<a id="E0524"></a>

### E0524 — hot-path function is not vectorized

- **Слой:** `mir`
- **Где выдаётся:** `crates/bpc-cli/src/hard_vector_check.rs`
- **Шаблон сообщения:**

```text
function `{name}` is marked #[hot_path] but MIR optimization produced no vectorized instruction (no u8x16/u8x32/BitPlane<256> operation and no auto-vectorized or tiled loop)
```

**Подсказка:** use explicit u8x16/u8x32/BitPlane<256> SIMD over static i64[0..N] ranges, or remove #[hot_path] from scalar code

**Пример:**

```bplus
#[hot_path] fn add_one(value: i64) -> i64 { return value + 1 } fn main() { print_i64(add_one(1)) }
```

<a id="E0525"></a>

### E0525 — test without a real assertion

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/tests.rs`
- **Шаблон сообщения:**

```text
test `{name}` has no assert checks
```

**Подсказка:** add `assert(actual == expected)` over the result of a real function call and avoid tautologies

**Пример:**

```bplus
test "adds" { let value: i64 = 0 } fn main() { }
```

<a id="E0526"></a>

### E0526 — stub function ignores parameters

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/stubs.rs`
- **Шаблон сообщения:**

```text
function `{name}` is a stub: it ignores every parameter and returns a literal constant
```

**Подсказка:** compute the result from the parameters or remove the stub

**Пример:**

```bplus
fn double(value: i64) -> i64 { return 42 } fn main() { print_i64(double(1)) }
```

<a id="E0527"></a>

### E0527 — ignored return value or masked error

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/returns.rs`
- **Шаблон сообщения:**

```text
return value of a non-void function call is ignored
```

**Подсказка:** bind the result and check it, return it, or propagate the error with `?`; never mask an error branch with a success code in `otherwise =>`

**Пример:**

```bplus
fn compute(value: i64) -> i64 { return value + 1 } fn main() { compute(1) }
```

<a id="E0528"></a>

### E0528 — hardcoded test constant

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hardcode.rs`
- **Шаблон сообщения:**

```text
comparison against test constant `{constant}` looks hardcoded to inline test data
```

**Подсказка:** compute from the input value or express the rule as a general invariant instead of matching a test literal

**Пример:**

```bplus
fn check(value: i64) -> bool { return value == 42 } test "answer" { assert(check(42)) } fn main() { }
```

<a id="E0529"></a>

### E0529 — test survives degenerate mutation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-cli/src/tester.rs`
- **Шаблон сообщения:**

```text
test `{name}` survived a degenerate mutation: return -> constant, inverted comparison, or zero loop step
```

**Подсказка:** strengthen assertions so every degenerate mutant fails; run `bpc test --audit` to check mutation coverage

**Пример:**

```bplus
fn square(value: i64) -> i64 { return value * value } test "square" { assert(square(3) >= 0) } fn main() { }
```

<a id="E0530"></a>

### E0530 — bloated magic allocation without a size formula

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/bloat.rs`
- **Шаблон сообщения:**

```text
allocation `{call}` is a magic bloat constant without a size formula
```

**Подсказка:** derive the byte count from element count and type size, such as `COUNT * sizeof(i64)` or a named `const` dimension; do not encode 65536/100000/1048576 magic sizes

**Пример:**

```bplus
fn main() { let raw: i64 = mem_alloc(65536); }
```

<a id="E0531"></a>

### E0531 — copy-paste or duplicated function body

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/copy_paste.rs`
- **Шаблон сообщения:**

```text
copy-paste detected: the same statement block repeats 3 times in a row
```

**Подсказка:** replace the repeated block with a loop over a static range or extract a shared helper function; duplicate function bodies are rejected too

**Пример:**

```bplus
fn fill() -> i64 { var total: i64 = 0; total += 1; total += 1; total += 1; return total } fn main() { print_i64(fill()) }
```

<a id="E0532"></a>

### E0532 — parameter has no real dataflow use

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/taint_params.rs`
- **Шаблон сообщения:**

```text
parameter `{name}` of `{function}` has no real dataflow into the result or memory state
```

**Подсказка:** feed the parameter into the returned value, a written `mut view`, or a real effect; `let _ = param`, `param + 0`, and `param * 1` are not real uses

**Пример:**

```bplus
fn compute(value: i64) -> i64 { let _ = value; return 7 } fn main() { print_i64(compute(1)) }
```

<a id="E0533"></a>

### E0533 — cast hack or unproven narrowing cast

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/casts.rs`
- **Шаблон сообщения:**

```text
chained cast detected: multi-step type laundering is forbidden
```

**Подсказка:** convert once through a checked, range-proven cast or explicit byte helper; pointer casts belong only to FFI modules and `&mut owner as *View`; narrowing requires proven `i64[0..MAX]` ranges

**Пример:**

```bplus
fn main() { let value: i64 = 1; let laundered: u64 = value as u64 as i64 as u64; }
```

<a id="E0534"></a>

### E0534 — magic number in logic or indexing

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/magic.rs`
- **Шаблон сообщения:**

```text
magic number `{literal}` in {place} must be a named constant
```

**Подсказка:** declare `const UPPER_SNAKE: i64 = VALUE` and reference it in conditions, loop bounds, and indices; only 0, 1, 2, 4, 8, 16, 32, 64 literals are allowed

**Пример:**

```bplus
fn clamp_limit(value: i64) -> i64 { return when { value > 100 => 100, otherwise => value } } fn main() { print_i64(clamp_limit(5)) }
```

<a id="E0535"></a>

### E0535 — spaghetti control flow exceeds depth or complexity limit

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/complexity.rs`
- **Шаблон сообщения:**

```text
function `{name}` nests control flow {depth} levels deep (limit 3)
```

**Подсказка:** flatten control flow with pure helper functions and `when ... otherwise` chains; keep nesting <= 3 and cyclomatic complexity <= 12

**Пример:**

```bplus
fn deep(a: i64, b: i64, c: i64, d: i64) -> i64 { if a > 0 { if b > 0 { if c > 0 { if d > 0 { return 1 } } } } return 0 } fn main() { print_i64(deep(1, 1, 1, 1)) }
```

<a id="E0536"></a>

### E0536 — empty branch body

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/empty_branch.rs`
- **Шаблон сообщения:**

```text
empty branch body in {place} is forbidden
```

**Подсказка:** handle the case explicitly, return an error/status value, or remove the dead branch instead of silencing it with `{ }` or `otherwise => { }`

**Пример:**

```bplus
fn pick(value: i64) -> i64 { return when { value > 0 => 1, otherwise => { } } } fn main() { print_i64(pick(0)) }
```

<a id="E0537"></a>

### E0537 — hidden copy of a large aggregate

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/copy_bloat.rs`
- **Шаблон сообщения:**

```text
parameter copies a value larger than 32 bytes; pass a view, slice, or reference instead
```

**Подсказка:** pass `&T`, `&mut T`, or a `view` slice so the callee borrows the data without copying

**Пример:**

```bplus
struct Packet { data: [8]i64 } fn total(packet: Packet) -> i64 { return packet.data[0] } fn main() { let packet: Packet = Packet { data: [1, 2, 3, 4, 5, 6, 7, 8] }; print_i64(total(packet: packet)) }
```

<a id="E0538"></a>

### E0538 — hot struct cache-line layout is ragged

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/layout.rs`
- **Шаблон сообщения:**

```text
hot struct `{name}` is {size} bytes: {reason}
```

**Подсказка:** order hot struct fields from largest alignment to smallest and add explicit padding to a whole 64-byte cache-line multiple

**Пример:**

```bplus
#[align(64)] struct Sample { tag: u8, value: i64, extra: i64, tail: i64 } fn main() { }
```

<a id="E0539"></a>

### E0539 — var is mutable without a real mutation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/immutability.rs`
- **Шаблон сообщения:**

```text
`var` binding is never mutated; declare it with immutable `let` instead
```

**Подсказка:** use `let` for values that never change; reserve `var` for local counters and accumulators actually mutated in a loop, and initialize mutable values from parameters instead of overwriting them

**Пример:**

```bplus
fn total() -> i64 { var value: i64 = 1; return value } fn main() { print_i64(total()) }
```

<a id="E0540"></a>

### E0540 — constant name repeats its numeric value

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/const_names.rs`
- **Шаблон сообщения:**

```text
constant `{name}` only repeats its numeric value `{value}`
```

**Подсказка:** rename the constant by its domain role, for example MAX_RETRIES or HEADER_BYTES

**Пример:**

```bplus
fn main() { const NUM_15: i64 = 15; print_i64(NUM_15) }
```

<a id="E0541"></a>

### E0541 — garbage identifier name

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_names.rs`
- **Шаблон сообщения:**

```text
garbage {role} name `{name}` is forbidden
```

**Подсказка:** rename the identifier after its domain role instead of placeholder abbreviations or single letters

**Пример:**

```bplus
fn main() { let tmp_value: i64 = 3; print_i64(tmp_value) }
```

<a id="E0542"></a>

### E0542 — dead single-use local constant

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_constants.rs`
- **Шаблон сообщения:**

```text
local constant `{name}` is used fewer than 2 times
```

**Подсказка:** move the constant to module level at the top of the file or use it in at least two places

**Пример:**

```bplus
fn main() { const LIMIT: i64 = 10; print_i64(LIMIT) }
```

<a id="E0543"></a>

### E0543 — fake parameter use

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_fake_use.rs`
- **Шаблон сообщения:**

```text
neutral operation on a parameter is a fake use; remove the parameter or use it for real dataflow
```

**Подсказка:** delete the idle expression and drop parameters that are not needed by the function

**Пример:**

```bplus
fn compute(value: i64) -> i64 { let ignored: i64 = value + 0; return 3 } fn main() { print_i64(compute(2)) }
```

<a id="E0544"></a>

### E0544 — function body exceeds length limit

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_size.rs`
- **Шаблон сообщения:**

```text
function `{name}` body has {lines} statement lines (limit 50)
```

**Подсказка:** extract cohesive pure helper functions or a config struct so one function stays at most 50 body lines

**Пример:**

```bplus
fn main() { let value: i64 = 1; print_i64(value) }
```

<a id="E0545"></a>

### E0545 — unbounded while loop

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_loops.rs`
- **Шаблон сообщения:**

```text
unbounded while loop has no explicit fuse counter against a named constant
```

**Подсказка:** add a monotonic fuse counter guarded by `steps < MAX_..._STEPS` and increment it in the loop body

**Пример:**

```bplus
fn main() { var steps: i64 = 0; while steps < 8 { steps += 1 } }
```

<a id="E0546"></a>

### E0546 — magic string literal in logic

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_strings.rs`
- **Шаблон сообщения:**

```text
magic string literal "{literal}" in logic must be a named constant
```

**Подсказка:** declare a module-level or local const with a domain name and reference the constant instead

**Пример:**

```bplus
fn main() { let key: string = "token"; print(key) }
```

<a id="E0547"></a>

### E0547 — boolean trap parameter

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_params.rs`
- **Шаблон сообщения:**

```text
function `{name}` has boolean parameter `{parameter}` in a multi-argument signature
```

**Подсказка:** replace the bool flag with a named enum such as Mode::Enabled / Mode::Disabled

**Пример:**

```bplus
fn load(path: string, force: bool) -> i64 { return 1 } fn main() { print_i64(load(path: "x", force: true)) }
```

<a id="E0548"></a>

### E0548 — allocation inside loop

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_loop_alloc.rs`
- **Шаблон сообщения:**

```text
allocation or string concat `{name}` inside a loop is forbidden
```

**Подсказка:** preallocate one buffer before the loop and fill it in place; never allocate per iteration

**Пример:**

```bplus
fn main() { for i in 0..4 { let text: string = i64_to_string(i); print(text) } }
```

<a id="E0549"></a>

### E0549 — silent error fallback stub

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_errors.rs`
- **Шаблон сообщения:**

```text
error branch returns a silent stub literal (0, "", or false)
```

**Подсказка:** propagate the error explicitly through a status/error result instead of returning a success stub

**Пример:**

```bplus
fn parse(status: i64) -> i64 { if status != 0 { return 0 } return status } fn main() { print_i64(parse(1)) }
```

<a id="E0550"></a>

### E0550 — parameter bloat

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_params.rs`
- **Шаблон сообщения:**

```text
function `{name}` has {count} parameters (limit 5)
```

**Подсказка:** group related arguments into a domain config struct passed by reference

**Пример:**

```bplus
fn build(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64) -> i64 { return 1 } fn main() { print_i64(build(a: 0, b: 1, c: 2, d: 3, e: 4, f: 5)) }
```

<a id="E0551"></a>

### E0551 — accidental quadratic nested loop

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_loops.rs`
- **Шаблон сообщения:**

```text
nested loop creates accidental quadratic work
```

**Подсказка:** extract one loop into a helper or mark a deliberate fixed-size kernel with #[matrix_kernel]

**Пример:**

```bplus
fn main() { for i in 0..4 { for j in 0..4 { print_i64(i + j) } } }
```

<a id="E0552"></a>

### E0552 — ambiguous unit constant

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_constants.rs`
- **Шаблон сообщения:**

```text
constant `{name}` carries `{word}` but has no measurement unit suffix
```

**Подсказка:** end the constant name with _MS, _US, _SEC, _BYTES, _KB, _MB, or _ITEMS so the unit is unambiguous

**Пример:**

```bplus
const IO_TIMEOUT: i64 = 50; fn main() { print_i64(IO_TIMEOUT) }
```

<a id="E0553"></a>

### E0553 — unproven division denominator

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_div.rs`
- **Шаблон сообщения:**

```text
division or remainder by a variable denominator is not proven nonzero
```

**Подсказка:** guard the denominator first with `if denominator == 0 { return ... }` or `assert(denominator != 0)`

**Пример:**

```bplus
fn share(total: i64, parts: i64) -> i64 { return total / parts } fn main() { print_i64(share(12, 3)) }
```

<a id="E0554"></a>

### E0554 — trivial test input

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_tests.rs`
- **Шаблон сообщения:**

```text
test array input has {count} elements; use at least 4 varied values
```

**Подсказка:** replace the trivial test vector with at least four nontrivial varied values

**Пример:**

```bplus
test tiny() { let values: [2]i64 = [1, 1]; assert(values[0] == 1) } fn main() { }
```

<a id="E0555"></a>

### E0555 — manual buffer offset arithmetic

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_buffers.rs`
- **Шаблон сообщения:**

```text
manual buffer offset arithmetic is forbidden; use a cursor struct (PacketWriter/ByteReader)
```

**Подсказка:** replace `offset + n` computations with a cursor field advanced by the reader/writer helper

**Пример:**

```bplus
fn main() { var buffer: [4]i64 = [0, 0, 0, 0]; let at: i64 = 1; buffer[at + 2] = 7; print_i64(buffer[0]) }
```

<a id="E0556"></a>

### E0556 — overflow-prone bounds check

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_buffers.rs`
- **Шаблон сообщения:**

```text
overflow-prone bounds check adds offsets; use a subtraction guard (capacity - position >= length)
```

**Подсказка:** rewrite `position + length > capacity` as `capacity - position >= length` so the check cannot overflow

**Пример:**

```bplus
fn fits(position: i64, length: i64, capacity: i64) -> i64 { if position + length > capacity { return 0 } return 1 } fn main() { print_i64(fits(position: 1, length: 2, capacity: 4)) }
```

<a id="E0557"></a>

### E0557 — unchecked write without capacity guard

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_unchecked.rs`
- **Шаблон сообщения:**

```text
call to `{name}` has no preceding `*_ensure` capacity guard in this function
```

**Подсказка:** call the matching `*_ensure` guard once at the top of the function before any `*_unchecked` writes

**Пример:**

```bplus
fn main() { writer_write_unchecked(0, 1) }
```

<a id="E0558"></a>

### E0558 — identical if/else branches

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/duplicate_branch.rs`
- **Шаблон сообщения:**

```text
identical `if` and `else` branches are forbidden
```

**Подсказка:** remove the redundant branch or make each branch perform distinct work

**Пример:**

```bplus
fn pick(value: i64) -> i64 { if value > 0 { return value } else { return value } }
fn main() { print_i64(pick(2)) }
```

<a id="E0559"></a>

### E0559 — non-intrinsic checked arithmetic

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/checked_intrinsic.rs`
- **Шаблон сообщения:**

```text
`{name}` uses {kind} instead of a direct native checked or saturating intrinsic call
```

**Подсказка:** map checked/saturating operations directly to native CPU intrinsics (`add`/`imul` plus the `OF` flag) instead of `/`, `%`, `if`, or `while`; define `const I64_MIN: i64 = -9223372036854775807 - 1`

**Пример:**

```bplus
const I64_MIN: i64 = -9223372036854775807 - 1
pure fn checked_add_i64(a: i64, b: i64) -> i64 { return __builtin_checked_add_i64(a: a, b: b) }
```

<a id="E0560"></a>

### E0560 — missing loop tail guard

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/loop_tail_guard.rs`
- **Шаблон сообщения:**

```text
step-limited `while` loop on `{index}` and `{step}` has no residual tail guard after the loop
```

**Подсказка:** add `if index < length { return err }` immediately after a `while index < length && steps < MAX_STEPS` loop, or an explicit error/truncation exit when the step limit is reached

**Пример:**

```bplus
while index < length && steps < MAX_STEPS {
    index += 1
    steps += 1
}
if index < length { return err }
```

<a id="E0561"></a>

### E0561 — loop-invariant branch or mutation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/loop_invariant.rs`
- **Шаблон сообщения:**

```text
loop-invariant branch or mutation inside a loop must be hoisted before the loop
```

**Подсказка:** hoist invariant branches or sign-selecting helper calls before the loop: `let sign: i64 = if negative { -1 } else { 1 }`, then use `digit * sign` in the body

**Пример:**

```bplus
let sign: i64 = if negative { -1 } else { 1 }
while index < length {
    accumulated += digit * sign
    index += 1
}
```

<a id="E0562"></a>

### E0562 — excessive blank lines

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/hygiene_whitespace.rs`
- **Шаблон сообщения:**

```text
consecutive blank lines or a blank line before closing `}` is forbidden
```

**Подсказка:** keep at most one consecutive blank line and remove any blank line immediately before `}`; `bpc fix --write` applies the safe fix automatically

**Пример:**

```bplus
fn main() {
    print("ok")

}
```

<a id="E0563"></a>

### E0563 — socket configuration or fixed chunking inside network loop

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/network_loops.rs`
- **Шаблон сообщения:**

```text
socket configuration or constant cursor increment inside a network loop is forbidden
```

**Подсказка:** set the timeout once before the loop and advance the cursor by the actual `net_send`/`net_recv` result (`offset += sent`)

**Пример:**

```bplus
let sent: i64 = net_send(socket: sock, buffer: buf + offset, length: remaining)
if sent <= 0 { return NET_IO_ERROR }
offset += sent
```

<a id="E0564"></a>

### E0564 — unconditional idle counter in network loop

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/network_idle.rs`
- **Шаблон сообщения:**

```text
idle/progress fuse counter `{name}` is incremented unconditionally in a network loop
```

**Подсказка:** reset the idle counter on real I/O progress (`if got > 0 { offset += got; idle_steps = 0 } else { idle_steps += 1 }`) or increment it only in the timeout branch

**Пример:**

```bplus
if got > 0 {
    offset += got
    idle_steps = 0
} else {
    idle_steps += 1
}
```

<a id="E0565"></a>

### E0565 — hand-written IPv4 mask or missing upper bound

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/network_addr.rs`
- **Шаблон сообщения:**

```text
hand-written IPv4 bit mask or IPv4 range check without upper bound is forbidden
```

**Подсказка:** use `net_addr_is_reserved` / `net_addr_port_valid` from `std/net.bplus` and validate `addr >= 0 && addr <= 4294967295`

**Пример:**

```bplus
if !net_addr_port_valid(addr: addr, port: port) { return NET_ERROR }
if !net_addr_is_reserved(first_octet: first, second_octet: second, third_octet: third) { return NET_ERROR }
```

<a id="E0566"></a>

### E0566 — missing buffer address validation before I/O

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/network_buffers.rs`
- **Шаблон сообщения:**

```text
call to `{name}` passes a buffer address without a preceding `buf_addr != 0` validation
```

**Подсказка:** validate the buffer descriptor first: `if io.len < 0 || (io.len > 0 && io.buf_addr == 0) { return false }`

**Пример:**

```bplus
if io.len < 0 || (io.len > 0 && io.buf_addr == 0) { return false }
let sent: i64 = net_send(socket: io.fd, buffer: io.buf_addr, length: io.len)
```

<a id="E0567"></a>

### E0567 — ambiguous socket EOF handling

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/net_eof.rs`
- **Шаблон сообщения:**

```text
`{name} == 0` (EOF) branch must return or break immediately instead of continuing the network loop
```

**Подсказка:** treat 0 as strict EOF: `if got == 0 { return NET_IO_ERROR }`; retry only on `got == NET_WOULD_BLOCK` (-2) and return immediately on any other negative result

**Пример:**

```bplus
let got: i64 = net_recv(socket: sock, buffer: buf + total, length: remaining)
if got > 0 {
    total += got
    idle_steps = 0
} else if got == NET_WOULD_BLOCK {
    idle_steps += 1
} else {
    return NET_IO_ERROR
}
```

<a id="E0568"></a>

### E0568 — signed address comparison

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/address_compare.rs`
- **Шаблон сообщения:**

```text
signed address validity comparison with zero is forbidden; use `addr == 0` or `addr != 0`
```

**Подсказка:** compare addresses only against zero (`addr == 0` / `addr != 0`): higher-half kernel addresses are negative i64 values

**Пример:**

```bplus
if io.buf_addr == 0 { return NET_ERROR }
```

<a id="E0569"></a>

### E0569 — unmasked right shift on signed i64

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/shift_ops.rs`
- **Шаблон сообщения:**

```text
right shift on signed i64 without a bit mask or proven non-negative value is forbidden
```

**Подсказка:** wrap the unpacking shift in a mask: `(value >> shift) & MASK`, or declare `value` as `i64[0..MAX]` / guard `value >= 0`

**Пример:**

```bplus
let octet: i64 = (address >> shift) & NET_MAX_OCTET
```

<a id="E0570"></a>

### E0570 — unproven left shift of a variable

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/shift_ops.rs`
- **Шаблон сообщения:**

```text
left shift of a variable has no proven `0 <= value <= MAX_FOR_BITS` range bound
```

**Подсказка:** guard `value >= 0 && value <= MAX_FOR_BITS` or use a ranged `i64[0..MAX]` type before packing fields with `<<`

**Пример:**

```bplus
if value < 0 || value > 255 { return false }
let packed: i64 = value << 8
```

<a id="E0571"></a>

### E0571 — repeated struct literal

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/struct_repeat.rs`
- **Шаблон сообщения:**

```text
struct literal `{name}` is repeated 3 or more times in one function; extract a pure constructor
```

**Подсказка:** return the literal from one `pure fn` constructor and reuse it on every exit path

**Пример:**

```bplus
pure fn packet_error() -> PacketResult { return PacketResult { code: -1, offset: 0, ok: false } }
```

<a id="E0572"></a>

### E0572 — duplicated validator predicate

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/validator_dedup.rs`
- **Шаблон сообщения:**

```text
condition duplicates the predicate of a `*_is_valid(...) -> bool` function; call the validator instead
```

**Подсказка:** replace the repeated field checks with a call to the existing `*_is_valid` predicate

**Пример:**

```bplus
if !mmio_u16_valid(reg: reg) { return false }
```

<a id="E0573"></a>

### E0573 — non-ASCII character in code or identifier

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/non_ascii.rs`
- **Шаблон сообщения:**

```text
non-ASCII character outside string/char literals and comments is forbidden
```

**Подсказка:** replace homoglyphs and non-ASCII characters with their ASCII equivalents; only strings, chars and comments may contain Unicode

**Пример:**

```bplus
let value = 1
```

<a id="E0574"></a>

### E0574 — unsafe numeric parser accumulation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/numeric_parse.rs`
- **Шаблон сообщения:**

```text
raw `* 10` / `+ digit` accumulation or non-digit `break` in a numeric parser is forbidden
```

**Подсказка:** use `checked_mul_i64` / `checked_add_i64` / `parse_i64` and return an error on non-digit characters

**Пример:**

```bplus
let scaled: CheckedI64 = checked_mul_i64(accumulated, 10)
if !scaled.ok { return option_err::<i64>(0) }
```

<a id="E0575"></a>

### E0575 — CSPRNG failure fallback

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/csprng_guard_helpers.rs`
- **Шаблон сообщения:**

```text
CSPRNG failure path must immediately return an empty/error value
```

**Подсказка:** check the CSPRNG result right after the call and return empty/error immediately; never continue with fallback entropy

**Пример:**

```bplus
if csprng_fill(addr as *u8, 16) != 0 { return "" }
```

<a id="E0576"></a>

### E0576 — leaked local allocation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/alloc_ownership_live.rs`
- **Шаблон сообщения:**

```text
local allocation is not freed or ownership-transferred on every return path
```

**Подсказка:** call `mem_free` before every return including early returns, or transfer ownership; `#[init_alloc]` functions are exempt

**Пример:**

```bplus
let raw = mem_alloc(16)
if raw == 0 { return "" }
mem_free(raw)
return "ok"
```

<a id="E0577"></a>

### E0577 — unvalidated delimiter concatenation

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/delimiter_concat.rs`
- **Шаблон сообщения:**

```text
`str_concat` with a delimiter literal requires prior `str_find_byte(...) < 0` validation of each input
```

**Подсказка:** validate `str_find_byte(text: input, byte_val: DELIM, start: 0) < 0` before joining fields with a delimiter literal

**Пример:**

```bplus
if str_find_byte(text: subject, byte_val: 124, start: 0) < 0 {
    return str_concat(subject, "|")
}
```

<a id="E0578"></a>

### E0578 — duplicated concrete trait impls

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/specialization.rs`
- **Шаблон сообщения:**

```text
2 or more concrete impls `Trait for Wrapper<Concrete>` have identical bodies; use one generic impl
```

**Подсказка:** replace the duplicated concrete impls with one generic impl over the wrapper type parameter

**Пример:**

```bplus
impl<I: Iterator> Iterator for MapIter<I> { ... }
```

<a id="E0579"></a>

### E0579 — pointer/length constructor without guard

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/ptr_len_ctor.rs`
- **Шаблон сообщения:**

```text
`*_new`/`*_iter`/`*_view` constructor does not validate `len <= 0 || ptr == null` before storing
```

**Подсказка:** start with `if len <= 0 || ptr == null { return <empty safe value> }` before constructing the wrapper

**Пример:**

```bplus
if length <= 0 || elements == null { return SliceIter::<T> { elements: elements, index: 0, length: 0 } }
```

<a id="E0580"></a>

### E0580 — trailing semicolon on statement

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/trailing_semicolon.rs`
- **Шаблон сообщения:**

```text
trailing `;` on a statement is forbidden in B-Plus
```

**Подсказка:** remove the trailing `;`; statements end at the newline, and `bpc fix --write` applies the safe fix automatically

**Пример:**

```bplus
let value: i64 = 1;
```

<a id="E0581"></a>

### E0581 — MMIO access without validator call

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/mmio_access.rs`
- **Шаблон сообщения:**

```text
hardware/MMIO access function must call its matching `*_valid` validator inside the operation
```

**Подсказка:** add `if !mmio_u16_valid(reg: reg) { return ... }` at the top of the read/write function; validation only in `*_new` is insufficient

**Пример:**

```bplus
fn mmio_u16_read(reg: &MmioU16) -> Option<i64> {
    if !mmio_u16_valid(reg: reg) { return Option::<i64>.None }
    return Option::<i64>.Some(mmio_read_u16(reg.addr))
}
```

<a id="E0582"></a>

### E0582 — tautological absolute-limit bounds check

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/tautological_bound.rs`
- **Шаблон сообщения:**

```text
tautological bounds check against an absolute type limit (`x < I64_MIN`, `x > I64_MAX`, `x >= I64_MIN`, `x <= I64_MAX`)
```

**Подсказка:** remove the check against the absolute type limit and compare against a meaningful business/range bound instead

**Пример:**

```bplus
if value < 0 || value > MAX_VALUE { return false }
```

<a id="E0583"></a>

### E0583 — bare zero return on read validation failure

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/hard_style/zero_read_error.rs`
- **Шаблон сообщения:**

```text
`*_read` function returns bare `0` on a validation-failure path where 0 is a valid value
```

**Подсказка:** return `Option<T>` (`Option.None` for invalid, `Option.Some(0)` for real zero) or an explicit error status

**Пример:**

```bplus
fn mmio_u16_read(reg: &MmioU16) -> Option<i64> {
    if !mmio_u16_valid(reg: reg) { return Option::<i64>.None }
    return Option::<i64>.Some(mmio_read_u16(reg.addr))
}
```

<a id="E0584"></a>

### E0584 — parallel_batch shared mutation or mutable shared data

- **Слой:** `strict`
- **Где выдаётся:** `crates/bpc-strict/src/checker/rules/thread_data.rs`
- **Шаблон сообщения:**

```text
parallel_batch shared data must be immutable; pass read-only `&T` shared state and keep mutable buffers in isolated per-worker scratch
```

**Подсказка:** pass `shared: (&database) as i64` with an immutable `&Database` step parameter, read shared state only, keep writes in the `&mut Scratch` parameter, and never write globals from the step

**Пример:**

```bplus
fn work(index: i64, shared: &Database, scratch: &mut Scratch) -> i64 {
    scratch.acc = shared.base + index
    return scratch.acc
}
let total: i64 = parallel_batch(count: 4, workers: 2, shared: (&database) as i64, scratch_bytes: 64, step: work)
```


## E06xx — BIR: понижение и верификация

<a id="E0601"></a>

### E0601 — invalid BIR place or block

- **Слой:** `bir`
- **Где выдаётся:** `crates/bpc-bir/src/lower/place.rs`, `crates/bpc-bir/src/verify.rs`
- **Шаблон сообщения:**

```text
assignment target is not a place
```

**Подсказка:** assign to a variable, field or index

**Пример:**

```bplus
1 = 2
```

<a id="E0602"></a>

### E0602 — out-of-range BIR register or block

- **Слой:** `bir`
- **Где выдаётся:** `crates/bpc-bir/src/verify.rs`
- **Шаблон сообщения:**

```text
uses out-of-range register {index}
```

**Подсказка:** report a compiler bug; valid BIR never references missing ids

**Пример:**

```bplus
compiler bug
```

<a id="E0603"></a>

### E0603 — unsupported construct in BIR

- **Слой:** `bir`
- **Где выдаётся:** `crates/bpc-bir/src/lower/expr.rs`, `crates/bpc-bir/src/lower/place.rs`, `crates/bpc-bir/src/lower/stmt.rs`
- **Шаблон сообщения:**

```text
`{construct}` is not supported by BIR lowering yet
```

**Подсказка:** simplify the construct or use a supported alternative

**Пример:**

```bplus
let x = 0..3
```

<a id="E0604"></a>

### E0604 — loop control outside loop in BIR

- **Слой:** `bir`
- **Где выдаётся:** `crates/bpc-bir/src/lower/expr.rs`
- **Шаблон сообщения:**

```text
`{keyword}` appears outside a loop
```

**Подсказка:** move the statement inside a loop

**Пример:**

```bplus
fn main() { continue }
```

## E07xx — MIR: понижение и верификация

<a id="E0701"></a>

### E0701 — invalid MIR lowering

- **Слой:** `mir`
- **Где выдаётся:** `crates/bpc-mir/src/lower/place.rs`, `crates/bpc-mir/src/lower/slice.rs`, `crates/bpc-mir/src/verify.rs`
- **Шаблон сообщения:**

```text
index projection applied to a non-array value
```

**Подсказка:** index an array or slice value

**Пример:**

```bplus
let x = 1
let y = x[0]
```

<a id="E0702"></a>

### E0702 — out-of-range MIR id

- **Слой:** `mir`
- **Где выдаётся:** `crates/bpc-mir/src/verify.rs`
- **Шаблон сообщения:**

```text
uses out-of-range virtual register {index}
```

**Подсказка:** report a compiler bug if the source program is valid

**Пример:**

```bplus
compiler bug
```

## Устаревшие коды

Следующие коды встречались в удалённой Zig-реализации и больше
не выдаются Rust-компилятором: `E0003`, `E0004`, `E0103`, `E0105`,
`E0106`, `E0108`, `E0142`, `E0203`–`E0209`, `E0211`, `E0901`–`E0904`.
Не используйте их в новых тестах и документации; они остаются только
в истории репозитория.

## Правила добавления кода

1. Код имеет формат `E` + четыре цифры и не меняет смысл после выпуска.
2. Структурная диагностика содержит `id`, `severity`, `stage`, `message`;
   обычная диагностика обязана иметь `span`, а ошибка (`error`) — `help`
   либо хотя бы один `fix` (иначе `Diagnostic::validate` вернёт ошибку).
   Внутренняя диагностика (`stage == internal`) требует `trace_id` и не
   должна нести `fixes`.
3. Для нового кода добавьте `Entry` в подходящий `explain_*.rs` и тест в
   том крейте, где живёт правило. Тест `explain_tests.rs` сверяет каталог
   с `ACTIVE_CODES` на точное равенство множеств кодов.
4. Обновите `AGENTS/ERROR_CODES.md` и таблицы в
   `docs/language/diagnostics.md` и `docs/language/en/diagnostics.md`
   (все три файла генерируются из каталога `bpc explain`).
5. `bpc explain <код>` должен печатать заголовок, слой, шаблон,
   подсказку и пример; `--format=json` и `--format=agent` дают одинаковый
   JSON `bpc.explain/1` с полями `schema`, `id`, `title`, `stage`,
   `message`, `help`, `example`, `docs`. Слой в `bpc explain` — это
   отдельная строка каталога (`parse`, `sema`, `type`, `layout`,
   `strict`, `frontend`, `hir`, `bir`, `mir`), она не обязана совпадать
   со значением `stage` в `Diagnostic`.
