# Команды: сборка, тесты, запуск, отладка

Рабочий каталог — `C:\B-Plus`. Компилятор — Rust-workspace в `crates/`;
сборка и проверки — через Cargo. На Linux используется `cargo` без
Windows-суффикса, бинарник — `./target/debug/bpc`.

## 1. Шпаргалка

| Задача | Команда |
|--------|---------|
| Собрать `bpc` (debug) | `cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli` |
| Собрать `bpc` (release) | `cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release` |
| Unit-тесты + уроки | `cargo +stable-x86_64-pc-windows-gnu test --workspace` |
| Форматирование | `cargo +stable-x86_64-pc-windows-gnu fmt --all` |
| Проверка формата | `cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check` |
| Clippy | `cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings` |
| E2E (Windows) | `powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe` |
| E2E (Linux-цель) | `powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe` |
| Запустить пример | `.\target\debug\bpc.exe run examples\hello.bplus` |
| Собрать без запуска | `.\target\debug\bpc.exe build examples\hello.bplus --release -o hello.exe` |
| Проверить без кодогена | `.\target\debug\bpc.exe check examples\stage9_unified.bplus` |
| Самодиагностика | `.\target\debug\bpc.exe doctor` |
| Версия | `.\target\debug\bpc.exe --version` |

## 2. Сборка компилятора

Workspace: `Cargo.toml`, 24 крейта, edition 2024, `0.0.0.10`. Отдельный
`rust-toolchain.toml` не требуется; используется установленный stable (на
Windows в этой среде — `stable-x86_64-pc-windows-gnu`).

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
.\target\debug\bpc.exe --version
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli --release
.\target\release\bpc.exe run examples\hello.bplus
```

## 3. Проверки качества

```powershell
cargo +stable-x86_64-pc-windows-gnu fmt --all
cargo +stable-x86_64-pc-windows-gnu fmt --all -- --check
cargo +stable-x86_64-pc-windows-gnu clippy --workspace --all-targets -- -D warnings
cargo +stable-x86_64-pc-windows-gnu test --workspace
```

`cargo test --workspace` включает unit-тесты 24 крейтов и интеграционные
наборы: `tests/lessons.rs` (14 исходников `tests/lessons/`, каждый обязан
быть отклонён с ожидаемым кодом), `tests/tooling.rs`
(`llms`/`init`/`mcp`/`graph`), `tests/differential.rs` (VM/native/LLVM),
`tests/build_command.rs`, `tests/vector_copy.rs`, `tests/field_diff.rs`,
`tests/stream_fusion.rs`, `tests/select_inline.rs`,
`tests/new_optimizations.rs`, `tests/advanced_optimizations.rs`,
`tests/tensor_optimizations.rs`, `tests/verify_command.rs` (`bpc verify`),
`tests/simd_builtins.rs`. База: 1187 тестов (`cargo test --workspace -- --list`).

## 4. Команды `bpc`

```text
bpc run <file> [--target windows|linux|x86_64-none] [-o <output>] [--backend native|llvm] [--release]
        [--freestanding] [--flat] [--base <addr>] [--entry <name>]
bpc build <file> [те же флаги]
bpc emit-llvm <file> [-o <output.ll>]
bpc check <file>
bpc strict <file>
bpc test <file>
bpc verify <file>
bpc ir <file>
bpc hir <file>
bpc bir <file>        # псевдоним: bpc bpl <file>
bpc cfg <file>
bpc dom <file>
bpc loops <file>
bpc graph <file> [--mermaid|--html] [-o <output>]
bpc fmt <file> [-w|--write]
bpc fix <file> [-w|--write]
bpc explain <code> [--format=human|json|agent]
bpc dll <file> [-o <output.dll>] [-exports a,b]
bpc hlsl <file> [-o <output.hlsl>]
bpc ptx <file> [-o <output.ptx>] [--sm <arch>]
bpc spirv <file> [-o <output.spv>] [--local-size X,Y,Z]
bpc gpu-bench <file> [--kernel <name>] [--runs <n>]
bpc doctor
bpc llms
bpc init [dir]
bpc mcp
bpc --version
bpc --help
```

### 4.1. `bpc run`

```text
run(file, flags) =
  compile(file → MIR → verify) ▷
  if target = host ∧ ¬freestanding: build(target) ▷ exec ▷ ExitCode
  else: optionally write(-o) ▷ Err("cannot run <Target> image on this host", 1)
