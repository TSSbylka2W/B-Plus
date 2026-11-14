# Полное дерево проекта

Корень: `C:\Users\Local\Desktop\B-Plus` (GitLab: `vibecodersru/B-Plus`, ветка `main`).

```
C:\B-Plus\
├── .github/
│   └── workflows/
│       ├── ci.yml                сборка + тесты
│       └── mirror.yml            зеркалирование репозитория
├── .toolchain/
│   └── zig/                      Zig 0.14.1 (zig.exe, lib/, doc/) — bootstrap-компилятор
├── AGENTS/                       документация для ИИ-агентов (см. раздел ниже)
│   ├── README.md
│   ├── PHILOSOPHY.md
│   ├── CODE_STYLE.md
│   ├── DEPENDENCIES.md
│   ├── ARCHITECTURE.md
│   ├── INTERNALS.md
│   ├── PLATFORMS.md
│   ├── COMMANDS.md
│   ├── STRICTNESS.md
│   ├── ERROR_CODES.md
│   ├── AI_ERRORS.md
│   ├── RUST_LAYER.md
│   ├── TREE.md
│   ├── AGENTS_TREE.md
│   ├── STATUS.md
│   └── GOTCHAS.md
├── bplus-vscode/                 расширение VS Code
│   ├── .gitignore
│   ├── language-configuration.json
│   ├── package.json
│   ├── package-lock.json
│   ├── tsconfig.json
│   ├── src/extension.ts
│   └── syntaxes/bplus.tmLanguage.json
├── benchmarks/
│   ├── compare.ps1               раннер: собирает и замеряет все шесть языков,
│   │                             сверяет вывод, пишет RESULTS.md
│   ├── RESULTS.md                таблицы average/min/max по каждому тесту
│   ├── *.b+                      B+-версии бенчмарков
│   ├── c/  cpp/  zig/  rust/  python/   те же задачи на пяти языках
│   └── run.ps1                   старый раннер B+ против Rust
├── docs/
│   ├── README.md                 индекс документации
│   ├── LANGUAGE.md               краткая спека и границы языка
│   ├── ROADMAP.md                дорожная карта
│   └── language/
│       ├── README.md             индекс справочника языка
│       ├── plan.md               PLAN: состояния, guard, body, Self
│       ├── variables.md          переменные и присваивания
│       ├── types.md              типы и литералы
│       ├── operators.md          операторы и приоритеты
│       ├── control-flow.md       if/while/for/break/continue
│       ├── functions.md          fn, return, extern fn
│       ├── collections.md        массивы и срезы (WIP)
│       ├── structs-enums.md      структуры и enum (WIP)
│       ├── comments.md           комментарии
│       ├── diagnostics.md        ошибки и диагностика
│       ├── metal.md              обзор METAL
│       └── en/                   английские версии тех же документов
├── examples/
│   ├── hello.b+                  минимальная программа
│   ├── fib.b+                    рекурсивный Фибоначчи
│   ├── fizzbuzz.b+               FizzBuzz 1..15
│   ├── basics.b+                 +=, for in, escapes
│   ├── plan/lock.b+              PLAN: переходы и exit
│   ├── plan/counter.b+           PLAN: Self
│   ├── plan/guard.b+             PLAN: guard'ы [expr]
│   ├── plan/body.b+              PLAN: тело перехода и Self { ... }
│   └── README.md
├── releases/                     готовые архивы bpc, папка на версию
│   ├── README.md                 индекс релизов и проверка архива
│   ├── HISTORY.md                история всех версий
│   ├── 0.2.2/                    NOTES.md, TEST-REPORT.md, 2 zip, SHA256SUMS.txt
│   └── 0.2.1/, 0.2.0/, 0.1.0/    NOTES.md + TEST-REPORT.md (архивов нет)
├── tests/
│   ├── README.md
│   └── e2e/
│       ├── cases.txt             список кейсов (name|src|expected)
│       ├── run.ps1               раннер: host/windows/linux
│       └── expected/             hello.txt, fib.txt, fizzbuzz.txt, basics.txt, lock.txt, counter.txt, guard.txt, body.txt
├── tools/
│   ├── bootstrap.ps1             установка Zig 0.14.1 (ziglang.org или PyPI)
│   ├── release.ps1               опциональная публикация в GitLab (не используется)
│   ├── dump_elf.ps1              дамп ELF-объекта: секции/символы/релокации
│   ├── dump_exe_elf.ps1          дамп ELF-исполняемого: e_entry/PT_LOAD
│   └── check_dependencies.ps1    проверка автономности PE и ELF
├── zig/
│   ├── build.zig                 сборка bpc + minrt.obj/linuxrt.obj + тесты
│   ├── src/                      исходники компилятора (см. ниже)
│   └── zig-out/bin/bpc.exe       результат сборки
├── .gitlab-ci.yml                CI: verify-linux/windows, package-*, toolchain-zig
├── build.ps1                     build | test | doctor | e2e | check | run | package
├── bpc.bat                       запуск bpc без PowerShell
├── CHANGELOG.md                  канонический changelog (Keep a Changelog)
├── README.md
├── LICENSE
└── .gitignore
```

