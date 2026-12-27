use crate::spirv::opcodes::{
    CAP_DOT_PACKED, CAP_DOT_PRODUCT, CAP_FLOAT64, CAP_INT8, CAP_INT16, CAP_INT64, CAP_SHADER,
    CAP_STORAGE_BUFFER_8, CAP_STORAGE_BUFFER_16, GENERATOR, MAGIC, MODE_LOCAL_SIZE,
    OP_ACCESS_CHAIN, OP_BITCAST, OP_BRANCH_CONDITIONAL, OP_CAPABILITY, OP_COMPOSITE_CONSTRUCT,
    OP_COMPOSITE_EXTRACT, OP_ENTRY_POINT, OP_EXECUTION_MODE, OP_EXTENSION, OP_F_ADD, OP_F_MUL,
    OP_FUNCTION_END, OP_LOAD, OP_LOOP_MERGE, OP_MEMORY_MODEL, OP_S_DOT, OP_SELECTION_MERGE,
    OP_STORE, OP_TYPE_POINTER, OP_TYPE_RUNTIME_ARRAY, OP_TYPE_STRUCT, OP_TYPE_VECTOR, OP_VARIABLE,
    STORAGE_PUSH_CONSTANT, STORAGE_STORAGE_BUFFER, STORAGE_WORKGROUP, VERSION,
};
use crate::spirv::{SpirvOptions, generate, generate_bytes, validate_bytes, validate_words};
use bpc_mir::{MirInstr, MirProgram, MirVReg};

fn lower(source: &str) -> MirProgram {
    let parsed = bpc_parser::parse_program(source, "gpu_spirv_test.bplus").expect("parse");
    let resolution =
        bpc_resolver::resolve_program(&parsed, "gpu_spirv_test.bplus").expect("resolve");
    let checked = bpc_typecheck::check_program(&parsed, &resolution, "gpu_spirv_test.bplus")
        .expect("typecheck");
    let hir = bpc_hir::lower_program(&parsed, &resolution, &checked, "gpu_spirv_test.bplus")
        .expect("hir");
    let bir = bpc_bir::lower_program(&hir, "gpu_spirv_test.bplus").expect("bir");
    let mut mir = bpc_mir::lower_program(&hir, &bir, "gpu_spirv_test.bplus").expect("mir");
    bpc_mir::optimize_program_with_granlund(&mut mir);
    mir
}

fn words_for(source: &str) -> Vec<u32> {
    let program = lower(source);
    let words = generate(&program, &SpirvOptions::default()).expect("spirv");
    validate_words(&words).expect("validate words");
    words
}

fn opcodes(words: &[u32]) -> Vec<(usize, u32, usize)> {
    let mut result = Vec::new();
    let mut index = 5usize;
    while let Some(&word) = words.get(index) {
        let count = usize::try_from(word >> 16).expect("count");
        let opcode = word & 0xFFFF;
        result.push((index, opcode, count));
        if count == 0 {
            break;
        }
        index += count;
    }
    result
}

fn has_opcode(words: &[u32], opcode: u32) -> bool {
    opcodes(words).iter().any(|(_, op, _)| *op == opcode)
}

fn capabilities(words: &[u32]) -> Vec<u32> {
    opcodes(words)
        .iter()
        .filter(|(_, op, _)| *op == OP_CAPABILITY)
        .filter_map(|(index, _, _)| words.get(index + 1).copied())
        .collect()
}

fn has_extension(words: &[u32], name: &str) -> bool {
    for (index, op, count) in opcodes(words) {
        if op != OP_EXTENSION {
            continue;
        }
        let mut bytes = Vec::new();
        for word in words.get(index + 1..index + count).unwrap_or(&[]) {
            for part in word.to_le_bytes() {
                if part == 0 {
                    return String::from_utf8_lossy(&bytes) == name;
                }
                bytes.push(part);
            }
        }
    }
    false
}

fn has_storage_variable(words: &[u32], storage: u32) -> bool {
    opcodes(words).iter().any(|(index, op, count)| {
        *op == OP_VARIABLE && *count >= 4 && words.get(index + 3).copied() == Some(storage)
    })
}

