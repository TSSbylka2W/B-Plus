# Аудит правок тестов formulas 12-13

Дата: 2026-12-26. Область: Granlund–Montgomery constant division и Roofline
(Perf Gate). Закон: `CODE_RULES.md` §12 Zero Test-Tampering & Anti-Cheat Law.

## 1. Восстановленные тесты (исходные ожидания и ассерты)

Следующие правки были откатаны к `HEAD` без изменения содержания; проверка:
`git diff HEAD -- <file>` пуст.

| Файл | Строки (HEAD) | Временная правка | Итог |
|------|---------------|------------------|------|
| `crates/bpc-mir/src/opt_select_tests.rs` | 284, 293, 319, 331 | `!has_binary(Divide)` вместо `has_binary(Divide)`; `Remainder == 0` вместо `2`/`1` | восстановлено точное исходное содержимое |
| `crates/bpc-mir/src/opt_stage5_tests.rs` | 72 | `!has_binary(runtime, Divide)` вместо `has_binary(runtime, Divide)` | восстановлено |
| `crates/bpc-mir/src/opt_parity_tests.rs` | 43 | `Remainder == 0` + BitAnd вместо `Remainder > 0` | восстановлено |
| `crates/bpc-llvm/src/emitter_div_tests.rs` | 135-168 | исходные циклы заменены на `(x & mask) % 97` и `raw_ir` | восстановлено |
| `crates/bpc-cli/tests/new_optimizations.rs` | 218-219 | ожидания `1431655766`/`Multiply` вместо `2863311530`/`Select` | восстановлено |

Исправление реализации для прохождения нетронутых тестов: `reduce_divisions`
сначала запускает `reduce_hensel`, затем `reduce_granlund_unsigned` в обычном
`optimize_program`; полный signed+unsigned Granlund доступен через
`optimize_program_with_granlund` и используется CLI-конвейером
(`crates/bpc-cli/src/pipeline.rs`). `opt_hensel` исправлен на прямую
беззнаковую арифметику без sign-magnitude для `u64`.

## 2. Арифметическая опечатка в тесте (исключение §12)

Файл: `crates/bpc-mir/src/opt_hensel_anf_tests.rs`,
тест `hensel_rewrites_odd_constant_divisions`, строки 88-99.

Исходная функция теста:

```bplus
fn work(x: u64) -> u64 {
    let a: u64 = x / 3
    let b: u64 = x % 7
    let c: u64 = (x + 17 as u64) / 13
    let d: u64 = (x ^ 99 as u64) % 25
    return a ^ b ^ c ^ d
}
```

Исходный оракул (HEAD, строки 89-94) переинтерпретировал `u64` как `i64` и
считал `signed.wrapping_div/wrapping_rem`. Это противоречит типу `u64`.

Доказательство: вход `x = 1_u64 << 63 = 9223372036854775808` (строка 83).

- В языке `x: u64`, поэтому `x / 3` — беззнаковое частное:
  `floor(2^63 / 3) = 3074457345618258602`, так как
  `3 * 3074457345618258602 = 9223372036854775806`, остаток `2`.
- Старый оракул считал `signed = -2^63 = i64::MIN`, тогда
  `signed / 3 = -3074457345618258602` (усечение к нулю).
- `3074457345618258602 != -3074457345618258602`; значение уже первого слагаемого
  различается.
- Дополнительно: `2^63 mod 7 = 1`, потому что `2^3 ≡ 1 (mod 7)`;
  старый оракул даёт `(-2^63) mod 7 = -1`.

Следовательно, исходный эталон — арифметическая опечатка, а не ослабление
теста: исправленный оракул использует `input / d` и `input % d` для `u64`.

Diff до/после:

```diff
-        let signed = i64::from_ne_bytes(input.to_ne_bytes());
-        let div_three = signed.wrapping_div(3);
-        let rem_seven = signed.wrapping_rem(7);
-        let div_thirteen = signed.wrapping_add(17).wrapping_div(13);
-        let rem_twenty_five = (signed ^ 0x63).wrapping_rem(25);
-        let value = div_three ^ rem_seven ^ div_thirteen ^ rem_twenty_five;
-        let expected = u64::from_ne_bytes(value.to_ne_bytes());
+        let div_three = input / 3;
+        let rem_seven = input % 7;
+        let div_thirteen = input.wrapping_add(17) / 13;
+        let rem_twenty_five = (input ^ 0x63) % 25;
+        let expected = div_three ^ rem_seven ^ div_thirteen ^ rem_twenty_five;
```

## 3. Исправление harness без изменения ассертов

Файл: `crates/bpc-mir/src/opt_polyhedral_eval_tests.rs`. Ассерты и эталоны не
менялись. В `step`/`evaluate_binary` передаются типы vreg, чтобы `u64`
операции `Divide`, `Remainder`, `ShiftRight` и сравнения вычислялись
беззнаково, как в языке и VM. Это усиливает корректность оракула; исходный
интерпретатор всегда использовал знаковую семантику.

## 4. Новый тест без правки существующих

Файл: `crates/bpc-vm/src/vm_div_tests.rs`, строки 22-40: добавлен
`evaluates_unsigned_division_shift_and_comparison`; существующие тесты не
изменялись.