## AGENTS — документация для агентов

| Файл | Назначение |
|------|------------|
| `README.md` | точка входа, порядок чтения, TL;DR, запреты |
| `PHILOSOPHY.md` | зачем язык, идеология, границы |
| `CODE_STYLE.md` | правила кода, включая запрет комментариев |
| `DEPENDENCIES.md` | самописность, ноль внешних зависимостей |
| `ARCHITECTURE.md` | слои компилятора и линкеров |
| `INTERNALS.md` | пайплайн от токена до машинного кода |
| `PLATFORMS.md` | Windows (PE) и Linux (ELF) |
| `COMMANDS.md` | все команды сборки/тестов/запуска |
| `TREE.md` | этот файл: дерево репозитория |
| `AGENTS_TREE.md` | дерево самой папки AGENTS |
| `STATUS.md` | текущее состояние и планы |
| `GOTCHAS.md` | реальные грабли |

## tools — диагностические утилиты

| Файл | Вход | Что показывает |
|------|------|----------------|
| `dump_elf.ps1` | ELF `ET_REL` | заголовок, секции, символы, релокации |
| `dump_exe_elf.ps1` | ELF `ET_EXEC` | `e_entry`, program headers, байты точки входа |
| `check_dependencies.ps1` | PE или ELF | импорты, `PT_INTERP`, `DT_NEEDED`, статичность |


## zig/src — исходники

### Точка входа и линкеры

```
zig/src/main.zig                            CLI bpc: run/dll/test/hlsl/ir/cfg/dom/loops/bpl/mir/link/check/doctor
zig/src/linker/linker.zig                   диспетчер линковки (target)
zig/src/linker/native.zig                   свой COFF→PE32+ линкер (Windows)
zig/src/linker/elf_native.zig               свой ELF64 ET_REL→ET_EXEC линкер (Linux)
```

### Runtime

```
zig/src/runtime/minrt.c                     Windows-рантайм (C, kernel32, __declspec(dllexport))
zig/src/runtime/minrt.obj                   сгенерированный COFF (встраивается в bpc)
zig/src/runtime/linuxrt.zig                 Linux-рантайм (raw syscalls, callconv(.Win64))
zig/src/runtime/linuxrt.obj                 сгенерированный ELF (встраивается в bpc)
zig/src/runtime/minrt.zig                   минимальный Windows-рантайм на Zig (резерв)
zig/src/runtime/bplusrt.zig                 рантайм на Zig (кандидат на общий)
zig/src/runtime/runtime.zig                 системные обёртки (VirtualAlloc, mmap файлов)
zig/src/runtime/state_machine.zig           поддержка PLAN-состояний
zig/src/runtime/plan/abi/c_api.zig          C-ABI для PLAN
zig/src/runtime/plan/abi/types.zig          типы ABI PLAN
zig/src/runtime/plan/cli_adapter.zig        адаптер stdin/stdout для PLAN
zig/src/runtime/plan/context.zig            контекст выполнения PLAN
zig/src/runtime/plan/machine.zig            исполнение состояний
zig/src/runtime/plan/plan.zig               верхний уровень PLAN runtime
```

