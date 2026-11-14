# B+ 0.2.2 — заметки о релизе

- Дата: 2026-11-13 (релизная подготовка — 2026-11-14)
- Коммит: `e95d803` (код) → `4be0891` (архивы и доки)
- Версия в `bpc --version`: `0.2.2`

## Что изменилось

- Раскладка стека: spill-слоты больше не перекрывают массивы `[N]i64`,
  корректная сортировка вставками на малых массивах.
- Регаллокатор переписан без splitting по vreg; loop-carried значения больше
  не рематериализуются как константы.
- Short-circuit для `&&` и `||`.
- Бенчмарки против Rust/C++: `benchmarks/` + `benchmarks/rust/`.
- Проверка границ массивов — один вызов `bpc_bounds_check` без разбиения CFG.

## Релизная подготовка

- `releases/0.2.2/` — архивы Windows x64 и Linux x64, `SHA256SUMS.txt`.
- `.gitlab-ci.yml` — verify-linux, verify-windows, package.
- `tools/bootstrap.ps1` — установка Zig 0.14.1, fallback на PyPI (sha256).
- `bpc cfg/dom/loops/ir/hlsl` на обычной программе теперь дают понятную
  ошибку вместо падения верификатора; добавлен `examples/gpu/blur.b+`.
- Документация синхронизирована с кодом (убраны `lld-link`, `BPC_USE_LLD`,
  `BPC_LLD`, `linker/windows.zig`), `AGENTS/STATUS.md` перекодирован из
  двойного UTF-8.

## Файлы

| Файл | Платформа | Размер |
|------|-----------|--------|
| `bpc-0.2.2-windows-x64.zip` | Windows x64 (PE) | ~2.8 MB |
| `bpc-0.2.2-linux-x64.zip` | Linux x64 (ELF) | ~3.0 MB |

Отчёт о прогоне тестов — [TEST-REPORT.md](TEST-REPORT.md).
