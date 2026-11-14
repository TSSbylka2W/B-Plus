# Текущее состояние проекта

Обновлено: 2026-11-14.

## Ветка и репозиторий

| Параметр | Значение |
|----------|----------|
| Репозиторий | GitLab `vibecodersru/B-Plus` (project id `88630394`) |
| Рабочая копия | `C:\Users\Local\Desktop\B-Plus` (или свежий `git clone`) |
| Рабочая ветка | `main` |
| Базовая точка | `main` @ `4be0891` (тегов нет: релизы живут в `releases/`) |
| `main` | зелёный `build.ps1 check` (53/53 strict, 17+17 E2E) |
| Локальный git | есть; пуш в оба GitLab-проекта |

## Релиз 0.2.2 (2026-11-14)

- `git clone` → `zig build` → `build.ps1 check` проходит на чистом клоне:
  doctor OK, Strict 53/53, E2E 17/17 (Windows) и 17/17 (ELF-образы).
- Релизные архивы лежат в репозитории: `releases/0.2.2/` —
  `bpc-0.2.2-windows-x64.zip` (~2.8 MB), `bpc-0.2.2-linux-x64.zip` (~3 MB)
  и `SHA256SUMS.txt`. Оба архива собраны `ReleaseSafe` из зелёного коммита.
  GitLab Release не создаётся: артефакты живут в `releases/`.
- История всех версий — `releases/HISTORY.md`; в каждой папке версии
  `NOTES.md` и `TEST-REPORT.md` (для 0.2.1/0.2.0/0.1.0 архивов нет).
- `tools/bootstrap.ps1` умеет ставить Zig с PyPI-зеркала (`-Source pypi`,
  проверка sha256), если `ziglang.org` недоступен.
- `.gitlab-ci.yml`: verify-linux / verify-windows / package-linux /
  package-windows / toolchain-zig (вручную). Джобы `release` нет — релиз
  собирается в `releases/`.
  Ограничение: запуск CI требует подтверждения личности аккаунта GitLab
  (`Identity verification is required in order to run CI jobs`).
- Документация приведена в соответствие с кодом: убраны упоминания
  `lld-link`, `BPC_USE_LLD`, `BPC_LLD`, `linker/windows.zig`.

## Что уже работает

### Компилятор

- `zig build` — успешно.
- `zig build test` — успешно (exit 0).
- `bpc doctor` — все стадии PASS, линкер нативный.
- `bpc run examples\hello.b+` → `Hello, B+`.
- `bpc run examples\fib.b+` → `55`.
- `bpc run examples\fizzbuzz.b+` → корректный FizzBuzz 1..15.

### Windows (PE)

- Свой COFF → PE32+ линкер (`linker/native.zig`).
- Импорт только `kernel32.dll` через IAT.
- Фиксированная база `0x140000000`, ASLR off.
- Внешний `lld-link` и переменная `BPC_USE_LLD` удалены.
- Рантайм `minrt.c` встроен в `bpc`.
- E2E: **17 passed, 0 failed**.

### Linux (ELF)

- Свой ELF64 `ET_REL` эмиттер (`backend/object/elf/elf.zig`).
- Свой ELF64 `ET_REL → ET_EXEC` линкер (`linker/elf_native.zig`).
- Рантайм `linuxrt.zig` на raw syscall'ах, встроен в `bpc`.
- Статический образ: без `PT_INTERP`, без `DT_NEEDED`, без libc.
- `bpc run <file> --target linux` собирает образ.
- `bpc` собирается и для Linux (`zig build -Dtarget=x86_64-linux-gnu`).
- E2E образов: **17 passed, 0 failed** (структурная проверка на Windows).
- CI-job `linux` собирает компилятор, запускает unit-тесты, `doctor`,
  strict и E2E нативно. В этой локальной среде WSL нет, поэтому Linux-бинарь
  здесь только кросс-собран, а не запущен.

### Документация

- `AGENTS/` — 16 файлов, полное описание проекта.
- `docs/README.md` — индекс документации со ссылками на все документы.
- `docs/LANGUAGE.md`, `docs/ROADMAP.md`.
- `docs/language/` — справочник языка из 12 тем (RU) и `docs/language/en/`
  (EN-зеркало): PLAN, переменные, типы, операторы, управляющие конструкции,
  функции, массивы, структуры/enum, комментарии, диагностика,
  METAL.
