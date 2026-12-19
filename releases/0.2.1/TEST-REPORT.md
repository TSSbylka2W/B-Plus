# Тесты B+ 0.2.1

Логи прогона на момент релиза не сохранены: архива и CI-отчёта нет.

Воспроизведение:

```powershell
git checkout bd89252
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1
powershell -ExecutionPolicy Bypass -File build.ps1 check
```

По `AGENTS/STATUS.md` того периода: `Strict 52/52`, E2E `17/17` (Windows)
и `17/17` (ELF-образы), `bpc doctor` — все стадии PASS.
