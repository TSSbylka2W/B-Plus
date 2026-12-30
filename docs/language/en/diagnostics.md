# Errors and diagnostics

The B-Plus compiler (`bpc 0.0.0.10`) checks `.bplus` sources in order: parser
and import loader → resolver → typecheck → strict → HIR → BIR → MIR
(optimization and verification). Executable `fn` and `state` declarations
then lower to native x64 PE/ELF or LLVM IR; `pipeline` declarations lower to
typed HIR resource/pass descriptors for HLSL generation.

## Message format

The `bpc` CLI prints each diagnostic to `stderr` in this form:

```text
main.bplus:67:81: error[E0403]: duplicate match arm pattern
  help: remove the arm that repeats an earlier pattern
  fix [safe]: remove duplicate match arm
```

- `file:start:end:` is the path and the **byte** range (`span.start`,
  `span.end`); a missing file prints `<unknown>: `, a missing span prints only
  `file: `.
- `severity[id]: message` contains the level (`error`/`warning`/`note`/`help`),
  code and text.
- The CLI additionally prints only `  help: ...` and `  fix [safety]: title`
  lines. `expected`, `found` and `related` are not printed by the CLI (the
  library helper `bpc-diagnostics::render_human` renders
  `file:start-end: severity: id: message` plus `note ...` lines).

A structured diagnostic (`bpc_diagnostics::Diagnostic`, JSON line from
`to_json_line`) has exactly these fields: `id`, `severity`
(`error|warning|note|help`), `stage`
(`lexer|parser|frontend|hir|thir|bir|mir|backend|linker|internal`),
`message`, `file` (string or `null`), `span` (`{"start":N,"end":N}` or
`null`), `expected`, `found`, `help` (string or `null`), `fixes` (array of
`{"title","safety":"safe"|"unsafe","edits":[{"start","end","replacement"}]}`),
`related` (array of `{"file","span":{"start","end"},"message"}`), `docs`
(array of strings) and `trace_id` (string or `null`). There are no `schema`,
`fingerprint` or `line`/`column` fields; spans are byte offsets.

## Check without running

```bash
bpc strict example.bplus   # parser → resolver → typecheck → strict
bpc check example.bplus    # the same + HIR → BIR → MIR + verify, no codegen
```

Both print `ok` and exit `0` when there are no errors; on failure they print
diagnostics and exit `1`. `bpc run` and `bpc test` use the same checked
pipeline before execution.

## Stages and catalogue

`bpc explain <code>` prints a catalogue card with title, stage, message
template, help and an example. Codes may be written as `E0301`, `e0301` or
`301`; `--format=json` and `--format=agent` both emit the
`bpc.explain/1` JSON object with a link to
`AGENTS/ERROR_CODES.md#<code>`. The complete catalogue with examples and
source files is [AGENTS/ERROR_CODES.md](../../../AGENTS/ERROR_CODES.md).

## Automatic fixes

Diagnostics may carry safe fixes as edits `Edit(start, end, replacement)`.
`bpc fix` applies them and re-runs the pipeline until no further fixes are
found (at most eight rounds). Conflicting and unsafe fixes are skipped.

```bash
bpc fix broken.bplus          # print the fixed source to stdout
bpc fix broken.bplus -w       # overwrite the file in place
```

Supported fixes include inserting missing closing `)`, `]`, `}`, removing
unreachable statements and `match` arms, and adding `mut` to a `let` binding
that is assigned to.

## Diagnostic log

Setting `BPC_DIAG_LOG=<path>` appends JSONL lines for every failed `bpc`
invocation (when the command returns `Err`). The envelope contains `ts`
(seconds with fractional part), `event: "diagnostic"`, `kind`
(`diagnostics`/`usage`/`io`/`runtime`), `args` (CLI arguments without the
program name) and either `diagnostic` (a diagnostic object) or `message`
(text for `usage`/`io`/`runtime`). There is no exit-code field and logging
does not change the command exit code. Log open/write failures are ignored.

## Complete list of active codes

The table below contains all **187** codes currently emitted by the compiler
(`|Codes| = 187`, checked against the table below). Stage is the value of
`stage` in `bpc explain`; message templates may be refined by substitutions.
Retired codes (`E0003`, `E0004`, `E0103`, `E0105`, `E0106`, `E0108`, `E0142`,
`E0203`–`E0209`, `E0211`, `E0901`–`E0904`) are no longer emitted and are not
listed.