- `tests/README.md`, `examples/README.md`.

## Цикл 2026-11-13: литералы структур и комментарии

1. Литералы структур в `var`/`let`: `var p = Point { x: 10, y: 20 }`
   десугаризуются в присваивания полей; поля можно перечислять в любом
   порядке, пропущенные заполняются нулями, тип выводится из литерала.
2. `validateVarRefs` больше не считает имена полей struct-литерала
   переменными, но по-прежнему проверяет выражения значений.
3. `extractVarType` в HIR и sema игнорирует `:` внутри `{}`/`[]`/`()` и
   после `=`, поэтому аннотация типа корректно отделяется от литерала.
4. Бинарные выражения с полями (`p.x + p.y`) получают тип из уже
   сгенерированного BIR-значения, если THIR-тип не выведен.
5. Комментарии `//` и `--` работают в любой строке тела функции, включая
   строчные; строковые литералы не затрагиваются.
6. Добавлен `examples/struct_literals.b+` и E2E-кейс `struct_literals`;
   `build.ps1 check` — `ALL CHECKS PASSED`, Strict 53/53, E2E 17/17.
7. Версия компилятора поднята до `0.2.2`.

## Цикл 2026-11-13: проверка границ массивов

1. Каждый доступ к массиву фиксированной длины `[N]T` проходит проверку
   `0 <= i < N`; при выходе за границы программа печатает
   `panic: index out of bounds` и завершается с кодом `134`.
2. Проверка реализована одним вызовом рантайма `bpc_bounds_check(i, N)`
   из `lowerPlace` (проекция `.index` с типом-массивом), без расщепления
   базовых блоков — это сохраняет корректность SSA/доминаторов.
3. `bpc_bounds_check` добавлен в `minrt.c` и `linuxrt.zig`; встроенные
   `minrt.obj`/`linuxrt.obj` перегенерированы.
4. Исправлен кодоген `unreachable_op`: `selectTrap` теперь эмитит `UD2`
   без операндов (раньше x64-верификатор падал с `ExtraOperands`).
5. Добавлен `examples/bounds.b+` и E2E-кейс `bounds`; `build.ps1 check` —
   `ALL CHECKS PASSED`, Strict 51/51, E2E 16/16 на Windows и Linux-образах.

## Цикл 2026-11-08: поставка и переносимость

1. Добавлена версия `0.1.0` (`compiler/version.zig`), команды
   `bpc --version` / `-v` и `bpc --help` / `-h` с кодом возврата 0.
   Неизвестная команда завершается с кодом 2 и подсказкой.
2. Удалён внешний линкер `lld-link`: `linker/windows.zig`, `BPC_USE_LLD`
   и `BPC_LLD` больше не существуют. Windows всегда собирается своим
   COFF → PE writer.
3. `test_runner` переведён на `std.DynLib`; `bpc` теперь компилируется
   под Linux. Проверено кросс-сборкой `x86_64-linux-gnu`.
4. `tests/e2e/run.ps1` определяет хост (`Windows`/`Linux`) и умеет
   проверять как ELF64, так и PE32+ образы при кросс-сборке.
5. `build.ps1` работает на Windows и Linux, добавлены задачи `release`
   (ReleaseSafe) и `package`.
6. `tools/package.ps1` собирает `dist/bpc-<version>-<platform>-x64.zip`
   с бинарником, примерами, `docs/`, `AGENTS/`, `README`, `LICENSE` и
   `CHANGELOG`.
7. CI переписан: Windows-job прогоняет `build.ps1 check`; Linux-job
   собирает компилятор, гоняет unit-тесты, `doctor`, strict, нативный
   Linux E2E и кросс-проверку Windows-образов. `continue-on-error` убран.
8. Добавлен `CHANGELOG.md` (Keep a Changelog, semver).
9. Из `zig/src`, `zig/tests` и `zig/build.zig` удалены все комментарии;
   `zig fmt` применён ко всему дереву. Остались только строковые литералы,
   где `//` является данными.
