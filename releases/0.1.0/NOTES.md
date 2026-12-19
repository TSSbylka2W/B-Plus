# B+ 0.1.0 — заметки о релизе

- Дата: 2026-11-08
- Коммит: `f767a51`
- Архив: не сохранён

## Что изменилось

- Первый самодостаточный компилятор `bpc` для `.bplus`.
- Pipeline: парсер → sema → HIR → THIR → BIR → MIR → x64, с верификаторами
  на каждом слое и командой `bpc check`.
- Свой PE32+ writer для Windows и ELF64 writer для Linux; статические
  Linux-образы без `PT_INTERP`, `DT_NEEDED` и libc.
- Встроенные рантаймы: `minrt` (Windows) и `linuxrt` (raw syscall'и).
- PLAN: `state`, `on`, `always`, `entry`, `exit`, guards, тела переходов,
  `-> Self`, детерминированный `fire`.
- METAL: функции, массивы, структуры, enum, `let`/`let mut`, `match`.
- Строгий чекер: `human`/`agent`/`json`, `bpc fix`, baseline, `bpc explain`.
- `bpc doctor`, документация `docs/language` (RU + EN), `AGENTS/`.

Отчёт о тестах — [TEST-REPORT.md](TEST-REPORT.md).
