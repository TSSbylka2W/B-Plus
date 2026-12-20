use crate::emitter_tests::ir;

#[test]
fn attaches_loop_vectorize_and_interleave_metadata() {
    let text = ir("fn sum(n: i64) -> i64 {\n\
         var acc: i64 = 0\n\
         for i in 0..n { acc = acc + i }\n\
         return acc\n\
         }\n\
         fn main() { print_i64(sum(8)) }\n");
    assert!(text.contains(", !llvm.loop !"), "{text}");
    assert!(
        text.contains("!\"llvm.loop.vectorize.enable\", i1 true"),
        "{text}"
    );
    assert!(
        text.contains("!\"llvm.loop.interleave.count\", i32 4"),
        "{text}"
    );
}

#[test]
fn emits_dereferenceable_for_fixed_size_reference_params() {
    let text = ir("fn fill(buf: &mut [8]u8) {\n\
         buf[0] = 7\n\
         }\n\
         fn main() {\n\
         var raw: [8]u8 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
         fill(&mut raw)\n\
         print_i64(raw[0] as i64)\n\
         }\n");
    assert!(text.contains("dereferenceable(8)"), "{text}");
}

#[test]
fn keeps_mul_and_shift_overflow_flags_from_ranges() {
    let text = ir("fn mix(x: i64[0..32], y: i64[0..32]) -> i64[0..2048] {\n\
         let p = x * y\n\
         let q = p << 1\n\
         return q + y\n\
         }\n\
         fn main() { print_i64(mix(3, 7)) }\n");
    assert!(text.contains("mul nuw nsw i64"), "{text}");
    assert!(text.contains("shl nuw nsw i64"), "{text}");
}