10. Удалены сгенерированные артефакты из корня и `examples/`; `dist/`
    добавлен в `.gitignore`.

## Цикл 2026-11-08: чистка и инфраструктура

1. Удалён `bpc build` и весь UE5/TSS C++-генератор из
   `backend/mir/pipeline_gen.zig`; остался только разбор описания pipeline.
2. `bpc hlsl` / `ir` / `cfg` / `dom` / `loops` больше не запускают
   оптимизатор и не падают: BIR проверяется верификатором и выводится сразу
   после lowering. `bpc dom` печатает дерево доминирования, а не CFG.
3. Исправлены два бага BIR:
   - `texture_store` регистрирует use-связи через `addInst`;
   - `replaceAllUses` в `cfgsimplify` не падает на `NO_VALUE`.
4. Удалён бинарный мусор из `examples/`; `.gitignore` и `tools/sync.ps1`
   исключают `examples/hello` и `.bpc_*`.
5. Документация разложена по индексам: `docs/README.md` + `AGENTS/README.md`,
   ссылки добавлены в корневой `README.md`.
6. `build.ps1 check` — `ALL CHECKS PASSED`, Strict 43/43, E2E 8/8 на Windows и
   Linux-образах.
7. Исправлено составное присваивание `+=`, `-=`, `*=`, `/=`, `%=`: раньше
   `i += 1` молча не менял значение, теперь раскрывается в `i = i + op`.
8. Реализован `for x in a..b`: переменная цикла объявляется в sema и HIR,
   верхняя граница не включается.
9. Строковые литералы разворачивают escape-последовательности `\n`, `\r`,
   `\t`, `\\`, `\"`; раньше печатались буквальные `\n`.
10. Корневой `README.md` сокращён с 1902 до ~1130 строк: разделы 3–5 заменены
    таблицей ссылок на `docs/language/`, примеры переписаны на проверенные
    конструкции.

## Цикл 2026-11-08: массивы end-to-end

1. Массивы фиксированной длины `[N]T` доведены до рабочего состояния:
   - разбор `[N]T` в аннотации переменной и вывод типа из литерала;
   - литерал массива в `var` разворачивается в присваивания элементов;
   - чтение `xs[i]` и запись `xs[i] = v` через `Place.Projection.index`;
   - отсутствие инициализатора даёт заполнение нулями;
   - адресация элемента считается через `ptr_offset` с масштабом по
     `sizeOf(elem)`.
2. `AssignStmt` в THIR получил поле `projections`; `lowerAssign` строит
   `Place` из пути и индексов.
3. Верификатор BIR научился трактовать `alloca` как указатель на свой тип
   (`pointeeOfValue`) — иначе проверки `load`/`store` давали ложные ошибки.
4. Исправлен тип слота состояния PLAN: `alloca` создавался с указателем
   вместо `i32`, из-за чего падала проверка типов.
5. Strict-анализатор считает объявление `var x: [N]T` инициализированным,
   потому что компилятор сам заполняет массив нулями.
6. Добавлен `examples/arrays.b+` и E2E-кейс `arrays`.
7. `build.ps1 check` — `ALL CHECKS PASSED`, Strict 44/44, E2E 9/9 на
   Windows и Linux-образах.

## Цикл 2026-11-08: let, enum, struct, match

1. `let` и `let mut` работают end-to-end: неизменяемость проверяет strict
   (`E0306`), `let mut` разрешает присваивание.
2. Варианты enum стали целочисленными константами: `Color.Red` → `0`,
   `Color.Green` → `1` и т. д.; enum-тип отображается на `i64`.
3. Поля структур работают для полей `i64`: структура размещается как
   массив 8-байтовых слотов, `p.x` разворачивается в `p[<index>]`,
   запись `p.x = v` использует тот же путь.
4. `match` разворачивается в цепочку `if`/`else if` по временной
   переменной; поддержаны целые шаблоны, варианты enum и `_`/`else`.
5. Sema: `let`/`let mut` в объявлениях и проверках типов, возвраты внутри
   веток `match` учитываются при проверке возвращаемого типа, тела веток
   валидируются отдельно от шаблонов.
