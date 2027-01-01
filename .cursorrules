# B-Plus project rules

## Правило: Debug -> PE, Release -> LLVM-полировщик (обязательно)
1. Debug / Fast-Dev / opt-twist fast-loop: B+ -> MIR (OptHemisphere) -> нативный PE-бэкенд
   (compile_pe_bench, сборка за миллисекунды).
2. Release (--release) / финальная верификация наград: B+ -> MIR (OptHemisphere) -> LLVM
   (-O3 + target-cpu=native) как обязательный финальный полировщик. Профиль bpc build: debug = PE,
   --release = OptHemisphere + LLVM. В opt-twist предусмотрен режим --target-llvm (замер после LLVM).
3. Защита решений OptHemisphere в LLVM IR: если MIR-пасс развернул цикл (force_unroll) или
   векторизовал блок (lanes > 1), на этот цикл вешаются метаданные llvm.loop.vectorize.disable и
   llvm.loop.unroll.disable; LLVM только раскладывает физические регистры и чистит мелкий мусор.
4. opt_unroll (Multi-Accumulator Unroll, K=4 для Add/Xor/Or/And/Mul) включается ручкой
   OptimizeOptions::FORCE_UNROLL (8-я ручка OptHemisphere); веса: MAGIC OPT2, FLAT_LEN=489 f32.