### Frontend

```
zig/src/compiler/frontend/ast.zig
zig/src/compiler/frontend/ast/arena.zig
zig/src/compiler/frontend/ast/ast_node.zig
zig/src/compiler/frontend/ast/builder.zig
zig/src/compiler/frontend/ast/dump.zig
zig/src/compiler/frontend/ast/visitor.zig
zig/src/compiler/frontend/parser/ast.zig
zig/src/compiler/frontend/parser/parser.zig
zig/src/compiler/frontend/sema/ast.zig
zig/src/compiler/frontend/sema/sema.zig
zig/src/compiler/frontend/sema/scope.zig
zig/src/compiler/frontend/sema/resolver/scope.zig
zig/src/compiler/frontend/sema/symbols/symbol.zig
zig/src/compiler/frontend/cppgen.zig
zig/src/compiler/frontend/diag_test.zig
zig/src/compiler/frontend/diags.zig
zig/src/compiler/frontend/frontend_test.zig
zig/src/compiler/frontend/types.zig
zig/src/compiler/frontend/interns.zig
zig/src/compiler/frontend/sources.zig
zig/src/compiler/frontend/symbols.zig
zig/src/compiler/frontend/settings.zig   (см. compiler/settings.zig)
```

#### Диагностика

```
zig/src/compiler/frontend/diagnostics/core/diagnostic.zig
zig/src/compiler/frontend/diagnostics/core/label.zig
zig/src/compiler/frontend/diagnostics/core/note.zig
zig/src/compiler/frontend/diagnostics/core/severity.zig
zig/src/compiler/frontend/diagnostics/engine.zig
zig/src/compiler/frontend/diagnostics/render/json.zig
zig/src/compiler/frontend/diagnostics/render/terminal.zig
```

#### Foundation (аллокаторы, контексты, интернеры)

```
zig/src/compiler/frontend/foundation/allocator/arena.zig
zig/src/compiler/frontend/foundation/allocator/bump_allocator.zig
zig/src/compiler/frontend/foundation/allocator/region_allocator.zig
zig/src/compiler/frontend/foundation/allocator/slab.zig
zig/src/compiler/frontend/foundation/allocator/typed_arena.zig
zig/src/compiler/frontend/foundation/allocator/typed_storage.zig
zig/src/compiler/frontend/foundation/context/GlobalContext.zig
zig/src/compiler/frontend/foundation/context/QueryContext.zig
zig/src/compiler/frontend/foundation/context/SessionContext.zig
zig/src/compiler/frontend/foundation/hashing/query_key.zig
zig/src/compiler/frontend/foundation/hashing/stable_hash.zig
zig/src/compiler/frontend/foundation/ids/ids.zig
zig/src/compiler/frontend/foundation/interner/path_interner.zig
zig/src/compiler/frontend/foundation/interner/string_interner.zig
zig/src/compiler/frontend/foundation/interner/string_pool.zig
zig/src/compiler/frontend/foundation/interner/symbol_interner.zig
zig/src/compiler/frontend/foundation/interner/type_interner.zig
```

#### HIR (дерево высокого уровня)