6. Добавлен `examples/types_lite.b+` и E2E-кейс `types_lite`.
7. `build.ps1 check` — `ALL CHECKS PASSED`, Strict 45/45, E2E 10/10 на
   Windows и Linux-образах.

## Предыдущий цикл: P0–P2

1. Исправлен PE-линкер:
   - addend релокаций;
   - aux-индексы символов;
   - терминаторы `ILT`/`IAT`;
   - запись заголовков секций.
2. Исправлен `UndefinedVReg` для рекурсивных функций:
   - pre-pass `func_return_types` до понижения тел;
   - покрыты рекурсия, forward-вызовы, state-machine builders.
3. Добавлены встроенные функции в sema:
   - `print_i64`, `print_f64`, `print_str`, `read_i64`;
   - `bplus_exit`, `bplus_malloc`, `bplus_free`;
   - `bpc_read_line`, `bpc_str_equal`.
4. Убраны отладочные логи (`liveness.zig`, `mir/passes/verify.zig`).
5. Написан Linux-рантайм и ELF-линкер.
6. Исправлены три реальных бага ELF:
   - `sh_info` у `.symtab` — не индекс секции;
   - индекс символа в релокации — `idx + 1`;
   - размер выходного буфера эмиттера.
7. Добавлен `--target windows|linux` и выбор линкера/рантайма.
8. `tools/` пополнен дампами ELF и проверкой зависимостей.
9. `bpc doctor` больше не пишет про `lld-link`.
10. Убран отладочный вывод из `diag_test.zig`.

## Известные проблемы

| Проблема | Влияние | План |
|----------|---------|------|
| Linux-бинарь не запускался локально (нет WSL) | среднее | CI-job `linux` |
| PLAN-диспетчер не полноценный | высокое | закрыто: P3 (event loop, guard-цепочки, `always`, stdin) |
| Нет отладочной информации (PDB/DWARF) | низкое | позже |
| `.eh_frame` игнорируется | низкое | осознанно |
| Нет потоков/TLS | среднее | позже |

## Проверка «здесь и сейчас»

```powershell
cd C:\B-Plus
powershell -ExecutionPolicy Bypass -File build.ps1 check
```

Ожидается:

```
Runtime      PASS
Linker       PASS (native COFF to PE writer, ELF64 writer)
Parser       PASS
HIR          PASS
THIR         PASS
BIR          PASS
MIR          PASS
x64          PASS
Compiler stability: OK
[ OK ] hello
[ OK ] fib
[ OK ] fizzbuzz
[ OK ] lock
[ OK ] counter
[ OK ] guard
[ OK ] body
[ OK ] basics
[ OK ] arrays
[ OK ] types_lite
10 passed, 0 failed
[ OK ] hello (linux image verified)
[ OK ] fib (linux image verified)
[ OK ] fizzbuzz (linux image verified)
[ OK ] lock (linux image verified)
[ OK ] counter (linux image verified)
[ OK ] guard (linux image verified)
[ OK ] body (linux image verified)
[ OK ] basics (linux image verified)
[ OK ] arrays (linux image verified)
[ OK ] types_lite (linux image verified)
10 passed, 0 failed
ALL CHECKS PASSED
```

## Дорожная карта

### P0 — автономная сборка (закрыт)

- [x] встроенный рантайм;
- [x] свой PE-линкер;
- [x] свой ELF-линкер;
- [x] `bpc doctor`;
- [x] E2E Windows;
- [x] E2E Linux-образов.

### P1 — надёжность (закрыт)

- [x] unit-тесты;
- [x] исправление рекурсии;
- [x] встроенные функции;
- [x] дампы IR;
- [x] документация для агентов.

### P2 — единый пайплайн (закрыт)

- [x] перевести `.b+` на `runFullVerifiedPipeline` (`run`, `dll`);
- [x] покрыть HIR/THIR/BIR/MIR/x64 верификаторами;
- [x] сохранить зелёный E2E на обеих платформах;
- [x] удалить текстовый `bir_bplus_frontend`: `.b+` компилируется только через
  `runFullVerifiedPipeline`, ошибки пайплайна завершают компиляцию, а не
  переключаются на legacy-путь.

