# Тесты B+ 0.2.2

- Дата прогона: 2026-11-14
- Коммит: `main`, код `9a3d074`; архивы `releases/0.2.2/` пересобраны после него
- Окружение: Windows, Zig 0.14.1 (`.toolchain/zig`), PowerShell 5.1
- Команда: `powershell -ExecutionPolicy Bypass -File build.ps1 check`

## Результат

```text
B+ Compiler Health Check
-------------------------
Runtime      PASS
Linker       PASS (native COFF to PE writer, ELF64 writer)
Parser       PASS
HIR          PASS
THIR         PASS
BIR          PASS
MIR          PASS
x64          PASS
Compiler stability: OK
Strict       53/53 clean
Verified     all examples pass HIR/THIR/BIR/MIR/x64
```

- E2E Windows (PE, реальный запуск): **17 passed, 0 failed**
  (`hello`, `fib`, `fizzbuzz`, `lock`, `counter`, `guard`, `body`, `statevar`,
  `stdin_events`, `always`, `prelude`, `guards_chain`, `basics`, `arrays`,
  `bounds`, `types_lite`, `struct_literals`).
- E2E ELF-образы (структурная проверка на Windows): **17 passed, 0 failed**.
- `ALL CHECKS PASSED`.

## Проверка архива

`bpc-0.2.2-windows-x64.zip` распакован в чистую папку:

```text
bpc.exe --version   -> bpc 0.2.2
bpc.exe doctor      -> Compiler stability: OK
bpc.exe run examples\hello.bplus     -> Hello, B+
bpc.exe run examples\fib.bplus       -> 55
bpc.exe run examples\fizzbuzz.bplus  -> 1 2 Fizz ...
```

Linux-архив собран кросс-компиляцией (`x86_64-linux-gnu`) на этой машине;
запуск `bin/bpc doctor` требует Linux-хоста и здесь не выполнялся.

## Контрольные суммы

SHA-256 архивов лежат рядом с ними, в `releases/0.2.2/SHA256SUMS.txt`.
Проверка на Windows:

```powershell
Get-FileHash releases\0.2.2\bpc-0.2.2-windows-x64.zip -Algorithm SHA256
```

Скачанный из GitLab архив (`/-/raw/main/releases/0.2.2/...`) сверяется с
локальным хешем один в один.