```
zig/src/compiler/frontend/hir/arena.zig
zig/src/compiler/frontend/hir/body.zig
zig/src/compiler/frontend/hir/dump.zig
zig/src/compiler/frontend/hir/expr.zig
zig/src/compiler/frontend/hir/hir.zig
zig/src/compiler/frontend/hir/ids.zig
zig/src/compiler/frontend/hir/item.zig
zig/src/compiler/frontend/hir/literal.zig
zig/src/compiler/frontend/hir/pattern.zig
zig/src/compiler/frontend/hir/program_node_to_hir.zig
zig/src/compiler/frontend/hir/stmt.zig
zig/src/compiler/frontend/hir/ty.zig
zig/src/compiler/frontend/hir/verify.zig
zig/src/compiler/frontend/hir/lowering/lower.zig
zig/src/compiler/frontend/hir/lowering/bodies.zig
zig/src/compiler/frontend/hir/lowering/builder.zig
zig/src/compiler/frontend/hir/lowering/common.zig
zig/src/compiler/frontend/hir/lowering/patterns.zig
zig/src/compiler/frontend/hir/lowering/types.zig
zig/src/compiler/frontend/hir/lowering/expr/*.zig     (assign, binary, block, call, closure,
                                                        control, literal, match, member, unary)
zig/src/compiler/frontend/hir/lowering/item/*.zig     (enum, function, impl, kernel, module,
                                                        state, struct, trait)
zig/src/compiler/frontend/hir/lowering/stmt/*.zig     (block, control, expr, local, loops)
```

#### Прочее frontend

```
zig/src/compiler/frontend/intern/identifier_table.zig
zig/src/compiler/frontend/intern/string_pool.zig
zig/src/compiler/frontend/resolver/def.zig
zig/src/compiler/frontend/resolver/resolver.zig
zig/src/compiler/frontend/resolver/scope.zig
zig/src/compiler/frontend/source/file/file_loader.zig
zig/src/compiler/frontend/source/file/source_file.zig
zig/src/compiler/frontend/source/file/source_manager.zig
zig/src/compiler/frontend/source/location/line_table.zig
zig/src/compiler/frontend/source/location/span.zig
zig/src/compiler/frontend/source/source_manager.zig
zig/src/compiler/frontend/symbol/scope.zig
zig/src/compiler/frontend/symbol/symbol.zig
zig/src/compiler/frontend/symbol/symbol_table.zig
```

#### Синтаксис (green/red tree, lexer, parser)

```
zig/src/compiler/frontend/syntax/green/green_builder.zig
zig/src/compiler/frontend/syntax/green/green_node.zig
zig/src/compiler/frontend/syntax/green/green_token.zig
zig/src/compiler/frontend/syntax/green/green_tree.zig
zig/src/compiler/frontend/syntax/kind/syntax_kind.zig
zig/src/compiler/frontend/syntax/lexer/comment.zig
zig/src/compiler/frontend/syntax/lexer/cursor.zig
zig/src/compiler/frontend/syntax/lexer/literal_scanner.zig
zig/src/compiler/frontend/syntax/lexer/scanner.zig
zig/src/compiler/frontend/syntax/lexer/unicode.zig
zig/src/compiler/frontend/syntax/parser/declaration.zig
zig/src/compiler/frontend/syntax/parser/events.zig
zig/src/compiler/frontend/syntax/parser/expression.zig
zig/src/compiler/frontend/syntax/parser/parser.zig
zig/src/compiler/frontend/syntax/parser/pattern.zig
zig/src/compiler/frontend/syntax/parser/precedence.zig
zig/src/compiler/frontend/syntax/parser/recovery.zig
zig/src/compiler/frontend/syntax/parser/statement.zig
zig/src/compiler/frontend/syntax/parser/type_parser.zig
zig/src/compiler/frontend/syntax/red/cursor.zig
zig/src/compiler/frontend/syntax/red/syntax_node.zig
zig/src/compiler/frontend/syntax/red/visitor.zig
zig/src/compiler/frontend/syntax/token/keyword.zig
zig/src/compiler/frontend/syntax/token/literal.zig
zig/src/compiler/frontend/syntax/token/operator.zig
zig/src/compiler/frontend/syntax/token/token.zig
zig/src/compiler/frontend/syntax/token/token_kind.zig
zig/src/compiler/frontend/syntax/token/token_stream.zig
```

#### Типы и type checker