```

```powershell
.\target\debug\bpc.exe run examples\hello.bplus
.\target\debug\bpc.exe run examples\hello.bplus --target linux -o build\hello.elf
.\target\debug\bpc.exe run examples\stage9_unified.bplus --backend native
.\target\debug\bpc.exe run examples\stage9_unified.bplus --backend llvm
```

- Debug (`¬--release`) всегда использует `bpc-backend`.
- `--release` без `--backend` на host-цели с доступным `clang`
  (`BPC_CLANG` → `PATH` → стандартные каталоги) идёт через `bpc-llvm`
  (`clang -O3 -march=native`); без `clang` — откат на native.
- `--backend native` — принудительный native; `--backend llvm` требует
  `clang`, только host-цель, не freestanding:
  - без `clang`: `LLVM backend requires \`clang\`, but it was not found on
    PATH or in standard locations; set BPC_CLANG`
  - не-host: `LLVM backend supports only the host target, not <Target>`
- Не-host цель: с `-o`/`--output` образ записывается до возврата ошибки
  `cannot run <Target> image on this host` (код 1); без `-o` не пишется.
- `--freestanding`/`--target x86_64-none`: автономный образ без импортов и
  сисколлов; `-o` обязателен. Без `--flat` — ELF64 с `--base` (страничное
  выравнивание, по умолчанию `0x100000`) и `--entry`; с `--flat` — плоский
  бинарник по `--base`. Точка входа по умолчанию — первая из `_start`,
  `__bpc_main`, `main`. Сисколл-зависимые builtin'ы дают диагностику
  `... is not available in freestanding mode`. После записи — код 1 и
  `cannot run a freestanding image on this host`.

### 4.2. `bpc build`

Компилирует без запуска. Без `-o` пишет рядом с исходником `<file>.exe`
(Windows), `<file>.elf` (Linux) или `<file>.bin` (freestanding); `-o`
переопределяет путь. Флаги те же: `--target`, `--backend`, `--release`,
`--freestanding`, `--flat`, `--base`, `--entry`. `--freestanding
--backend llvm` отклоняется с подсказкой `--backend native`. На Unix
записанный образ получает права на исполнение.

```powershell
.\target\debug\bpc.exe build examples\hello.bplus --release -o hello.exe
.\target\debug\bpc.exe build examples\hello.bplus --backend native
```

### 4.3. `bpc check` и `bpc strict`

- `check`: parser + imports → resolver → typecheck → strict → HIR → BIR →
  MIR → optimize → `verify_program`; печатает `ok`, код 0; код не
  генерирует; `bpc_bir::verify_program` не вызывает.
- `strict`: останавливается после строгого чекера; печатает `ok`, код 0.
- Флагов `--format`, `--max-errors`, `--baseline` нет.

```powershell
.\target\debug\bpc.exe check examples\stage9_unified.bplus
.\target\debug\bpc.exe strict examples\basics.bplus
```

### 4.4. `bpc emit-llvm`

Понижает до MIR и печатает аннотированный LLVM IR (`noalias`,
`!alias.scope`, `fastcc`, `@llvm.assume`, `align 16`, `nounwind willreturn`,
`"target-features"="+avx2,+bmi2,+popcnt,+aes"`). Без `-o` — stdout.

```powershell
.\target\debug\bpc.exe emit-llvm examples\stage9_unified.bplus -o stage9.ll
```

### 4.5. `bpc test`

Компилирует и запускает блоки `test "имя" { ... }` на host. Нет блоков —
ошибка `no inline tests found`. Каждый тест печатает
`test <имя> ... ok`; при ненулевом коде дочернего образа —
`inline tests failed with exit code N` (код `bpc` 1).

