# Roadmap: B+ → production

Цель: эргономика Python + производительность C, два поддомена (METAL/PLAN), готовность к презентации.

## Definition of done

- [ ] чистый `git clone` + `zig build` без ручных шагов;
- [ ] `zig build test` и E2E зелёные, CI блокирует регрессии;
- [ ] нет жёстко прописанных путей (линкер, SDK, тулчейн);
- [ ] версия зафиксирована (Zig 0.14.1), есть CHANGELOG и релизы;
- [ ] каждая конструкция из README работает или помечена WIP;
- [ ] спека языка, примеры, бенчмарки;
- [ ] `bpc doctor` проходит на чистой машине.

## Вехи

| Веха | Содержание | Статус |
|------|------------|--------|
| P0. Воспроизводимая сборка | `minrt.obj` из `minrt.c`, `BPC_LLD`/PATH вместо жёсткого пути, CI, `.gitignore` | ✅ |
| P1. Реальные тесты | unit в сборке, E2E на примерах, `examples/`, доки тестов | 🟡 |
| P2. METAL до уровня C | кодоген из типизированного AST, struct/указатели/массивы/касты | ⬜ |
| P3. PLAN-рантайм | event loop, guard'ы, переменные состояний, `Self`, `exit` | ⬜ |
| P4. Поставка | свой PE-writer вместо `lld-link`, дистрибутив, semver-релизы, бенчмарки | ⬜ |
| P5. Эргономика | `import`/модули, stdlib-lite, `bpc fmt`, диагностика | ⬜ |

## P1 — детали

- `examples/*.b+` и `tests/e2e/` добавлены;
- подтвердить baseline на реальном тулчейне и убрать `continue-on-error` в CI;
- вернуть полноценные `zig/tests/` (unit: cpu, backend analysis, mir fuzz) и шаги `test-cpu`, `test-backend`, `test-fuzz`.

## P2 — детали

- [x] переключить `.b+` на путь AST → HIR → THIR → BIR (сейчас текстовый lowering);
- [ ] удалить `bir_bplus_frontend` (остался fallback для `mir`/`bpl`);
- [ ] реализовать приоритеты/ассоциативность из AST, struct + member access, указатели, массивы, касты, короткое замыкание;
- [x] диагностика с кодами и позициями.

## P3 — детали

- [ ] убрать заглушку `__plan_event_dispatch` (`xor eax, eax; ret`);
- [ ] таблица переходов, guard-функции, переменные состояний между переходами, `Self`, `exit`, приоритеты `always`;
- [ ] stdin → события, тесты на детерминизм;
- [x] базовый entry-dispatch и E2E `lock.b+`.

## P4 — детали

- довести `object/pe/pe.zig` до полноценной линковки;
- убрать зависимость от LLVM;
- zip-дистрибутив: `bpc.exe` + `minrt.obj` + `examples/`, semver, CHANGELOG.
