# METAL: regular code

METAL is the domain for functions, variables, structs, pointers, and control
flow. Unlike PLAN, there is no state machine: execution starts at `main` and
runs top to bottom. The GPU side (`pipeline`, HLSL generation) also belongs to
METAL; there is no separate GPU domain.

## Minimal program

```b+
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
| Structs (WIP) | [structs-enums.md](structs-enums.md) |
| Arrays (WIP) | [collections.md](collections.md) |

## Example: Fibonacci

```b+
fn fib(n: i64) -> i64 {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

fn main() {
    print_i64(fib(10))
}
```

## Example: FizzBuzz

```b+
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
