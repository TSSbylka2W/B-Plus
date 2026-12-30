use super::LlvmError;
pub fn opaque_error(name: &str) -> LlvmError {
    LlvmError::new(format!(
        "LLVM backend does not support opaque operation `{name}`"
    ))
}
