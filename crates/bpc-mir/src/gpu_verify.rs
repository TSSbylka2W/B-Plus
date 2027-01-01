use crate::gpu_call::{builtin_map, function_refs};
use crate::gpu_race;
use crate::gpu_uniform;
use crate::ir::MirProgram;

pub fn verify_gpu_program(program: &MirProgram) -> Vec<(String, String)> {
    let builtins = builtin_map(program);
    let mut errors = Vec::new();
    for function in &program.functions {
        let refs = function_refs(function);
        let is_gpu =
            function.neuro_flags.gpu() || gpu_uniform::has_gpu_builtin(function, &refs, &builtins);
        if !is_gpu {
            continue;
        }
        let uniformity = gpu_uniform::analyze(function, &refs, &builtins);
        for block in uniformity.barrier_blocks {
            errors.push((
                "E0703".to_owned(),
                format!(
                    "GPU kernel `{}` reaches gpu_barrier in divergent control flow (block {block})",
                    function.name
                ),
            ));
        }
        for message in gpu_race::analyze(function, &refs, &builtins) {
            errors.push(("E0704".to_owned(), message));
        }
    }
    errors
}
