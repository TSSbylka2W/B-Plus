# Тесты B+ 0.1.0

Логи прогона на момент релиза не сохранены.

Воспроизведение:

```powershell
git checkout f767a51
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1
powershell -ExecutionPolicy Bypass -File build.ps1 check
```

По `AGENTS/STATUS.md` того периода: `zig build` и `zig build test` — успешно,
`bpc doctor` — PASS, E2E `17/17`, `hello`/`fib`/`fizzbuzz` дают ожидаемый вывод.