```
zig/src/compiler/frontend/type_checker/body_checker.zig
zig/src/compiler/frontend/type_checker/checker.zig
zig/src/compiler/frontend/type_checker/coercion.zig
zig/src/compiler/frontend/type_checker/errors.zig
zig/src/compiler/frontend/type_checker/expr_checker.zig
zig/src/compiler/frontend/type_checker/finalize.zig
zig/src/compiler/frontend/type_checker/stmt_checker.zig
zig/src/compiler/frontend/type_checker/type_checker.zig
zig/src/compiler/frontend/type_checker/verify_typed.zig
zig/src/compiler/frontend/type_system/arena.zig
zig/src/compiler/frontend/type_system/builder.zig
zig/src/compiler/frontend/type_system/constraints.zig
zig/src/compiler/frontend/type_system/engine.zig
zig/src/compiler/frontend/type_system/inference.zig
zig/src/compiler/frontend/type_system/substitute.zig
zig/src/compiler/frontend/type_system/type_system.zig
zig/src/compiler/frontend/type_system/types.zig
zig/src/compiler/frontend/type_system/unify.zig
zig/src/compiler/frontend/types/type.zig
zig/src/compiler/frontend/types/type_kind.zig
zig/src/compiler/frontend/types/type_table.zig
```

### Middle

```
zig/src/compiler/middle/pipeline/pipeline.zig            AST→HIR→THIR→BIR→MIR (verified)
zig/src/compiler/middle/pipeline/pipeline_mode.zig       режимы пайплайна
zig/src/compiler/middle/thir/thir.zig                    THIR
zig/src/compiler/middle/thir/lower.zig                   HIR→THIR
zig/src/compiler/middle/thir/dump.zig
zig/src/compiler/middle/thir/verify.zig
zig/src/compiler/middle/thir/lowering/thir_to_bir.zig    THIR→BIR
zig/src/compiler/middle/thir/analysis/cfg.zig
zig/src/compiler/middle/thir/analysis/dominance.zig
zig/src/compiler/middle/thir/analysis/loops.zig
zig/src/compiler/middle/thir/analysis/reachability.zig
zig/src/compiler/middle/bir/bir.zig                      BIR
zig/src/compiler/middle/bir/bir_types.zig
zig/src/compiler/middle/bir/bir_cfg.zig
zig/src/compiler/middle/bir/bir_analysis.zig
zig/src/compiler/middle/bir/bir_backend.zig
zig/src/compiler/middle/bir/bir_frontend.zig
zig/src/compiler/middle/bir/bir_hlsl.zig
zig/src/compiler/middle/bir/core/block.zig
zig/src/compiler/middle/bir/core/function.zig
zig/src/compiler/middle/bir/core/instruction.zig
zig/src/compiler/middle/bir/core/module.zig
zig/src/compiler/middle/bir/core/types.zig
zig/src/compiler/middle/bir/core/value.zig
zig/src/compiler/middle/bir/lowering/cpu.zig             BIR→MIR
zig/src/compiler/middle/bir/lowering/lower.zig           дамп BIR
zig/src/compiler/middle/bir/optimizer/pass_manager.zig
zig/src/compiler/middle/bir/optimizer/pass_types.zig
zig/src/compiler/middle/bir/passes/manager.zig
zig/src/compiler/middle/bir/passes/cleanup/cfgsimplify.zig
zig/src/compiler/middle/bir/passes/scalar/ivopt.zig
zig/src/compiler/middle/bir/passes/scalar/licm.zig
zig/src/compiler/middle/bir/passes/scalar/loop_rotate.zig
zig/src/compiler/middle/bir/passes/scalar/sccp.zig
zig/src/compiler/middle/bir/passes/scalar/unroll.zig
zig/src/compiler/middle/bir/passes/ssa/mem2reg.zig
zig/src/compiler/middle/bir/verify/calls.zig
zig/src/compiler/middle/bir/verify/cfg.zig
zig/src/compiler/middle/bir/verify/diagnostics.zig
zig/src/compiler/middle/bir/verify/function.zig
zig/src/compiler/middle/bir/verify/instruction.zig
zig/src/compiler/middle/bir/verify/memory.zig
zig/src/compiler/middle/bir/verify/module.zig
zig/src/compiler/middle/bir/verify/ssa.zig
zig/src/compiler/middle/bir/verify/types.zig
zig/src/compiler/middle/bir/verify/verifier.zig
zig/src/compiler/middle/bir/verify/verify_legacy.zig
zig/src/compiler/middle/bir/analysis/alias/alias.zig
zig/src/compiler/middle/bir/analysis/cfg/cfg.zig
zig/src/compiler/middle/bir/analysis/dominator/dominator.zig
zig/src/compiler/middle/bir/analysis/loops/loops.zig
zig/src/compiler/middle/bir/analysis/manager.zig
zig/src/compiler/middle/bir/analysis/memoryssa/memoryssa.zig
```

