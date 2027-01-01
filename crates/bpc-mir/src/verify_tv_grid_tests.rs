use crate::opt_stage5_tests::lower_raw;
use crate::validate_translation;

fn mutate_constant(source: &str, from: u64, to: u64) -> crate::MirProgram {
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        for block in &mut function.blocks {
            for instr in &mut block.instrs {
                if let crate::MirInstr::Const {
                    value: crate::MirConst::Int(bits),
                    ..
                } = instr
                    && *bits == from
                {
                    *bits = to;
                }
            }
        }
    }
    program
}

#[test]
fn grid_translation_accepts_identical_gpu_kernel() {
    let source = "#[gpu]\nfn fill(out: *i64) {\n let t: i64 = gpu_thread_x()\n out[t] = t + 1\n}\n";
    let program = lower_raw(source);
    let report = validate_translation(&program, &program);
    assert!(report.passed(), "{report:?}");
    assert!(report.checked >= 1);
}

#[test]
fn grid_translation_detects_changed_gpu_constant() {
    let source = "#[gpu]\nfn fill(out: *i64) {\n let t: i64 = gpu_thread_x()\n out[t] = t + 1\n}\n";
    let before = lower_raw(source);
    let after = mutate_constant(source, 1, 2);
    let report = validate_translation(&before, &after);
    assert!(!report.passed(), "{report:?}");
    assert_eq!(report.checked, 1);
    let Some(mismatch) = report.mismatches.first() else {
        panic!("expected mismatch");
    };
    assert_eq!(mismatch.function, "fill");
    assert_ne!(mismatch.before, mismatch.after);
}

#[test]
fn grid_translation_models_barrier_visibility() {
    let before = lower_raw(
        "#[gpu]\nfn exchange(out: *i64) {\n let base: i64 = gpu_shared_base()\n let shared: *i64 = base as *i64\n let t: i64 = gpu_thread_x()\n shared[t] = t + 1\n gpu_barrier()\n out[t] = shared[3 - t]\n}\n",
    );
    let after = lower_raw(
        "#[gpu]\nfn exchange(out: *i64) {\n let base: i64 = gpu_shared_base()\n let shared: *i64 = base as *i64\n let t: i64 = gpu_thread_x()\n shared[t] = t + 1\n out[t] = shared[3 - t]\n}\n",
    );
    let same = validate_translation(&before, &before);
    assert!(same.passed(), "{same:?}");
    assert!(same.checked >= 1);
    let report = validate_translation(&before, &after);
    assert!(!report.passed(), "{report:?}");
    assert!(
        report
            .mismatches
            .iter()
            .any(|mismatch| mismatch.function == "exchange")
    );
}