```powershell
.\target\debug\bpc.exe test examples\inline_tests.bplus
```

### 4.6. `bpc verify`

Запускает 7-осевую проверку компилятора. Понижение идёт через
`bpc_verify::lower_source` (parser → resolver → typecheck → strict → HIR → BIR
→ MIR → optimize → `verify_program`), чтобы hard-style отказы не скрывали
находки осей; например, сужающее приведение `i64 as i8` даёт `V1-CAST-LOSS`.
Команда печатает строки `axis 1`…`axis 7` со статусом `ok`/`FAIL`, находки
`V1-*`…`V7-*`, `result: passed|failed (N finding(s))` и `engines: ...`;
возвращает 0 при отсутствии находок и 1 при находках или ошибке компиляции.

| Ось | Проверка |
|-----|----------|
| 1 | Interval × KnownBits bit X-ray (приведения, деления, сдвиги, переполнения) |
| 2 | Taint-матрица `[u64; 4]` и clobber-guard бэкенда (живые регистры при вызовах/делении) |
| 3 | Полиэдральная геометрия памяти: аффинные следы, 64-байтовые линии кэша, OOB/aliasing/off-by-one |
| 4 | Дуальные числа и правила e-graph на граничном корпусе |
| 5 | CFG: завершаемость, потерянный `return`, бесконечные и новые циклы |
| 6 | Roofline/zero-alloc: горячие циклы, аллокации, SIMD-ширина и модель регистров |
| 7 | Дифференциальный суд VM / native x64 / LLVM / GPU: генератор, мутатор, кампания и шаринкер |

Ось 7 сравнивает нормализованный stdout движков; при расхождении или падении
печатает `V7-DIFF-MISMATCH`/`V7-ENGINE-FAILURE` и сокращённый шаринкером
контрпример (≤ 5 строк). GPU-движок оси 7 выполняется только через
внешний валидатор из `BPC_GPU_VALIDATOR`; без него он помечается
`unavailable`/`skipped` и не считается провалом. Собственные GPU-команды
(`bpc gpu-bench`, `gpu_exec` через `nvcuda`) и `bpc-neuro` (`wgpu`/WGSL)
работают отдельно от `bpc verify`.

```powershell
.\target\debug\bpc.exe verify examples\hello.bplus
```

### 4.7. Дампы IR и графов

| Команда | Вывод |
|---------|-------|
| `bpc hir <file>` | HIR |
| `bpc bir <file>` / `bpc bpl <file>` | BIR |
| `bpc ir <file>` | MIR после оптимизации |
| `bpc cfg <file>` | CFG MIR |
| `bpc dom <file>` | доминаторы MIR |
| `bpc loops <file>` | естественные циклы MIR |
| `bpc graph <file>` | PLAN/pipeline: Mermaid `stateDiagram-v2` / `flowchart` |

### 4.8. `bpc graph`

Парсит файл без typecheck/strict. По умолчанию — Mermaid: состояния PLAN с
переходами `on`/`always` (guard помечается `[guard]`), финальные состояния
примечанием, `Self`-петли; для каждого `pipeline` — ресурсы, проходы и рёбра
`read`/`write`. `--html` (с `-o out.html` или в stdout) пишет
самодостаточную страницу со встроенным SVG, таблицей переходов/проходов,
списком независимых пар проходов (общий `read`, разные непротиворечивые
`write`) и исходником Mermaid.

```powershell
.\target\debug\bpc.exe graph examples\plan\always.bplus
.\target\debug\bpc.exe graph examples\stage9_unified.bplus --html -o frame.html
```

### 4.9. `bpc fmt` и `bpc fix`

- `fmt`: по токенам, 4 пробела на уровень, пробелы вокруг операторов,
  пустые блоки `{}`, `} else {`, однострочные заголовки `for`; комментарии
  сохраняются; синтаксис проверяется парсером до форматирования. Без `-w`
  печатает в stdout; с `-w`/`--write` пишет файл и молчит.
