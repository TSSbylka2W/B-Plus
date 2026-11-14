# Платформы: Windows и Linux одновременно

B+ компилирует **один и тот же файл** `.b+` в две разные платформы.
В исходнике нет `#ifdef`, нет условной компиляции и нет «windows-версии» кода.
Различия спрятаны в компиляторе: выбираются эмиттер объекта, линкер и рантайм.

## Как выбрать платформу

```powershell
bpc run examples\hello.b+                    # платформа хоста
bpc run examples\hello.b+ --target windows   # PE32+ .exe
bpc run examples\hello.b+ --target linux     # ELF64 без расширения
bpc run examples\hello.b+ --target linux -o hello-linux
```

- По умолчанию берётся платформа, на которой собран `bpc`.
- `--target windows` понимает также `win`.
- Готовый файл можно скомпилировать на другой платформе; запустить — только
  на целевой.

## Сравнение платформ

| Свойство | Windows | Linux |
|----------|---------|-------|
| Формат объекта | COFF (`.obj`) | ELF64 `ET_REL` (`.o`) |
| Эмиттер | `backend/object/coff/coff.zig` | `backend/object/elf/elf.zig` |
| Линкер | `linker/native.zig` | `linker/elf_native.zig` |
| Рантайм | `runtime/minrt.c` → `minrt.obj` | `runtime/linuxrt.zig` → `linuxrt.obj` |
| Формат результата | PE32+ `.exe` / `.dll` | статический ELF64 `ET_EXEC` |
| Точка входа линкера | `bplus_start` | `bplus_start` |
| База образа | `0x140000000`, ASLR off | `0x400000`, `ET_EXEC` |
| ABI вызовов | Win64 | Win64 (тот же backend) |
| Ввод-вывод | `kernel32.dll` через IAT | raw syscall'ы |
| libc / CRT | нет | нет |
| Динамический линкер | нет | нет (`PT_INTERP` отсутствует) |
| Расширение файла | `.exe` | нет (по соглашению) |

## Windows: PE32+

### Цепочка

```
.b+ → AST → BIR → MIR → x64 → COFF .obj
                                   +
                            minrt.obj (встроен)
                                   ↓
                         linker/native.zig
                                   ↓
                             hello.exe
```

### Что делает линкер

1. Парсит COFF: заголовки, секции `.text/.rdata/.data/.bss`, таблицу символов,
   релокации.
2. Склеивает секции по типам, выравнивает.
3. Строит `ILT` (Import Lookup Table) и `IAT` (Import Address Table) для
   `kernel32.dll`.
4. Для каждого импортируемого вызова создаёт thunk `jmp [rip+slot]`.
5. Применяет релокации (`ADDR64`, `ADDR32`, `ADDR32NB`, `REL32*`, `SECTION`,
   `SECREL`).
6. Пишет PE32+:
   - `DOS`-заголовок и `PE\0\0`;
   - `COFF`-заголовок, `Optional Header` (PE32+);
   - секции `.text`, `.rdata`, `.data`;
   - каталоги импорта и базовых релокаций (последний пустой);
   - фиксированную базу `0x140000000`, `DYNAMIC_BASE` выключен.

### Импортируемые функции

`kernel32.dll`:

- `GetStdHandle`
- `WriteFile`
- `ReadFile`
- `ExitProcess`
- `GetEnvironmentVariableA`
- `GetConsoleMode`

Других импортов быть не должно. Проверка:
`tools/check_dependencies.ps1 -Path hello.exe`.

### Режим DLL

```powershell
bpc dll examples\hello.b+ -o hello.dll -exports bplus_start
```

- `is_dll = true`, `IMAGE_FILE_DLL` в характеристиках.
- `-exports name1,name2` добавляет экспорты.
- Точка входа всё равно `bplus_start` (DLL может её не использовать).

### Поведение `bpc run` на Windows

Собранный `.exe` запускается как дочерний процесс. Чтобы программа не ждала
нажатия клавиши в интерактивной консоли, рантайм проверяет переменную
окружения `BPC_RUN`: если она выставлена, пауза не делается. `bpc run`
выставляет её автоматически.

## Linux: ELF64 ET_EXEC

### Цепочка

```
.b+ → AST → BIR → MIR → x64 → ELF64 ET_REL .o
                                    +
                            linuxrt.obj (встроен)
                                    ↓
                        linker/elf_native.zig
                                    ↓
                              статический ELF
```

### Что делает линкер

1. Парсит `ET_REL`: `e_shoff`, секции, `.symtab`, `.strtab`, `.rela.*`.
2. Классифицирует секции:
   - `SHF_EXECINSTR` → `.text`;
   - `SHF_ALLOC` без записи → `.rodata`;
   - `SHF_ALLOC` с записью → `.data`;
   - `SHT_NOBITS` → `.bss`;
   - `.eh_frame`, `.note*`, `.comment` → пропуск.
3. Раскладывает секции по двум сегментам:
   - `PT_LOAD` #1: `R+X`, текст и rodata;
   - `PT_LOAD` #2: `R+W`, data + GOT + bss (если есть).
