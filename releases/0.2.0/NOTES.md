# B+ 0.2.0 — заметки о релизе

- Дата: 2026-11-13
- Коммит: `870c38b`
- Архив: не сохранён

## Что изменилось

- Архитектура Frontend → HIR → THIR → BIR → MIR → Targets.
- Слои `compiler/frontend/`, `compiler/middle/bir/`, `compiler/backend/mir/`,
  `compiler/backend/targets/`.
- BIR Core (типизированные Module/Function/Block/Value/Instruction),
  оптимизатор с PassManager, анализ CFG и сборка CFG на лету.
- Модульный верификатор BIR (CFG, SSA, phi, функции, типы, память,
  инструкции) и структурированная диагностика.
- MIR Core, `CMP_FLAGS + SETCC`, 4-operand `IDiv`, `Ret` как union,
  `CondCode` для `FCmp`.
- Единый `.bplus` для PLAN и METAL; парсер стал syntax-only.
- Литералы структур, комментарии в теле функций.

Отчёт о тестах — [TEST-REPORT.md](TEST-REPORT.md).