- `fix`: только `safe`-правки frontend-диагностик, до 8 раундов: вставка
  пропущенных `)`, `]`, `}`; удаление недостижимых операторов и ветвей
  `match`; добавление `mut` к `let`-привязке с записью. Без `-w` печатает
  исходник; с `-w` перезаписывает, только если исходник изменился. Ошибки
  MIR/бэкенда не исправляет.

### 4.10. `bpc explain`

Карточка кода (синхронизирована с `AGENTS/ERROR_CODES.md`): заголовок, слой
каталога, шаблон сообщения, подсказка, пример. Код: `E0301`, `e0301` или
`301`; неизвестный/невалидный — ошибка использования. `--format=human`
(по умолчанию) — текст; `--format=json` и `--format=agent` — одинаковый
JSON `bpc.explain/1` (`schema`, `id`, `title`, `stage`, `message`, `help`,
`example`, `docs`). Всего 187 активных кодов. Единственная команда с
`--format`.

### 4.11. `bpc dll`

PE32+ DLL на любом хосте (исполнение — только Windows): `DllMain`-заглушка
возвращает 1; таблица экспорта — `export fn` плюс `-exports`/`--exports`;
по умолчанию `<input>.dll`; имя модуля — из имени выходного файла.

```powershell
.\target\debug\bpc.exe dll examples\hello.bplus -o hello.dll -exports bplus_start
```

### 4.12. `bpc hlsl`, `bpc ptx`, `bpc spirv`, `bpc gpu-bench`

- `bpc hlsl <file> [-o <output.hlsl>]` — HLSL из `pipeline`: ресурсы
  `input`/`transient`/`output`/`texture*`/`structured`, проходы, `dispatch`,
  `#include`, `tN`/`uN`; структуры печатаются с `// offset N, size M` и
  `// size, align`; без `pipeline` — ошибка. Без `-o` — stdout. Big-endian поля, рекурсивные GPU-структуры и запись в
  read-only ресурс (`tN`) отклоняются.
- `bpc ptx <file> [-o <output.ptx>] [--sm <arch>]` — PTX для `#[gpu]`:
  `.version 8.8`, `.address_size 64`, цель по умолчанию `sm_120`; `--sm`
  нормализуется к `sm_<1..4 цифры>`. Без `#[gpu]`-функций — ошибка
  `no #[gpu] functions found for PTX generation`. Перед генерацией MIR
  проходит `gpu_fma` (слияние `a*b+c`) и `gpu_inline` (инлайн вызовов,
  `MAX_ROUNDS = 2048`, `MAX_VREGS = 262_144`, рекурсия — ошибка).
- `bpc spirv <file> [-o <output.spv>] [--local-size X,Y,Z]` — бинарный
  SPIR-V 1.5 (`0x0001_0500`, LE `u32`), capability `Shader`,
  `MemoryModel Logical GLSL450`, `ExecutionMode GLCompute`, `LocalSize`
  по умолчанию `[64,1,1]` (3 числа, разделители `,`/`x`/`X`, ненулевые).
  SIMD/warp-операции (`simd_movemask`/`simd_reduce_max`/`parallel_batch`)
  идут через `GroupNonUniform*`/subgroup, иначе — поэлементный fallback;
  поток слов проверяется `spirv/validate.rs`.
- `bpc gpu-bench <file> [--kernel <name>] [--runs <n>]` — запуск ядра через
  динамический `bpc-sys::nvcuda` (`nvcuda.dll`/`libcuda.so.1`): ядро по
  умолчанию `run_token_kernel`, `--runs 10` (`> 0`),
  `TOKEN_COUNT = 100`, `BUFFER_BYTES = 16_384_000`, `OUTPUT_BYTES = 400`,
  `SCRATCH_BYTES = 12_800`, `EXPECTED_CHECKSUM = 4_097_375_674`. Без
  драйвера/устройства печатает `gpu-bench: unavailable (...)` и выходит с
  кодом 0; при несовпадении — `GPU checksum mismatch`.

