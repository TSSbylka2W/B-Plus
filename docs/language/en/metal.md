# METAL: regular code

METAL is the domain for functions, variables, structs, pointers, and control
flow. Unlike PLAN, there is no state machine: execution starts at `main` and
runs top to bottom. The GPU side (`pipeline`, HLSL generation) also belongs to
METAL; there is no separate GPU domain.

## Minimal program

```bplus
fn main() {
    print("Hello, B+\n")
}
```

## Contents

| Topic | Document |
|-------|----------|
| Variables and assignments | [variables.md](variables.md) |
| Types and literals | [types.md](types.md) |
| Operators | [operators.md](operators.md) |
| `if`, `while`, `for` | [control-flow.md](control-flow.md) |
| Functions and `extern fn` | [functions.md](functions.md) |
| Structs | [structs-enums.md](structs-enums.md) |
| Arrays | [collections.md](collections.md) |

## Example: Fibonacci

```bplus
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

fn main() {
    print_i64(fib(10))
}
```

## Example: FizzBuzz

```bplus
fn main() {
    for i = 1; i <= 15; i = i + 1 {
        if i % 15 == 0 {
            print("FizzBuzz\n")
        } else if i % 3 == 0 {
            print("Fizz\n")
        } else if i % 5 == 0 {
            print("Buzz\n")
        } else {
            print_i64(i)
        }
    }
}
```

## Relation to PLAN

One file may declare both domains. The compiler classifies a declaration by
its kind: `state` belongs to PLAN, `fn` belongs to METAL.

See [PLAN](plan.md).

## Stage 9: unified pipeline

`fn`, `state`, `pipeline` and METAL code share one `bpc-strict` verifier;
executable `fn`/`state` code uses the common backend (HIR → BIR → MIR →
native/LLVM), while `pipeline` lowers to typed HIR resource/pass descriptors for
GPU/HLSL:

- static ranges `i64[0..N]`, `#[total]`, `decreases`, `requires`/`ensures`,
  `#[must_use]` and `#![forbid(unsafe)]` are checked inside `state` variables,
  `entry`/`exit`, transition bodies/guards and inside `pipeline` declarations;
  state-variable assignments are checked against their declared range (`E0445`)
  and a transition guard refines that range for the transition body;
- `pipeline.passes` are `#[no_alloc]` by default: calling `mem_alloc` or a
  function that transitively allocates fails with `E0513`; resource setup and
  ordinary functions may still allocate, while exceeding the stack budget in a
  resource or pass fails with `E0426`;
- relational analysis remembers `if a < b` / `a <= b` constraints and derives
  bounds for `b - a` without manual contracts; assigning either variable drops
  the relation;
- `state` declarations lower to an executable HIR/BIR/MIR state machine carrying
  proven ranges, `total` and buffer `noalias` metadata into LLVM IR (`noalias`,
  `!alias.scope`);
- counted loops (`while i > 0 { i -= 1 }`, `while i < n { i += 1 }`) infer a
  linear `decreases` measure automatically, while recursive `#[total]`
  functions still require an explicit `decreases(...)` clause.

Reference example: `examples/stage9_unified.bplus` (verified in native and
`emit-llvm` modes).

## Bare metal (freestanding)

`--freestanding` (or `--target x86_64-none`) disables syscalls, imports and the
PE/ELF runtime: `asm!`/privileged intrinsics, typed MMIO (`std/mmio.bplus`),
`#[stack_limit(N)]` and non-syscall builtins (arithmetic, memory/arenas,
atomics, `mmio_*`) remain available. `--flat` emits a flat binary, `--base` sets
the load address and `--entry` selects the entry function. Example:
`examples/freestanding_kernel.bplus`.
