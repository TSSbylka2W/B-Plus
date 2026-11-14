# Тесты B+ 0.2.0

Логи прогона на момент релиза не сохранены.

Воспроизведение:

```powershell
git checkout 870c38b
powershell -ExecutionPolicy Bypass -File tools\bootstrap.ps1
powershell -ExecutionPolicy Bypass -File build.ps1 check
```

Ожидаемо: `bpc doctor` — все стадии PASS, E2E `17/17` на Windows и
`17/17` структурных проверок ELF.