`gpu_exec` (в `neuro_train`) исполняет батч `std/neuro_7d.bplus` на PTX
(`neuro_gpu_popc`, `neuro_tropical_max`, `neuro_dual_margin`,
`neuro_gf256_xtime`; `LAUNCH_LANES = 64`, `ELEMENT_BYTES = 8`) и при
ошибке/несовпадении откатывается на `cpu-parallel`.

### 4.13. `bpc llms`, `bpc init`, `bpc mcp`

- `llms` печатает встроенный `llms.txt` (язык, команды, stdlib, MCP).
- `init [dir]` создаёт `main.bplus` (`print("hello from B-Plus")`) и `llms.txt`
  (если отсутствует); каталог создаётся при необходимости; существующий
  `main.bplus` не перезаписывается — ошибка.
- `mcp` — MCP-сервер (JSON-RPC 2.0, newline-delimited JSON) на
  stdin/stdout: `initialize`, `ping`, `tools/list`, `tools/call`;
  `notifications/*` без ответа. Инструменты:
  - `bpc_check` (`{"path":"file.bplus"}`) — frontend + strict + lowering,
    `ok` или диагностики;
  - `bpc_explain` (`{"code":"E0333"}`) — карточка кода;
  - `bpc_guide` (`{"topic":"strict"}`) — разделы `llms.txt` по теме или
    весь гайд.
  Ошибка JSON — `-32700`, неизвестный метод — `-32601`; сервер работает до
  EOF на stdin.

### 4.14. `bpc doctor`

Собирает встроенный исходник в PE и ELF, проверяет размеры ≥ 64 байт,
печатает версию, хост, цели, конвейер, `llvm:` и self-test. `llvm:` —
`available (<path>)` или `unavailable (release falls back to native)`.
Образы не исполняются.

## 5. E2E

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p bpc-cli
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

Параметры: `-Target host|windows|linux` (по умолчанию `host`), `-Bpc <path>`
(по умолчанию `target/debug/bpc(.exe)`).

```text
cases.txt: name|source|expected[|stdin[|expected-exit[|targets[|mode]]]]
```

- 6-е поле — цели через запятую (`windows` у `threads`, `atomics`,
  `thread_pool`); 7-е — `llvm` (`stage6_llvm_hybrid`, `stage9_unified_llvm`)
  или `freestanding` (`freestanding_kernel`). Пустые поля сохраняют
  разделители: `||0||llvm`.
- 82 кейса: Windows — все 82; Linux-цель — 79 (3 Windows-only
  пропускаются: `threads`, `atomics`, `thread_pool`).
- На Windows-хосте Linux-образы не исполняются: `bpc run ... --target linux
  -o <tmp>` должен вернуть код 1 `cannot run`, а файл — пройти
  `Test-ElfImage` (ELF64, little-endian, `ET_EXEC`, `EM_X86_64`, program
  headers, `e_entry` внутри `PT_LOAD`).
- `bounds_fail` (ненулевой ожидаемый код): допустим compile-time отказ с
  ожидаемым кодом и `error[E....]` без образа.
- LLVM-кейсы: `clang` в `PATH` → `bpc run --backend llvm`; иначе
  `bpc emit-llvm` и проверка маркеров IR (`target triple =`,
  `define i32 @main`, `@bpc_rt_`, `nounwind willreturn`, `!range`,
  `noalias`, `alias.scope`).
- Временные файлы — в `target/e2e-tmp`; после успешного прогона каталог
  пуст.

## 6. Переменные окружения и коды возврата

