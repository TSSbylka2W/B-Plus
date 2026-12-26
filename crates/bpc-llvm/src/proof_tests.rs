use crate::emit_with_triple;
use crate::emitter_tests::{ir, lower};

#[test]
fn marks_internal_functions_and_calls_fastcc() {
    let text = ir("#[secret]\n\
         fn helper(x: i64) -> i64 { return x * 3 + 1 }\n\
         fn main() { print_i64(helper(5)) }\n");
    assert!(
        text.contains("define internal fastcc noundef i64 @fn_"),
        "{text}"
    );
    assert!(text.contains("call fastcc i64 @fn_"), "{text}");
}

#[test]
fn leaves_address_taken_functions_on_default_cc() {
    let text = ir("fn inc(x: i64) -> i64 { return x + 1 }\n\
         #[secret]\n\
         fn apply(f: fn(i64) -> i64, x: i64) -> i64 { return f(x) }\n\
         fn main() { print_i64(apply(inc, 4)) }\n");
    assert!(text.contains("call fastcc i64 @fn_"), "{text}");
    let default_user = text.lines().any(|line| {
        line.starts_with("define ") && line.contains("@fn_") && !line.contains("fastcc")
    });
    assert!(default_user, "{text}");
}

#[test]
fn passes_fieldless_enum_by_value_not_pointer() {
    let text = ir("enum Mode { Off, On }\n\
         #[secret]\n\
         fn is_on(mode: Mode) -> bool {\n\
             match mode {\n\
                 Mode.Off => { return false }\n\
                 Mode.On => { return true }\n\
             }\n\
         }\n\
         fn main() {\n\
             if is_on(Mode.On) {\n\
                 print_i64(1)\n\
             } else {\n\
                 print_i64(0)\n\
             }\n\
         }\n");
    assert!(
        text.contains("define internal fastcc noundef i64 @fn_"),
        "{text}"
    );
    assert!(text.contains("(i64 noundef %p0)"), "{text}");
    assert!(!text.contains("ptr nonnull %p0"), "{text}");
    assert!(!text.contains("inttoptr"), "{text}");
    assert!(!text.contains("ptrtoint"), "{text}");
}

#[test]
fn keeps_indirect_call_when_function_pointer_variable_is_reassigned() {
    let text = ir("fn first(x: i64) -> i64 { return x + 1 }\n\
         fn second(x: i64) -> i64 { return x + 2 }\n\
         fn pick(flag: i64, x: i64) -> i64 {\n\
         var f: fn(i64) -> i64 = first\n\
         if flag != 0 { f = second }\n\
         return f(x)\n\
         }\n\
         fn main() { print_i64(pick(read_i64(), read_i64())) }\n");
    assert!(text.contains("call i64 %"), "{text}");
}

#[test]
fn assumes_param_and_call_return_ranges() {
    let text = ir("#[secret]\n\
         #[total]\n\
         fn bounded(x: i64[0..32]) -> i64[1..33] { return x + 1 }\n\
         fn main() { print_i64(bounded(3)) }\n");
    assert!(text.contains("declare void @llvm.assume(i1)"), "{text}");
    assert!(
        text.matches("call void @llvm.assume(i1").count() >= 2,
        "{text}"
    );
    assert!(text.contains("icmp sge i64"), "{text}");
    assert!(text.contains("icmp sle i64"), "{text}");
}

#[test]
fn emits_aligned_heap_allocations_for_host_target() {
    let text = ir("fn main() {\n\
         let n: i64 = read_i64()\n\
         if n > 0 && n <= 64 {\n\
             let p: i64 = mem_alloc(n)\n\
             if p != 0 { mem_free(p) }\n\
         }\n\
         }\n");
    assert!(
        text.contains("define fastcc align 16 noalias ptr @bpc_rt_mem_alloc(i64"),
        "{text}"
    );
    assert!(
        text.contains("call fastcc align 16 noalias ptr @bpc_rt_mem_alloc(i64"),
        "{text}"
    );
    assert!(text.contains("declare ptr @bpc_c_alloc(i64)"), "{text}");
    assert!(text.contains("declare void @bpc_c_free(ptr)"), "{text}");
}

#[test]
fn aligned_allocator_matches_target_triple() {
    let program = lower(
        "fn main() {\n\
         let n: i64 = read_i64()\n\
         let m: i64 = read_i64()\n\
         if n > 0 && n <= 64 && m > 0 && m <= 64 {\n\
             let p: i64 = mem_alloc(n)\n\
             let q: i64 = mem_alloc_zeroed(m)\n\
             if p != 0 { mem_free(p) }\n\
             if q != 0 { mem_free(q) }\n\
         }\n\
         }\n",
    );
    let linux = match emit_with_triple(&program, "x86_64-unknown-linux-gnu") {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    };
    assert!(linux.contains("declare ptr @bpc_c_alloc(i64)"), "{linux}");
    assert!(
        linux.contains("declare ptr @bpc_c_alloc_zeroed(i64)"),
        "{linux}"
    );
    assert!(linux.contains("declare void @bpc_c_free(ptr)"), "{linux}");
    assert!(!linux.contains("@malloc("), "{linux}");
    assert!(!linux.contains("@calloc("), "{linux}");
    let windows = match emit_with_triple(&program, "x86_64-pc-windows-gnu") {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    };
    assert!(
        windows.contains("declare ptr @bpc_c_alloc(i64)"),
        "{windows}"
    );
    assert!(
        windows.contains("declare ptr @bpc_c_alloc_zeroed(i64)"),
        "{windows}"
    );
    assert!(
        windows.contains("declare void @bpc_c_free(ptr)"),
        "{windows}"
    );
    assert!(!windows.contains("_aligned_malloc"), "{windows}");
    assert!(!windows.contains("@malloc("), "{windows}");
    assert!(!windows.contains("@calloc("), "{windows}");
}

#[test]
fn vector_pointer_destination_does_not_rename_ssa_value() {
    let source = "fn main() {\n\
        var raw: [32]u8 = [0; 32]\n\
        var plane: BitPlane<256> = raw as BitPlane<256>\n\
        var i: i64 = 0\n\
        while i < 4 {\n\
        plane = ~plane\n\
        plane = plane ^ ~plane\n\
        i += 1\n\
        }\n\
        let bytes: [32]u8 = plane as [32]u8\n\
        print_i64(bytes[0] as i64)\n\
        }\n";
    let text = ir(source);
    for line in text.lines() {
        let Some((_, rest)) = line.split_once(" = phi ") else {
            continue;
        };
        for incoming in rest.split('[').skip(1) {
            let Some(value) = incoming.split(',').next().map(str::trim) else {
                continue;
            };
            if !value.starts_with('%') || value == "%poison" {
                continue;
            }
            let defined = text.contains(&format!("  {value} = "));
            assert!(defined, "undefined phi incoming {value}\n{text}");
        }
    }
}
