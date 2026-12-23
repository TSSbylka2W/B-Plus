use crate::emitter_tests::ir;

#[test]
fn mem_find_pattern_uses_vector_scan_runtime() {
    let text = ir("fn main() {\n\
        let found: i64 = mem_find_pattern(\"the quick brown fox\" as i64, 19, \"quick\" as i64, 5)\n\
        print_i64(found)\n\
    }\n");
    assert!(
        text.contains(
            "define fastcc i64 @bpc_rt_mem_find_pattern(ptr %a0, i64 %a1, ptr %a2, i64 %a3)"
        ),
        "{text}"
    );
    assert!(text.contains("icmp eq <32 x i8>"), "{text}");
    assert!(text.contains("bitcast <32 x i1>"), "{text}");
    assert!(text.contains("@llvm.cttz.i64"), "{text}");
    assert!(text.contains("ret i64 -1"), "{text}");
}