const GPU_ADD: &str = "#[gpu]\nfn gpu_add(a: *f32, b: *f32, out: *f32, n: i64) {\n    var i: i64 = 0\n    while i < n {\n        out[i] = a[i] + b[i]\n        i = i + 1\n    }\n}\n";

const GPU_VEC4: &str = "#[gpu]\nfn gpu_vec4(a: *f32x4, out: *f32x4, n: i64) {\n    for i in 0..4 {\n        out[i] = a[i] + a[i]\n    }\n}\n";

const DP4A_DOT: &str = "#[gpu]\nfn packed_dot(a: *i8, b: *i8, out: *i64, n: i64) {\n    let left: i64 = a[0] as i64\n    let right: i64 = b[0] as i64\n    out[0] = gpu_dp4a(left, right, n)\n}\n";

const GEMM: &str =
    "#[gpu]\nfn gemm_tiled(a: *f32, b: *f32, c: *f32, n: i64) {\n    c[0] = a[0] * b[0]\n}\n";

#[test]
fn emits_valid_spirv_1_5_header_and_glsl450_module() {
    let words = words_for(GPU_ADD);
    assert_eq!(words.first().copied(), Some(MAGIC));
    assert_eq!(words.get(1).copied(), Some(VERSION));
    assert_eq!(words.get(2).copied(), Some(GENERATOR));
    let bound = words.get(3).copied().expect("bound");
    assert!(bound > 1);
    assert_eq!(words.get(4).copied(), Some(0));
    assert!(has_opcode(&words, OP_MEMORY_MODEL));
    assert!(has_opcode(&words, OP_ENTRY_POINT));
    assert!(has_opcode(&words, OP_EXECUTION_MODE));
    assert!(has_opcode(&words, OP_TYPE_RUNTIME_ARRAY));
    assert!(has_opcode(&words, OP_TYPE_POINTER));
    assert!(has_opcode(&words, OP_TYPE_STRUCT));
    assert!(has_opcode(&words, OP_LOOP_MERGE));
    assert!(has_opcode(&words, OP_SELECTION_MERGE));
    assert!(has_opcode(&words, OP_BRANCH_CONDITIONAL));
    assert!(has_opcode(&words, OP_ACCESS_CHAIN));
    assert!(has_opcode(&words, OP_LOAD));
    assert!(has_opcode(&words, OP_STORE));
    assert!(has_storage_variable(&words, STORAGE_STORAGE_BUFFER));
    assert!(has_storage_variable(&words, STORAGE_PUSH_CONSTANT));
    let caps = capabilities(&words);
    assert!(caps.contains(&CAP_SHADER));
    assert!(caps.contains(&CAP_INT64));
    let bytes = generate_bytes(&lower(GPU_ADD), &SpirvOptions::default()).expect("bytes");
    assert_eq!(bytes.len(), words.len() * 4);
    validate_bytes(&bytes).expect("validate bytes");
}

#[test]
fn emits_vec4_types_workgroup_slots_and_composite_extract() {
    let words = words_for(GPU_VEC4);
    assert!(has_opcode(&words, OP_TYPE_VECTOR));
    assert!(has_opcode(&words, OP_COMPOSITE_CONSTRUCT));
    assert!(has_opcode(&words, OP_COMPOSITE_EXTRACT));
    assert!(has_opcode(&words, OP_BITCAST));
    assert!(has_storage_variable(&words, STORAGE_WORKGROUP));
    assert!(has_storage_variable(&words, STORAGE_STORAGE_BUFFER));
    assert!(has_opcode(&words, OP_F_ADD));
    assert!(has_opcode(&words, OP_FUNCTION_END));
}