| Code | Title | Stage | Message template |
|------|-------|-------|------------------|
| [E0001](../../../AGENTS/ERROR_CODES.md#E0001) | unexpected token | `parse` | expected {expected}, found {found} |
| [E0002](../../../AGENTS/ERROR_CODES.md#E0002) | source nesting too deep | `parse` | source nesting is too deep |
| [E0101](../../../AGENTS/ERROR_CODES.md#E0101) | unknown name | `sema` | cannot find '{name}' in this scope |
| [E0102](../../../AGENTS/ERROR_CODES.md#E0102) | duplicate declaration | `sema` | '{name}' is already declared |
| [E0104](../../../AGENTS/ERROR_CODES.md#E0104) | unresolved import | `sema` | cannot resolve import '{path}' |
| [E0107](../../../AGENTS/ERROR_CODES.md#E0107) | duplicate function | `sema` | function '{name}' is already declared |
| [E0201](../../../AGENTS/ERROR_CODES.md#E0201) | invalid semantic target | `sema` | transition target '...' is not a state |
| [E0202](../../../AGENTS/ERROR_CODES.md#E0202) | unknown field | `sema` | no field '{name}' on type '{type}' |
| [E0301](../../../AGENTS/ERROR_CODES.md#E0301) | type mismatch | `type` | expected {expected}, found {found} |
| [E0302](../../../AGENTS/ERROR_CODES.md#E0302) | invalid operands | `type` | operator `{symbol}` cannot be applied to `{left}` and `{right}` |
| [E0303](../../../AGENTS/ERROR_CODES.md#E0303) | invalid unary operation or cast | `type` | cannot cast value of type `{from}` to `{to}` |
| [E0304](../../../AGENTS/ERROR_CODES.md#E0304) | not callable | `type` | value of type `{type}` is not callable |
| [E0305](../../../AGENTS/ERROR_CODES.md#E0305) | wrong argument count | `type` | function expects {expected} argument(s), found {found} |
| [E0306](../../../AGENTS/ERROR_CODES.md#E0306) | argument type mismatch | `type` | `len` expects an array or slice, found `{type}` |
| [E0307](../../../AGENTS/ERROR_CODES.md#E0307) | return type mismatch | `type` | function must return a value of type `{type}` |
| [E0308](../../../AGENTS/ERROR_CODES.md#E0308) | cannot index value | `type` | value of type `{type}` cannot be indexed |
| [E0309](../../../AGENTS/ERROR_CODES.md#E0309) | index is not an integer | `type` | array index must be an integer, found `{type}` |
| [E0310](../../../AGENTS/ERROR_CODES.md#E0310) | unknown struct field | `type` | type `{type}` has no field `{name}` |
| [E0311](../../../AGENTS/ERROR_CODES.md#E0311) | misplaced try operator | `type` | `?` may only be used in a function returning `Result` or `Option` |
| [E0312](../../../AGENTS/ERROR_CODES.md#E0312) | loop control outside loop | `type` | loop control keyword used outside of a loop |
| [E0313](../../../AGENTS/ERROR_CODES.md#E0313) | condition is not bool | `type` | expected bool, found `{type}` |
| [E0314](../../../AGENTS/ERROR_CODES.md#E0314) | match arm type mismatch | `type` | match arms must have the same type |
| [E0315](../../../AGENTS/ERROR_CODES.md#E0315) | invalid assignment target | `type` | cannot assign to immutable binding `{name}` |
| [E0317](../../../AGENTS/ERROR_CODES.md#E0317) | range bound is not an integer | `type` | range bound must be an integer, found `{type}` |
| [E0320](../../../AGENTS/ERROR_CODES.md#E0320) | invalid layout attribute | `layout` | unknown, duplicate or malformed layout attribute |
| [E0321](../../../AGENTS/ERROR_CODES.md#E0321) | invalid alignment | `layout` | alignment is not a power of two or lowers the natural alignment |
| [E0322](../../../AGENTS/ERROR_CODES.md#E0322) | layout overflow or recursion | `layout` | struct layout size overflows 64-bit size or is recursive |
| [E0323](../../../AGENTS/ERROR_CODES.md#E0323) | field view bounds violation | `layout` | field view offset or size exceeds Bytes<N> bounds |
| [E0324](../../../AGENTS/ERROR_CODES.md#E0324) | implicit endian conversion | `type` | cannot implicitly convert between big-endian and native integers |
| [E0325](../../../AGENTS/ERROR_CODES.md#E0325) | packed struct in GPU resource | `layout` | packed struct cannot be used in a GPU resource |
| [E0326](../../../AGENTS/ERROR_CODES.md#E0326) | big-endian field in GPU resource | `layout` | big-endian type is not allowed in a GPU resource |
| [E0327](../../../AGENTS/ERROR_CODES.md#E0327) | invalid GPU layout | `layout` | GPU struct size, alignment or element declaration is invalid |
| [E0328](../../../AGENTS/ERROR_CODES.md#E0328) | constant array index out of bounds | `type` | array index {value} is out of bounds for length {length} |
| [E0329](../../../AGENTS/ERROR_CODES.md#E0329) | constant division by zero | `type` | constant division by zero in `/` or `%` |
| [E0330](../../../AGENTS/ERROR_CODES.md#E0330) | duplicate struct field initializer | `type` | field is specified more than once |
| [E0331](../../../AGENTS/ERROR_CODES.md#E0331) | constant expression overflow | `type` | constant expression overflows the integer type |
| [E0332](../../../AGENTS/ERROR_CODES.md#E0332) | constant shift amount out of range | `type` | shift amount is negative or at least the type bit width |
| [E0333](../../../AGENTS/ERROR_CODES.md#E0333) | conflicting borrow | `type` | cannot borrow or access a place while a conflicting borrow is active |
| [E0334](../../../AGENTS/ERROR_CODES.md#E0334) | invalid reference lifetime | `type` | reference does not live long enough |
| [E0335](../../../AGENTS/ERROR_CODES.md#E0335) | non-exhaustive when expression | `parse` | when expression must end with a `_ => value` fallback arm |
| [E0401](../../../AGENTS/ERROR_CODES.md#E0401) | non-exhaustive match | `strict` | non-exhaustive match, missing variants: {list} |
| [E0402](../../../AGENTS/ERROR_CODES.md#E0402) | unreachable match arm | `strict` | match arm is unreachable after a catch-all pattern |
| [E0403](../../../AGENTS/ERROR_CODES.md#E0403) | duplicate match arm | `strict` | duplicate match arm pattern |
| [E0404](../../../AGENTS/ERROR_CODES.md#E0404) | integer literal out of range | `strict` | integer literal `{text}` does not fit in `{type}` |
| [E0405](../../../AGENTS/ERROR_CODES.md#E0405) | unreachable statement | `strict` | unreachable statement after unconditional exit |
| [E0406](../../../AGENTS/ERROR_CODES.md#E0406) | missing return on a path | `strict` | function `{name}` may finish without returning a value |
| [E0411](../../../AGENTS/ERROR_CODES.md#E0411) | index not provably in bounds | `strict` | index may be outside the array bounds |
| [E0412](../../../AGENTS/ERROR_CODES.md#E0412) | unsafe integer arithmetic | `strict` | divisor of `/` may be zero |
| [E0413](../../../AGENTS/ERROR_CODES.md#E0413) | linear resource misuse | `strict` | resource is not released on every path |
| [E0414](../../../AGENTS/ERROR_CODES.md#E0414) | read before initialization | `strict` | variable is read before it is initialized |
| [E0415](../../../AGENTS/ERROR_CODES.md#E0415) | thread writes shared global | `strict` | thread worker writes a shared global directly |
| [E0416](../../../AGENTS/ERROR_CODES.md#E0416) | unchecked error result | `strict` | unchecked negative error status is used without validation |
| [E0417](../../../AGENTS/ERROR_CODES.md#E0417) | invalid reference storage or escape | `strict` | references cannot be stored in globals |
| [E0418](../../../AGENTS/ERROR_CODES.md#E0418) | network wait while lock is held | `strict` | network wait is not allowed while a lock is held |
| [E0419](../../../AGENTS/ERROR_CODES.md#E0419) | incomplete network send | `strict` | network send obligation is abandoned before completion |
| [E0420](../../../AGENTS/ERROR_CODES.md#E0420) | unjoined child task | `strict` | task is not joined on every path |
| [E0421](../../../AGENTS/ERROR_CODES.md#E0421) | unbounded allocation or buffer | `strict` | allocation size is not provably within the hard limit |
| [E0422](../../../AGENTS/ERROR_CODES.md#E0422) | missing network timeout | `strict` | network call has no timeout configured for this socket |
| [E0423](../../../AGENTS/ERROR_CODES.md#E0423) | kernel buffer still in flight | `strict` | buffer is still in flight in an asynchronous kernel operation |
| [E0424](../../../AGENTS/ERROR_CODES.md#E0424) | discarded boolean result | `strict` | boolean result is discarded without being used |
| [E0425](../../../AGENTS/ERROR_CODES.md#E0425) | unproven termination | `strict` | function is recursive or loop has no reachable `break` |
| [E0426](../../../AGENTS/ERROR_CODES.md#E0426) | stack frame over budget | `strict` | function stack frame exceeds the hard limit |
| [E0427](../../../AGENTS/ERROR_CODES.md#E0427) | abort mechanism in total function | `strict` | abort mechanism `assert` is not allowed in total functions |
| [E0428](../../../AGENTS/ERROR_CODES.md#E0428) | in-flight kernel handle or buffer reused | `strict` | buffer or kernel handle is used while an asynchronous operation is in flight |
| [E0429](../../../AGENTS/ERROR_CODES.md#E0429) | leaked linear resource | `strict` | freshly acquired resource is discarded without release |
| [E0430](../../../AGENTS/ERROR_CODES.md#E0430) | missing capability | `strict` | network, filesystem, global, or FFI operation requires a missing capability |
| [E0431](../../../AGENTS/ERROR_CODES.md#E0431) | capability constructor outside root | `strict` | capability constructor `cap_net` is only allowed in a trusted entry root |
| [E0432](../../../AGENTS/ERROR_CODES.md#E0432) | plain free of secret buffer | `strict` | secret buffer cannot be released with `mem_free` |
| [E0433](../../../AGENTS/ERROR_CODES.md#E0433) | secret data printed | `strict` | secret data cannot be printed or written to output |
| [E0434](../../../AGENTS/ERROR_CODES.md#E0434) | secret data compared or branched on | `strict` | comparison, branching, or division of secret data is not allowed |
| [E0435](../../../AGENTS/ERROR_CODES.md#E0435) | thread borrow conflict | `strict` | thread borrow of a parent local conflicts with another access |
| [E0436](../../../AGENTS/ERROR_CODES.md#E0436) | non-Send value sent to thread | `strict` | value passed to thread_spawn is not `Send` or `Sync` |
| [E0437](../../../AGENTS/ERROR_CODES.md#E0437) | catch-all in critical enum match | `strict` | critical enum match must name every variant explicitly |
| [E0438](../../../AGENTS/ERROR_CODES.md#E0438) | trait effect contract violated | `strict` | implementation of a pure or capability-limited trait uses forbidden effects |
| [E0439](../../../AGENTS/ERROR_CODES.md#E0439) | pure or total trait impl is unproven | `strict` | impl of a pure or total trait is recursive or uses an abort mechanism |
| [E0440](../../../AGENTS/ERROR_CODES.md#E0440) | invalid trait or impl | `frontend` | trait declaration or implementation is malformed, incomplete, or does not match its trait |
| [E0441](../../../AGENTS/ERROR_CODES.md#E0441) | arena pointer escapes | `strict` | pointer or reference to arena data escapes its arena lifetime |
| [E0442](../../../AGENTS/ERROR_CODES.md#E0442) | invalid arena budget | `strict` | arena capacity must be between 1 and 65536 bytes |
| [E0443](../../../AGENTS/ERROR_CODES.md#E0443) | unsatisfied trait bound | `frontend` | type does not implement the trait required by a generic bound |
| [E0444](../../../AGENTS/ERROR_CODES.md#E0444) | invalid static range | `parse` | invalid static range `{base}[{lo}..{hi}]` |
| [E0445](../../../AGENTS/ERROR_CODES.md#E0445) | value outside static range | `strict` | {subject} may fall outside the declared static range `{range}` |
| [E0446](../../../AGENTS/ERROR_CODES.md#E0446) | total arithmetic may overflow | `strict` | arithmetic in a total function may overflow |
| [E0447](../../../AGENTS/ERROR_CODES.md#E0447) | total function calls non-total function | `strict` | total function calls `{name}` which is not marked total |
| [E0448](../../../AGENTS/ERROR_CODES.md#E0448) | unproven index in total function | `strict` | cannot prove this index is within bounds in a total function |
| [E0449](../../../AGENTS/ERROR_CODES.md#E0449) | unsafe division in total function | `strict` | divisor of `/` may be zero in a total function |
| [E0450](../../../AGENTS/ERROR_CODES.md#E0450) | native FFI forbidden | `strict` | native FFI builtins `dll_open`, `dll_sym`, and `c_call` are forbidden in B-Plus code |
| [E0451](../../../AGENTS/ERROR_CODES.md#E0451) | mutex locked twice | `strict` | mutex is already locked in this scope |
| [E0452](../../../AGENTS/ERROR_CODES.md#E0452) | invalid stack limit attribute | `strict` | invalid `#[stack_limit(...)]` bound |
| [E0453](../../../AGENTS/ERROR_CODES.md#E0453) | mutex lock order violation | `strict` | mutexes are not acquired in strictly increasing rank order |
| [E0454](../../../AGENTS/ERROR_CODES.md#E0454) | unreachable plan state | `strict` | state `{name}` is unreachable from initial state `{initial}` |
| [E0455](../../../AGENTS/ERROR_CODES.md#E0455) | dead-end plan state | `strict` | state `{name}` has no outgoing transitions and is not marked `final` |
| [E0456](../../../AGENTS/ERROR_CODES.md#E0456) | unconditional always cycle | `strict` | unguarded `always` transition from `{from}` to `{to}` is part of a cycle |
| [E0457](../../../AGENTS/ERROR_CODES.md#E0457) | shadowed transition | `strict` | transition `{event}` in state `{state}` is shadowed by an earlier unguarded transition |
| [E0458](../../../AGENTS/ERROR_CODES.md#E0458) | impure transition guard | `strict` | guard of transition `{event}` in state `{state}` is impure |
| [E0459](../../../AGENTS/ERROR_CODES.md#E0459) | fire without reachable handler | `strict` | fire event `{event}` has no `on` handler in any reachable state |
| [E0460](../../../AGENTS/ERROR_CODES.md#E0460) | untrusted data reaches unsafe sink | `strict` | untrusted network data reaches `{name}` without validation |
| [E0461](../../../AGENTS/ERROR_CODES.md#E0461) | secret data sent over network | `strict` | secret data cannot be sent over the network |
| [E0462](../../../AGENTS/ERROR_CODES.md#E0462) | heap budget exceeded or unproven | `strict` | heap allocation exceeds or cannot be proven within the function's `#[heap_budget]` |
| [E0463](../../../AGENTS/ERROR_CODES.md#E0463) | local endpoint requires NetLocal | `strict` | outbound connection to a local or private endpoint requires `NetLocal` capability |
| [E0464](../../../AGENTS/ERROR_CODES.md#E0464) | secret-dependent branch or comparison | `strict` | secret-dependent {what} leaks timing information |
| [E0465](../../../AGENTS/ERROR_CODES.md#E0465) | nonce reused or not generated | `strict` | nonce buffer was not generated by `csprng_fill` or is reused after consumption |
| [E0466](../../../AGENTS/ERROR_CODES.md#E0466) | invalid hot-path or core-pinning attribute | `strict` | function has an invalid `#[pin_core(...)]` or `#[hot_path]` attribute or exceeds the hot-path stack budget |
| [E0467](../../../AGENTS/ERROR_CODES.md#E0467) | invalid state timeout | `strict` | state timeout must be a constant literal between 1 and 600000 milliseconds |
| [E0468](../../../AGENTS/ERROR_CODES.md#E0468) | non-finite float value | `strict` | floating-point literal, operation, or cast produces NaN or infinity |
| [E0469](../../../AGENTS/ERROR_CODES.md#E0469) | unsafe float operation in total function | `strict` | total float arithmetic, cast, or return may produce NaN, infinity, or an out-of-range integer |
| [E0470](../../../AGENTS/ERROR_CODES.md#E0470) | missing or invalid test provider | `strict` | test requires a capability or test control that its `provide` block does not cover |
| [E0501](../../../AGENTS/ERROR_CODES.md#E0501) | unresolved declaration in lowering | `hir` | `{name}` has no resolved declaration |
| [E0502](../../../AGENTS/ERROR_CODES.md#E0502) | invalid integer literal in lowering | `hir` | integer literal `{text}` cannot be parsed |
| [E0503](../../../AGENTS/ERROR_CODES.md#E0503) | unknown field in lowering | `hir` | field `{name}` was not found on the struct |
| [E0504](../../../AGENTS/ERROR_CODES.md#E0504) | unknown enum variant in lowering | `hir` | enum variant `{name}` was not found |
| [E0510](../../../AGENTS/ERROR_CODES.md#E0510) | non-exhaustive match | `strict` | non-exhaustive match: missing pattern: {pattern} |
| [E0511](../../../AGENTS/ERROR_CODES.md#E0511) | unproven decreases clause | `strict` | total function has loops or recursion without a provable `decreases` measure |
| [E0512](../../../AGENTS/ERROR_CODES.md#E0512) | contract not satisfied | `strict` | `requires` or `ensures` contract is not provably satisfied |
| [E0513](../../../AGENTS/ERROR_CODES.md#E0513) | effect promise violated | `strict` | function declared `pure`, `#[no_alloc]`, or `#[no_io]` performs a forbidden effect |
| [E0514](../../../AGENTS/ERROR_CODES.md#E0514) | ignored must-use value | `strict` | return value of a must-use function, Result/Option, or status builtin is ignored |
| [E0515](../../../AGENTS/ERROR_CODES.md#E0515) | unsafe construct forbidden | `strict` | raw pointer or `unsafe` identifier is forbidden by `#![forbid(unsafe)]` |
| [E0520](../../../AGENTS/ERROR_CODES.md#E0520) | heap allocation outside init_alloc or repeated | `strict` | allocation inside `{name}` is forbidden: mem_alloc is allowed only once in an #[init_alloc] function |
| [E0521](../../../AGENTS/ERROR_CODES.md#E0521) | runtime bounds check in loop | `strict` | cannot prove this index is within bounds inside a loop; runtime BoundsCheck is forbidden |
| [E0522](../../../AGENTS/ERROR_CODES.md#E0522) | unaligned buffer in hot, GPU, or SIMD code | `strict` | struct `{name}` participates in hot-path, GPU, or SIMD work but is not 64-byte aligned |
| [E0523](../../../AGENTS/ERROR_CODES.md#E0523) | unclear call or parameter style | `strict` | call to `{name}` with {count} arguments must use named arguments `param: value` |
| [E0524](../../../AGENTS/ERROR_CODES.md#E0524) | hot-path function is not vectorized | `mir` | function `{name}` is marked #[hot_path] but MIR optimization produced no vectorized instruction (no u8x16/u8x32/BitPlane<256> operation and no auto-vectorized or tiled loop) |
| [E0525](../../../AGENTS/ERROR_CODES.md#E0525) | test without a real assertion | `strict` | test `{name}` has no assert checks |
| [E0526](../../../AGENTS/ERROR_CODES.md#E0526) | stub function ignores parameters | `strict` | function `{name}` is a stub: it ignores every parameter and returns a literal constant |
| [E0527](../../../AGENTS/ERROR_CODES.md#E0527) | ignored return value or masked error | `strict` | return value of a non-void function call is ignored |
| [E0528](../../../AGENTS/ERROR_CODES.md#E0528) | hardcoded test constant | `strict` | comparison against test constant `{constant}` looks hardcoded to inline test data |
| [E0529](../../../AGENTS/ERROR_CODES.md#E0529) | test survives degenerate mutation | `strict` | test `{name}` survived a degenerate mutation: return -> constant, inverted comparison, or zero loop step |
| [E0530](../../../AGENTS/ERROR_CODES.md#E0530) | bloated magic allocation without a size formula | `strict` | allocation `{call}` is a magic bloat constant without a size formula |
| [E0531](../../../AGENTS/ERROR_CODES.md#E0531) | copy-paste or duplicated function body | `strict` | copy-paste detected: the same statement block repeats 3 times in a row or a function body is duplicated |
| [E0532](../../../AGENTS/ERROR_CODES.md#E0532) | parameter has no real dataflow use | `strict` | parameter `{name}` of `{function}` has no real dataflow into the result or memory state |
| [E0533](../../../AGENTS/ERROR_CODES.md#E0533) | cast hack or unproven narrowing cast | `strict` | chained cast detected: multi-step type laundering is forbidden |
| [E0534](../../../AGENTS/ERROR_CODES.md#E0534) | magic number in logic or indexing | `strict` | magic number `{literal}` in {place} must be a named constant |
| [E0535](../../../AGENTS/ERROR_CODES.md#E0535) | spaghetti control flow exceeds depth or complexity limit | `strict` | function `{name}` nests control flow {depth} levels deep (limit 3) or exceeds cyclomatic complexity 12 |
| [E0536](../../../AGENTS/ERROR_CODES.md#E0536) | empty branch body | `strict` | empty branch body in {place} is forbidden |
| [E0537](../../../AGENTS/ERROR_CODES.md#E0537) | hidden copy of a large aggregate | `strict` | parameter copies a value larger than 32 bytes; pass a view, slice, or reference instead |
| [E0538](../../../AGENTS/ERROR_CODES.md#E0538) | hot struct cache-line layout is ragged | `strict` | hot struct `{name}` is {size} bytes: {reason} |
| [E0539](../../../AGENTS/ERROR_CODES.md#E0539) | var is mutable without a real mutation | `strict` | `var` binding is never mutated; declare it with immutable `let` instead |
| [E0540](../../../AGENTS/ERROR_CODES.md#E0540) | constant name repeats its numeric value | `strict` | constant `{name}` only repeats its numeric value `{value}` |
| [E0541](../../../AGENTS/ERROR_CODES.md#E0541) | garbage identifier name | `strict` | garbage {role} name `{name}` is forbidden |
| [E0542](../../../AGENTS/ERROR_CODES.md#E0542) | dead single-use local constant | `strict` | local constant `{name}` is used fewer than 2 times |
| [E0543](../../../AGENTS/ERROR_CODES.md#E0543) | fake parameter use | `strict` | neutral operation on a parameter is a fake use; remove the parameter or use it for real dataflow |
| [E0544](../../../AGENTS/ERROR_CODES.md#E0544) | function body exceeds length limit | `strict` | function `{name}` body has {lines} statement lines (limit 50) |
| [E0545](../../../AGENTS/ERROR_CODES.md#E0545) | unbounded while loop | `strict` | unbounded while loop has no explicit fuse counter against a named constant |
| [E0546](../../../AGENTS/ERROR_CODES.md#E0546) | magic string literal in logic | `strict` | magic string literal "{literal}" in logic must be a named constant |
| [E0547](../../../AGENTS/ERROR_CODES.md#E0547) | boolean trap parameter | `strict` | function `{name}` has boolean parameter `{parameter}` in a multi-argument signature |
| [E0548](../../../AGENTS/ERROR_CODES.md#E0548) | allocation inside loop | `strict` | allocation or string concat `{name}` inside a loop is forbidden |
| [E0549](../../../AGENTS/ERROR_CODES.md#E0549) | silent error fallback stub | `strict` | error branch returns a silent stub literal (0, "", or false) |
| [E0550](../../../AGENTS/ERROR_CODES.md#E0550) | parameter bloat | `strict` | function `{name}` has {count} parameters (limit 5) |
| [E0551](../../../AGENTS/ERROR_CODES.md#E0551) | accidental quadratic nested loop | `strict` | nested loop creates accidental quadratic work |
| [E0552](../../../AGENTS/ERROR_CODES.md#E0552) | ambiguous unit constant | `strict` | constant `{name}` carries `{word}` but has no measurement unit suffix |
| [E0553](../../../AGENTS/ERROR_CODES.md#E0553) | unproven division denominator | `strict` | division or remainder by a variable denominator is not proven nonzero |
| [E0554](../../../AGENTS/ERROR_CODES.md#E0554) | trivial test input | `strict` | test array input has {count} elements; use at least 4 varied values |
| [E0555](../../../AGENTS/ERROR_CODES.md#E0555) | manual buffer offset arithmetic | `strict` | manual buffer offset arithmetic is forbidden; use a cursor struct (PacketWriter/ByteReader) |
| [E0556](../../../AGENTS/ERROR_CODES.md#E0556) | overflow-prone bounds check | `strict` | overflow-prone bounds check adds offsets; use a subtraction guard (capacity - position >= length) |
| [E0557](../../../AGENTS/ERROR_CODES.md#E0557) | unchecked write without capacity guard | `strict` | call to `{name}` has no preceding `*_ensure` capacity guard in this function |
| [E0558](../../../AGENTS/ERROR_CODES.md#E0558) | identical if/else branches | `strict` | identical `if` and `else` branches are forbidden |
| [E0559](../../../AGENTS/ERROR_CODES.md#E0559) | non-intrinsic checked arithmetic | `strict` | `{name}` uses {kind} instead of a direct native checked or saturating intrinsic call |
| [E0560](../../../AGENTS/ERROR_CODES.md#E0560) | missing loop tail guard | `strict` | step-limited `while` loop on `{index}` and `{step}` has no residual tail guard after the loop |
| [E0561](../../../AGENTS/ERROR_CODES.md#E0561) | loop-invariant branch or mutation | `strict` | loop-invariant branch or mutation inside a loop must be hoisted before the loop |
| [E0562](../../../AGENTS/ERROR_CODES.md#E0562) | excessive blank lines | `strict` | consecutive blank lines or a blank line before closing `}` is forbidden |
| [E0563](../../../AGENTS/ERROR_CODES.md#E0563) | socket configuration or fixed chunking inside network loop | `strict` | socket configuration or constant cursor increment inside a network loop is forbidden |
| [E0564](../../../AGENTS/ERROR_CODES.md#E0564) | unconditional idle counter in network loop | `strict` | idle/progress fuse counter `{name}` is incremented unconditionally in a network loop |
| [E0565](../../../AGENTS/ERROR_CODES.md#E0565) | hand-written IPv4 mask or missing upper bound | `strict` | hand-written IPv4 bit mask or IPv4 range check without upper bound is forbidden |
| [E0566](../../../AGENTS/ERROR_CODES.md#E0566) | missing buffer address validation before I/O | `strict` | call to `{name}` passes a buffer address without a preceding `buf_addr != 0` validation |
| [E0567](../../../AGENTS/ERROR_CODES.md#E0567) | ambiguous socket EOF handling | `strict` | `{name} == 0` (EOF) branch must return or break immediately instead of continuing the network loop |
| [E0568](../../../AGENTS/ERROR_CODES.md#E0568) | signed address comparison | `strict` | signed address validity comparison with zero is forbidden; use `addr == 0` or `addr != 0` |
| [E0569](../../../AGENTS/ERROR_CODES.md#E0569) | unmasked right shift on signed i64 | `strict` | right shift on signed i64 without a bit mask or proven non-negative value is forbidden |
| [E0570](../../../AGENTS/ERROR_CODES.md#E0570) | unproven left shift of a variable | `strict` | left shift of a variable has no proven `0 <= value <= MAX_FOR_BITS` range bound |
| [E0571](../../../AGENTS/ERROR_CODES.md#E0571) | repeated struct literal | `strict` | struct literal `{name}` is repeated 3 or more times in one function; extract a pure constructor |
| [E0572](../../../AGENTS/ERROR_CODES.md#E0572) | duplicated validator predicate | `strict` | condition duplicates the predicate of a `*_is_valid(...) -> bool` function; call the validator instead |
| [E0573](../../../AGENTS/ERROR_CODES.md#E0573) | non-ASCII character in code or identifier | `strict` | non-ASCII character outside string/char literals and comments is forbidden |
| [E0574](../../../AGENTS/ERROR_CODES.md#E0574) | unsafe numeric parser accumulation | `strict` | raw `* 10` / `+ digit` accumulation or non-digit `break` in a numeric parser is forbidden |
| [E0575](../../../AGENTS/ERROR_CODES.md#E0575) | CSPRNG failure fallback | `strict` | CSPRNG failure path must immediately return an empty/error value |
| [E0576](../../../AGENTS/ERROR_CODES.md#E0576) | leaked local allocation | `strict` | local allocation is not freed or ownership-transferred on every return path |
| [E0577](../../../AGENTS/ERROR_CODES.md#E0577) | unvalidated delimiter concatenation | `strict` | `str_concat` with a delimiter literal requires prior `str_find_byte(...) < 0` validation of each input |
| [E0578](../../../AGENTS/ERROR_CODES.md#E0578) | duplicated concrete trait impls | `strict` | 2 or more concrete impls `Trait for Wrapper<Concrete>` have identical bodies; use one generic impl |
| [E0579](../../../AGENTS/ERROR_CODES.md#E0579) | pointer/length constructor without guard | `strict` | `*_new`/`*_iter`/`*_view` constructor does not validate `len <= 0 \|\| ptr == null` before storing |
| [E0580](../../../AGENTS/ERROR_CODES.md#E0580) | trailing semicolon on statement | `strict` | trailing `;` on a statement is forbidden in B-Plus |
| [E0581](../../../AGENTS/ERROR_CODES.md#E0581) | MMIO access without validator call | `strict` | hardware/MMIO access function must call its matching `*_valid` validator inside the operation |
| [E0582](../../../AGENTS/ERROR_CODES.md#E0582) | tautological absolute-limit bounds check | `strict` | tautological bounds check against an absolute type limit (`x < I64_MIN`, `x > I64_MAX`, `x >= I64_MIN`, `x <= I64_MAX`) |
| [E0583](../../../AGENTS/ERROR_CODES.md#E0583) | bare zero return on read validation failure | `strict` | `*_read` function returns bare `0` on a validation-failure path where 0 is a valid value |
| [E0584](../../../AGENTS/ERROR_CODES.md#E0584) | parallel_batch shared mutation or mutable shared data | `strict` | parallel_batch shared data must be immutable; pass read-only `&T` shared state and keep mutable buffers in isolated per-worker scratch |
| [E0601](../../../AGENTS/ERROR_CODES.md#E0601) | invalid BIR place or block | `bir` | assignment target is not a place |
| [E0602](../../../AGENTS/ERROR_CODES.md#E0602) | out-of-range BIR register or block | `bir` | uses out-of-range register {index} |
| [E0603](../../../AGENTS/ERROR_CODES.md#E0603) | unsupported construct in BIR | `bir` | `{construct}` is not supported by BIR lowering yet |
| [E0604](../../../AGENTS/ERROR_CODES.md#E0604) | loop control outside loop in BIR | `bir` | `{keyword}` appears outside a loop |
| [E0701](../../../AGENTS/ERROR_CODES.md#E0701) | invalid MIR lowering | `mir` | index projection applied to a non-array value |
| [E0702](../../../AGENTS/ERROR_CODES.md#E0702) | out-of-range MIR id | `mir` | uses out-of-range virtual register {index} |

## See also

- [Language reference](README.md)
- [Functions](functions.md)
- [Complete error catalogue](../../../AGENTS/ERROR_CODES.md)
- [Compiler architecture and stages](../../../AGENTS/ARCHITECTURE.md)