### P3 — PLAN (закрыт)

- [x] базовый entry-dispatch через verified pipeline (`lock.b+` → `locked`);
- [x] E2E для PLAN entry;
- [x] диспетчеризация переходов по `fire`-событиям: `plan_to_bir` резолвит
  переход во время компиляции и генерирует вызовы `entry`/`exit`-хуков;
- [x] `exit` вызывается перед сменой состояния, `entry` — после;
- [x] переходы и жизненный цикл (`locked` → `unlock` → `opened` → `closing`
  → `locked`);
- [x] E2E для переходов PLAN (`tests/e2e/expected/lock.txt`);
- [x] цель `-> Self`: переход остаётся в текущем состоянии без повторного
  вызова `exit`/`entry` (`examples/plan/counter.b+`);
- [x] guard-функции `[expr]`: `__plan_guard_<state>_<n>` возвращает `bool`,
  `main` ветвится через `cond_br` и не меняет состояние при `false`
  (`examples/plan/guard.b+`);
- [x] динамическая диспетчеризация по состоянию: слот состояния в `main`,
  сравнение и переход к обработчику нужного состояния на каждый `fire`;
- [x] тело перехода `-> Target { ... }` и `-> Self { ... }`:
  `__plan_transition_<state>_<n>` вызывается между `exit` и `entry`
  (`examples/plan/body.b+`);
- [x] переменные состояний между переходами: слоты `*T` в `main`, передаются
  в `entry`/`exit`/guard/transition-хуки (`examples/plan/statevar.b+`);
- [x] stdin → события: `fire stdin` читает строки через `bpc_read_line` и
  сопоставляет их с известными событиями (`examples/plan/stdin_events.b+`);
- [x] `always` на рантайм-уровне: проверяется сразу после `entry` и после
  каждого перехода, цепочки с guard'ами, циклы через обратное ребро
  (`examples/plan/always.b+`);
- [x] `entry main` вместе с PLAN: тело пользовательского `main` вызывается
  перед запуском машины (`examples/plan/prelude.b+`);
- [x] порядок обработчиков события: несколько `on` с guard пробуются в
  порядке объявления, первый прошедший выигрывает
  (`examples/plan/guards_chain.b+`);
- [x] удалена заглушка `__plan_event_dispatch` (`xor eax, eax; ret`):
  legacy-диспетчер читает числовой id события через `read_i64`.

### P4 — производительность

- [ ] SSA-оптимизации;
- [ ] инлайнинг;
- [ ] циклы: LICM, unroll;
- [ ] сравнение с C по бенчмаркам.

## Definition of done для продакшена

- [x] `git clone` + `zig build` работают без ручных шагов.
- [x] `build.ps1 check` зелёный на Windows; Linux-job в CI.
- [x] E2E покрывает METAL и PLAN.
- [x] Нет внешних зависимостей при компиляции `.b+`.
- [x] Документация в `AGENTS/` и `docs/` актуальна.
- [x] `bpc doctor` зелёный.
- [x] Нет комментариев в коде (кроме строковых литералов с `//`).
- [x] Версия `0.1.0`, `CHANGELOG.md`, `bpc --version`.
- [x] Дистрибутив собирается `build.ps1 package`.
- [ ] CI подтверждён на удалённом runner (нужен push).
- [ ] Спека языка, бенчмарки и сравнение с C (P4).

## Строгий слой (2026-11-07)

- `zig/src/compiler/frontend/strict.zig` — строгий чекер и рендеры
  `human`, `agent`, `json`.
- Коды: `E0101`, `E0102`, `E0103`, `E0105`, `E0106`, `E0107`, `E0108`,
  `E0203`, `E0205`, `E0207`, `E0208`, `E0209`, `E0211`, `E0306`, `E0309`,
  `E0311`, `E0312`, `E0403`.
- Анализ: токенизатор с номерами строк, области видимости, параметры,
  `let`/`var`, циклы, вызовы, поток управления.
- Машинные фиксы: `E0306` вставляет `mut `, `E0312` удаляет `mut `;
  `fixes[].safety` = `safe`.