4. Строит собственную GOT для `GOTPCREL`-релокаций.
5. Резолвит символы: глобальные/слабые из всех объектов.
6. Применяет релокации:
   - `R_X86_64_64`
   - `R_X86_64_PC32`
   - `R_X86_64_PLT32`
   - `R_X86_64_32`, `R_X86_64_32S`
   - `R_X86_64_PC64`
   - `R_X86_64_GOTPCREL`, `GOTPCRELX`, `REX_GOTPCRELX`
7. Пишет `ET_EXEC`, `e_entry = bplus_start`.

### Соглашение вызовов

x64-backend B+ всегда использует **Win64 ABI**, независимо от целевой ОС:

- целые/указатели: `rcx`, `rdx`, `r8`, `r9`;
- `float`/`double`: `xmm0`–`xmm3`;
- shadow space 32 байта;
- возврат в `rax` / `xmm0`.

Поэтому Linux-рантайм объявляет все экспортируемые функции как
`callconv(.Win64)`. Это не ошибка и не временный костыль: так один backend
обслуживает обе платформы.

### Syscall'ы Linux-рантайма

| Номер | Имя | Назначение |
|-------|-----|------------|
| 0 | `read` | stdin |
| 1 | `write` | stdout |
| 9 | `mmap` | `bplus_malloc` |
| 60 | `exit` | завершение |

Syscall выполняется инструкцией `syscall` из inline-asm. Номера аргументов:
`rax` — номер, `rdi`, `rsi`, `rdx`, `r10`, `r8`, `r9` — аргументы.
Регистры `rcx` и `r11` затираются ядром, это учтено в clobber-списке.

### Статичность

У ELF-файла:

- нет `PT_INTERP`;
- нет `PT_DYNAMIC`;
- нет `DT_NEEDED`;
- нет символа `_start` от libc;
- нет зависимостей от `/lib64/ld-linux-x86-64.so.2`.

Ядро само отображает `PT_LOAD`-сегменты и прыгает на `e_entry`.

## Как проверять обе платформы

### Windows-хост

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1 check
```

Внутри:

1. `zig build`
2. `zig build test`
3. `bpc doctor`
4. E2E Windows — реальный запуск и сравнение вывода;
5. E2E Linux — сборка образа и структурная проверка ELF:
   магия, `ELF64`, `ET_EXEC`, `x86_64`, `e_entry` внутри `PT_LOAD`.

Linux-образ на Windows не запускается (нет ядра Linux), поэтому проверяется
структурно. Это честная проверка линковки: если релокация или символ
не разрешились, образ не соберётся.

### Linux-хост

```bash
cd /path/to/B-Plus/zig
../.toolchain/zig/zig build
../.toolchain/zig/zig build test
./zig-out/bin/bpc run ../examples/hello.b+ --target linux
```

`build.ps1` требует PowerShell; на Linux используйте `pwsh` либо прямые
команды `zig`. E2E-раннер также можно запустить через `pwsh`:

```bash
pwsh -File tests/e2e/run.ps1 -Target linux
```

## Рантайм-функции (одинаковые на обеих платформах)

| Функция | Windows | Linux |
|---------|---------|-------|
| `print_i64(i64)` | `WriteFile` | `write` + свой `itoa` |
| `print_f64(f64)` | `WriteFile` | `write` + свой формат |
| `print_str(ptr)` | `WriteFile` | `write` |
| `read_i64() -> i64` | `ReadFile` | `read` |
| `bpc_read_line(buf, size)` | `ReadFile` | `read` |
| `bpc_str_equal(a, b)` | своя реализация | своя реализация |
| `bplus_malloc(size)` | `VirtualAlloc` | `mmap` |
| `bplus_free(ptr)` | `VirtualFree` | no-op |
| `bplus_exit(code)` | `ExitProcess` | `exit` |
| `bplus_start()` | `main` + `ExitProcess` | `main` + `exit` |

## Ограничения текущей версии

- Linux-образ **статический**: плагины, `.so`, `dlopen` невозможны.
- Нет потоков и TLS на обеих платформах.
- Нет обработки исключений и раскрутки стека (`.eh_frame` игнорируется).
- Нет динамической памяти с `free` на Linux (страницы не возвращаются).
- Windows PE не relocatable: база фиксирована, ASLR выключен.
- Нет отладочной информации в Linux-образе (Windows PE тоже без PDB).
- Нет поддержки ARM, RISC-V и 32-битных платформ.

## Что нельзя делать

- Добавлять `--target` значения кроме `windows`/`linux` без backend'а.
- Тянуть libc в Linux-рантайм.
- Использовать SysV ABI в Linux-рантайме: backend вызывает по Win64.
- Делать Linux-образ динамическим.
- Импортировать на Windows что-то кроме `kernel32.dll`.
- Считать, что «на Linux сработает как на Windows»: проверяйте ELF отдельно.

## Диагностика

| Симптом | Причина | Что делать |
|---------|---------|------------|
| `MissingEntry` | в объектах нет `bplus_start` | проверить `linuxrt.obj`, `dump_exe_elf.ps1` |
| `UnresolvedSymbol` | символ не найден в globals | проверить имя, `.symtab`, `isBuiltin` |
| `UnsupportedRelocation` | новая релокация от рантайма | добавить её в `elf_native.zig` |
| `cannot run linux binary on this host` | кросс-запуск | это норма; проверьте образ |
| Windows `.exe` не стартует | битый IAT/ILT | проверить терминаторы и thunk'и |