| Переменная | Значение | Назначение |
|------------|----------|------------|
| `BPC_DIAG_LOG` | путь к файлу | JSONL-журнал неуспешных (`Err`) вызовов `bpc` |
| `BPC_CLANG` | путь к `clang` | приоритетный поиск компилятора LLVM |
| `BPC_GPU_VALIDATOR` | путь к исполняемому файлу | внешний GPU-валидатор для оси 7 `bpc verify`; без него GPU помечается `unavailable`/`skipped` |
| `BPC_CACHE_DIR` | каталог | каталог кэша `check_cache` |
| `BPC_NEURO_ORACLE_DIR` | каталог | каталог временных файлов Rust/B-Plus-оракулов (`verify_rust_oracle`, `verify_rust_quality`); по умолчанию `target/neuro_oracle` |
| `BPC_NEURO_CORPUS_EXTRA` | путь | дополнительный корпус для `bpc-neuro` (`corpus_code`) |
| `BPC_SHARED_BRAIN` | путь | общий файл модели мозга для `bpc-neuro` (`brain_model_io`) |

| Код `bpc` | Значение |
|-----------|----------|
| 0 | успех |
| 1 | ошибка использования/компиляции/проверки; провал `bpc test`; не-host или freestanding `run` |
| другое | код завершения скомпилированной программы (`bpc run` на host) |

## 7. Git-процесс: GitHub (`TSSbylka2W`) и GitLab (`bylka2W`)

| Роль | Remote | URL | Локальная ветка | Автор и коммиттер |
|------|--------|-----|-----------------|-------------------|
| GitHub | `github` | `https://github.com/TSSbylka2W/B-Plus.git` | `main` | `TSSbylka2W <TSSbylka2W@users.noreply.github.com>` |
| GitLab | `origin` | `https://gitlab.com/bylka2W/B-Plus.git` | `gitlab-main` → `origin/main` | `bylka2W <30765759-bylka2W@users.noreply.gitlab.com>` |

- Ветки `main` и `gitlab-main` — зеркала по дереву
  (`main^{tree} == gitlab-main^{tree}`), но с независимыми историями: на
  GitHub все коммиты от `TSSbylka2W`, на GitLab — от `bylka2W`. Их нельзя
  сливать (`git merge`, `-s ours`) и переписывать чужой историей.
- Единственный способ пуша — скрипт:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\push.ps1 -Message "Update ..."
powershell -ExecutionPolicy Bypass -File scripts\push.ps1 -Paths docs\FILE.md,scripts\push.ps1 -Message "Update ..."
powershell -ExecutionPolicy Bypass -File scripts\push.ps1 -DryRun -Message "check"
powershell -ExecutionPolicy Bypass -File scripts\push.ps1 -ForceGitHub -ForceGitLab -Message "sync"
```

  Скрипт коммитит изменения (все или `-Paths`) в `main` как `TSSbylka2W`,
  пушит `github/main`, создаёт на `gitlab-main` коммит с тем же деревом и
  сообщением от `bylka2W` и пушит `origin/main`. Пустой `-Message` даёт
  `Update project state`.
- GitLab `main` защищена от force-push. Для первичной замены истории
  включи Settings → Repository → Protected branches → `main` →
  Allowed to force push и запусти с `-ForceGitLab`; дальнейшие пуши идут
  fast-forward без force.
- Прямой `git push` запрещён и блокируется хуком `scripts/git-hooks/pre-push`
  (подключается `core.hooksPath=scripts/git-hooks`, скрипт выставляет его сам).
  Хук пропускает пуш только при `BPC_PUSH_SCRIPT=1`, который выставляет
  `scripts/push.ps1`. Любой пуш — только через скрипт.
- Локальные `user.name`/`user.email` в `.git/config` не переопределяются
  (действует глобальный профиль `bylka2W`); автора на коммит скрипт задаёт
  сам. Токены, пароли и приватные ключи в файлы не записываются.
- Чеклист перед `git push` (все пункты обязательны, все должны быть
  зелёными):

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Bpc .\target\debug\bpc.exe
powershell -ExecutionPolicy Bypass -File tests\e2e\run.ps1 -Target linux -Bpc .\target\debug\bpc.exe
```

- Версия `0.0.0.10` заморожена; коммиты и push выполняются только по явной
  просьбе пользователя. После пуша — `mem7d_store` и запись в
  `docs/ANASTASIA.md` при значимом этапе.