- `bpc fix` применяет safe-фиксы, перепроверяет файл, печатает остаток;
  `--dry-run`, `--include-suggested`, `--format=agent`.
- Baseline: `--save-baseline` и `--baseline`; fingerprint — 16 hex от
  `id|file|message`, устойчив к сдвигу строк.
- `bpc strict`, `bpc fix`, `bpc explain`, `bpc schema` подключены к CLI.
- Unit-тесты: `zig/src/compiler/frontend/strict_test.zig`, входят в `zig build test`.
- `bpc check --format=agent|json` выдаёт структурированный поток.
- Абсолютные пути в диагностике заменяются путями относительно рабочего каталога.
- Проверено на `zig/tests/{programs,regressions,semantic,runtime,safety}`:
  ложных срабатываний нет; `zig build test` и `build.ps1 check` зелёные.

## Единый пайплайн (2026-11-07)

- `bpc run` и `bpc dll` для `.b+` запускают `runFullVerifiedPipeline`:
  HIR → THIR → BIR → MIR → x64; других путей для `.b+` нет.
- Текстовый `bir_bplus_frontend` удалён; `bpc mir` / `bpc bpl` тоже работают
  через верифицированный пайплайн.
- PLAN entry-dispatch проходит через `plan_to_bir` в общем пайплайне:
  `examples/plan/lock.b+` печатает `locked` на Windows и в ELF-образе.
- PLAN-переходы резолвятся по `fire`-событиям в `plan_to_bir`: для каждого
  перехода генерируются вызовы `exit`-хука текущего состояния и `entry`-хука
  целевого; `lock.b+` проходит полный цикл
  `locked → unlock → opened → closing → locked`.
- Цель `-> Self` не вызывает `exit`/`entry` и остаётся в текущем состоянии
  (`counter.b+`).
- Guard'ы `[expr]` компилируются в функции `__plan_guard_<state>_<n>`; `main`
  хранит текущее состояние в стековом слоте и на каждый `fire` выбирает
  обработчик по состоянию, поэтому при `false` состояние не меняется
  (`guard.b+`).
- Тела переходов `-> Target { ... }` и `-> Self { ... }` компилируются в
  функции `__plan_transition_<state>_<n>` и вызываются между `exit` и `entry`
  (`body.b+`).
- E2E расширен до 8 кейсов (`hello`, `fib`, `fizzbuzz`, `lock`, `counter`,
  `guard`, `body`, `basics`); `build.ps1 check` — `ALL CHECKS PASSED`.
- Исправлена типизация `alloca` в THIR→BIR: тип alloca — тип значения, а не
  указателя; `mem2reg` больше не создаёт phi несовпадающего типа.
- Завершение THIR-блоков идемпотентно (`current_block_finished`), ветки
  `if/else` закрывают фактический текущий блок, а не исходный.
- Верифицированный пайплайн разрушает MIR SSA (`destroySSA`) перед x64:
  phi больше не теряются при переходе MIR→machine.
- Верификатор machine IR учитывает `idiv.remainder` как определение vreg.
- Приоритет бинарных операторов в HIR исправлен (`||` → `&&` → сравнения →
  `+/-` → `*/%`), поэтому `i % 15 == 0` разбирается как `(i % 15) == 0`.
- Fallback на текстовый `bir_bplus_frontend` удалён вместе с самим
  frontend'ом: сбой верифицированного пайплайна — это ошибка компиляции.

## Два GitLab-проекта

- A: `vibecodersru/B-Plus` (id `88630394`);
- B: `bylka2W/b-plus` (id `84733338`).
- `push.ps1` отправляет рабочее дерево в оба проекта и проверяет совпадение деревьев.
- 228 уникальных файлов из проекта B (тесты и старые исходники) влиты в локальное дерево.
- `tools\clone.ps1` клонирует любой проект, `tools\bootstrap.ps1` ставит Zig.
- Portable Git скачать не удалось: GitHub-зеркало обрывает соединение. Поэтому
  синхронизация работает через GitLab API; `tools\git-setup.ps1` готов для случая,
  когда git появится в системе.