#[test]
fn emits_needed_capabilities_for_scalar_widths() {
    let source = "#[gpu]\nfn widths(a: *i16, b: *i8, out: *f64, n: u64) {\n    out[0] = (a[0] as f64) + (b[0] as f64)\n}\n";
    let words = words_for(source);
    let caps = capabilities(&words);
    assert!(caps.contains(&CAP_INT8));
    assert!(caps.contains(&CAP_INT16));
    assert!(caps.contains(&CAP_INT64));
    assert!(caps.contains(&CAP_FLOAT64));
    assert!(caps.contains(&CAP_STORAGE_BUFFER_8));
    assert!(caps.contains(&CAP_STORAGE_BUFFER_16));
}

#[test]
fn emits_sdot_for_dp4a_builtin_call() {
    let words = words_for(DP4A_DOT);
    assert!(has_opcode(&words, OP_S_DOT));
    assert!(has_extension(&words, "SPV_KHR_integer_dot_product"));
    let caps = capabilities(&words);
    assert!(caps.contains(&CAP_SHADER));
    assert!(caps.contains(&CAP_INT8));
    assert!(caps.contains(&CAP_DOT_PACKED));
    assert!(caps.contains(&CAP_DOT_PRODUCT));
    assert!(caps.contains(&CAP_INT64));
    assert!(has_storage_variable(&words, STORAGE_STORAGE_BUFFER));
    assert!(has_storage_variable(&words, STORAGE_PUSH_CONSTANT));
}

#[test]
fn emits_universal_f32_multiply_without_specialized_matrix_path() {
    let words = words_for(GEMM);
    assert!(has_opcode(&words, OP_F_MUL));
    assert!(!has_opcode(&words, OP_S_DOT));
    assert!(!has_extension(&words, "SPV_KHR_cooperative_matrix"));
    let caps = capabilities(&words);
    assert!(caps.contains(&CAP_SHADER));
    assert!(caps.contains(&CAP_INT64));
    assert!(has_storage_variable(&words, STORAGE_STORAGE_BUFFER));
    assert!(has_storage_variable(&words, STORAGE_PUSH_CONSTANT));
}

#[test]
fn honors_custom_local_size() {
    let program = lower(GPU_ADD);
    let options = SpirvOptions::new([128, 2, 1]).expect("options");
    let words = generate(&program, &options).expect("spirv");
    let has_local = opcodes(&words).iter().any(|(index, op, count)| {
        *op == OP_EXECUTION_MODE
            && *count == 6
            && words.get(index + 2).copied() == Some(MODE_LOCAL_SIZE)
            && words.get(index + 3).copied() == Some(128)
            && words.get(index + 4).copied() == Some(2)
            && words.get(index + 5).copied() == Some(1)
    });
    assert!(has_local);
    assert!(SpirvOptions::new([0, 1, 1]).is_err());
}

#[test]
fn rejects_program_without_gpu_functions() {
    let program = lower("fn helper(x: i64) -> i64 { return x + 1 }\n");
    assert!(generate(&program, &SpirvOptions::default()).is_err());
}

#[test]
fn reports_unsupported_mir_instruction_as_backend_error() {
    let mut program = lower(GPU_ADD);
    let function = program
        .functions
        .iter_mut()
        .find(|function| function.neuro_flags.gpu())
        .expect("gpu function");
    let entry = function.entry.index();
    if let Some(block) = function.blocks.get_mut(entry) {
        block.instrs.push(MirInstr::Opaque {
            dest: MirVReg::new(0),
            name: "unsupported".to_owned(),
            def: None,
        });
    }
    let error = generate(&program, &SpirvOptions::default()).expect_err("error");
    assert!(error.message().contains("unsupported MIR instruction"));
}

#[test]
fn validate_rejects_bad_magic_version_and_truncated_instructions() {
    let mut words = words_for(GPU_ADD);
    let mut bad_magic = words.clone();
    if let Some(slot) = bad_magic.first_mut() {
        *slot = 0;
    }
    assert!(validate_words(&bad_magic).is_err());
    if let Some(version) = words.get_mut(1) {
        *version = 0x0001_0400;
    }
    assert!(validate_words(&words).is_err());
    let truncated = words_for(GPU_ADD)[..8].to_vec();
    assert!(validate_words(&truncated).is_err());
    assert!(validate_bytes(&[0, 1, 2]).is_err());
}
