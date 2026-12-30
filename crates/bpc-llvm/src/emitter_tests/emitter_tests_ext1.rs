use super::*;
#[test]
pub fn reports_missing_entry_point() {
    let program = MirProgram {
        globals: Vec::new(),
        functions: Vec::new(),
        builtins: Vec::new(),
    };
    let result = emit(&program);
    assert!(result.is_err());
}