### Backend

```
zig/src/compiler/backend/backend.zig
zig/src/compiler/backend/frame/frame.zig
zig/src/compiler/backend/mir/mir.zig
zig/src/compiler/backend/mir/mir_backend.zig
zig/src/compiler/backend/mir/mir_x64.zig                 MIR→x64 код + fixups
zig/src/compiler/backend/mir/sizes.zig
zig/src/compiler/backend/mir/pipeline_gen.zig
zig/src/compiler/backend/mir/core/function.zig
zig/src/compiler/backend/mir/core/mir.zig
zig/src/compiler/backend/mir/core/opcode.zig
zig/src/compiler/backend/mir/core/operand.zig
zig/src/compiler/backend/mir/core/value.zig
zig/src/compiler/backend/mir/passes/manager.zig
zig/src/compiler/backend/mir/passes/verify.zig           MIR-верификатор
zig/src/compiler/backend/mir/passes/cleanup/copy_prop.zig
zig/src/compiler/backend/mir/passes/cleanup/dce.zig
zig/src/compiler/backend/mir/passes/cleanup/peephole.zig
zig/src/compiler/backend/mir/passes/memory/addr_fold.zig
zig/src/compiler/backend/mir/passes/ssa/ssa_destroy.zig
zig/src/compiler/backend/machine/core/block.zig
zig/src/compiler/backend/machine/core/instruction.zig
zig/src/compiler/backend/machine/core/machine.zig
zig/src/compiler/backend/machine/core/operand.zig
zig/src/compiler/backend/machine/core/value.zig
zig/src/compiler/backend/machine/machine.zig
zig/src/compiler/backend/machine/lowering/mir_lower.zig
zig/src/compiler/backend/machine/passes/verify.zig
zig/src/compiler/backend/machine/passes/verify/cfg.zig
zig/src/compiler/backend/machine/passes/verify/operands.zig
zig/src/compiler/backend/machine/passes/verify/vregs.zig
zig/src/compiler/backend/object/coff/coff.zig            MIR→COFF (Windows)
zig/src/compiler/backend/object/elf/elf.zig              MIR→ELF ET_REL (Linux)
zig/src/compiler/backend/object/pe/pe.zig                PE32+ writer
zig/src/compiler/backend/regalloc/allocator.zig
zig/src/compiler/backend/regalloc/classes.zig
zig/src/compiler/backend/regalloc/liveness.zig
zig/src/compiler/backend/regalloc/regalloc.zig
zig/src/compiler/backend/regalloc/spill.zig
zig/src/compiler/backend/targets/common/target.zig
zig/src/compiler/backend/targets/x64/abi.zig             Win64 ABI
zig/src/compiler/backend/targets/x64/branches.zig
zig/src/compiler/backend/targets/x64/codebuffer.zig
zig/src/compiler/backend/targets/x64/constraints.zig
zig/src/compiler/backend/targets/x64/debug.zig
zig/src/compiler/backend/targets/x64/encoder.zig
zig/src/compiler/backend/targets/x64/encoder/x64enc.zig
zig/src/compiler/backend/targets/x64/ir/inst.zig
zig/src/compiler/backend/targets/x64/isel.zig
zig/src/compiler/backend/targets/x64/isel/context.zig
zig/src/compiler/backend/targets/x64/isel/control.zig   вызовы, ветвления, эпилоги
zig/src/compiler/backend/targets/x64/isel/conversions.zig
zig/src/compiler/backend/targets/x64/isel/float.zig
zig/src/compiler/backend/targets/x64/isel/integer.zig
zig/src/compiler/backend/targets/x64/isel/memory.zig
zig/src/compiler/backend/targets/x64/isel/plan.zig
zig/src/compiler/backend/targets/x64/isel/spill.zig
zig/src/compiler/backend/targets/x64/layout.zig
zig/src/compiler/backend/targets/x64/lowering/lower.zig
zig/src/compiler/backend/targets/x64/machine_verify.zig
zig/src/compiler/backend/targets/x64/memory.zig
zig/src/compiler/backend/targets/x64/peephole.zig
zig/src/compiler/backend/targets/x64/plan/dispatch_emit.zig
zig/src/compiler/backend/targets/x64/registers.zig
zig/src/compiler/backend/targets/x64/verify/x64_verifier.zig
```

