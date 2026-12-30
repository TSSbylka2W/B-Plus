# METAL: regular code

## 1. Definition

METAL is the domain of functions, variables, types, structs, pointers and
control flow. There is no state machine: execution starts at `main` and runs
top to bottom. The GPU side (`#[gpu]` kernels and `pipeline`) also belongs to
METAL; there is no separate GPU domain.

```bplus
fn main() {
    print("Hello, B-Plus\n")
}
```

## 2. Domain contents

| Topic | Document |
|-------|----------|
| Variables and assignments | [variables.md](variables.md) |
| Types and literals | [types.md](types.md) |
| Operators | [operators.md](operators.md) |
| `if`, `while`, `for`, `match`, `when` | [control-flow.md](control-flow.md) |
| Functions, `extern fn`, generics, async, comptime | [functions.md](functions.md) |
| Structs, enums, views | [structs-enums.md](structs-enums.md) |
| Arrays and slices | [collections.md](collections.md) |

## 3. Examples

### 3.1. Fibonacci

```bplus
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

fn main() {
    print_i64(fib(10))
}
```

Recursion outside `#[total]` requires `#[depth(N)]` (`1 ≤ N ≤ 4096`),
otherwise `E0425`. See [functions.md](functions.md).

### 3.2. FizzBuzz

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

## 4. Relation to PLAN

One file may contain both domains; the compiler classifies a declaration by
its kind: `state` is PLAN, `fn` and `pipeline` are METAL. See
[plan.md](plan.md).

## 5. Stage 9: unified pipeline

`state`, `pipeline`, `fn` and METAL code pass through one strict checker
`bpc-strict`; executable `fn`/`state` use the common backend
`HIR → BIR → MIR → native/LLVM`, while `pipeline` lowers to HIR descriptors
of resources and passes for GPU/HLSL.

Invariants:

- static ranges `i64[0..N]`, `#[total]`, `decreases`, `requires`/`ensures`,
  `#[must_use]`, `#![forbid(unsafe)]` are checked inside `state` (variables,
  `entry`/`exit`, transition bodies and guards) and inside `pipeline`;
- assignments to state variables are checked against the declared range
  (`E0445`); a transition guard refines the range for its body;
- `pipeline.passes` are `#[no_alloc]` by default: `mem_alloc` or a transitively
  allocating function fails with `E0513`; resource setup and ordinary functions
  may allocate; exceeding the stack budget in a resource/pass is `E0426`;
- relational analysis remembers `if a < b`, `a <= b` and derives bounds for
  `b - a` without manual contracts; assigning either variable drops the
  relation;
- `state` lowers to an executable HIR/BIR/MIR state machine carrying proven
  ranges, `total` and buffer `noalias` metadata into LLVM IR (`noalias`,
  `!alias.scope`);
- counted loops (`while i > 0 { i -= 1 }`, `while i < n { i += 1 }`) infer a
  linear `decreases` measure automatically; recursive `#[total]` functions
  require an explicit `decreases(...)`.

Reference: `examples/stage9_unified.bplus` (native and `emit-llvm`).

## 6. GPU in METAL: `#[gpu]` and `pipeline`

- `#[gpu] fn name(args...)` is a compute kernel. Such functions lower through
  MIR to PTX (`bpc ptx`, defaults `.version 8.8`, `.target sm_120`, flag
  `--sm`) and SPIR-V (`bpc spirv`, version 1.5, `GLCompute`,
  `--local-size X,Y,Z`, default `64,1,1`). PTX/SPIR-V expose `gpu_*` builtins
  (work-item/block/grid identifiers, `gpu_barrier`, `f32` math, `gpu_popc`,
  `gpu_dp4a`, `gpu_atomic_add_i64`/`gpu_atomic_add_f32`/`gpu_atomic_cas_i64`)
  and `parallel_batch(count, workers, shared, scratch_bytes, step)`.
- `pipeline` is a graph of passes and resources (`input`/`transient`/`output`/
  `texture*`/`structured`/`rwstructured`) and lowers to `HirPipeline` and HLSL
  (`bpc hlsl`: `Texture2D`/`RWTexture2D` with `tN`/`uN`, `StructuredBuffer`/
  `RWStructuredBuffer`, `[numthreads]`, `#include
  "/Engine/Public/Platform.ush"`).
- GPU resource structs must be `#[repr(C)]` with natural/HLSL layout, without
  `#[packed]` (`E0325`) or `#[align]` (`E0327`); a top-level structured-buffer
  element has a non-zero size divisible by 16 bytes (`E0327`). Big-endian
  fields are rejected in GPU structs.
- The language also provides SIMD vectors `Simd<T,N>`/`TxN` (see
  [types.md](types.md)); their operations and builtins `simd_max`/
  `simd_cmpeq`/`simd_movemask`/`simd_reduce_max` work in `#[gpu]` kernels too
  (warp/subgroup).

```bplus
#[gpu]
fn scale(input: *u64, output: *u64, count: i64[0..64]) {
    let id: i64 = gpu_global_id()
    if id < count {
        output[id] = input[id] + 1
    }
}
```

Why: one MIR pipeline and one set of builtins provide portable kernels
(NVIDIA PTX, Vulkan SPIR-V, HLSL) without a separate GPU language; layout is
checked before code generation, so buffers need no conversion.

## 7. Bare metal (freestanding)

`--freestanding` (or `--target x86_64-none`) disables syscalls, imports and the
PE/ELF runtime. Available: `asm!`/privileged intrinsics, typed MMIO
(`std/mmio.bplus`), `#[stack_limit(N)]` and non-syscall builtins (arithmetic,
memory/arenas, atomics, `mmio_*`). `--flat` emits a flat binary, `--base` sets
the load address, `--entry` selects the entry function. Example:
`examples/freestanding_kernel.bplus`.