### PLAN, safety, verifier, настройки

```
zig/src/compiler/plan/plan.zig
zig/src/compiler/plan/ir/plan.zig
zig/src/compiler/plan/lowering/from_ast.zig
zig/src/compiler/plan/lowering/plan_to_bir.zig
zig/src/compiler/plan/codegen/metadata.zig
zig/src/compiler/plan/codegen/plan_codegen.zig
zig/src/compiler/plan/analysis/verifier.zig
zig/src/compiler/plan/analysis/checks/determinism.zig
zig/src/compiler/plan/analysis/checks/diagnostics.zig
zig/src/compiler/plan/analysis/checks/dispatch.zig
zig/src/compiler/plan/analysis/checks/ids.zig
zig/src/compiler/plan/analysis/checks/lifecycle.zig
zig/src/compiler/plan/analysis/checks/reachability.zig
zig/src/compiler/safety/init_checker.zig
zig/src/compiler/safety/safety.zig
zig/src/compiler/safety/state_checker.zig
zig/src/compiler/runtime/runtime.zig
zig/src/compiler/settings.zig
zig/src/compiler/test_exports.zig
zig/src/compiler/verifier/bir_verifier.zig
zig/src/compiler/verifier/hir_verifier.zig
zig/src/compiler/verifier/machine_ir_verifier.zig
zig/src/compiler/verifier/mir_verifier.zig
zig/src/compiler/verifier/thir_verifier.zig
zig/src/compiler/verifier/verified_bir.zig
zig/src/compiler/verifier/verified_hir.zig
zig/src/compiler/verifier/verified_machine_ir.zig
zig/src/compiler/verifier/verified_mir.zig
zig/src/compiler/verifier/verified_thir.zig
zig/src/compiler/verifier/verifier.zig
```

### Инструменты

```
zig/src/tools/test_runner/test_runner.zig    раннер .bpt тестов
```

## Дополнение: синхронизация и строгий слой

```
C:\B-Plus\
├── .gitlab/
│   ├── remotes.json          два проекта и их id
│   └── token                 токен (не коммитится)
├── push.ps1                  синхронизация в оба проекта
├── tools/
│   ├── sync.ps1              GitLab API push/clone/status/verify
│   ├── clone.ps1             клонирование проекта A или B
│   ├── bootstrap.ps1         установка Zig 0.14.1
│   └── git-setup.ps1         dual-push, если git доступен
└── zig/src/compiler/frontend/
    ├── strict.zig            строгий чекер и рендеры
    ├── strict_test.zig       unit-тесты
    └── explain.zig           описания кодов ошибок
```
