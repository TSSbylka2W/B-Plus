use super::{BuiltinFunction, Range, MirVReg, get};
pub fn builtin_result_range(kind: BuiltinFunction, state: &[Range], args: &[MirVReg]) -> Range {
    match kind {
        BuiltinFunction::MemReadU8 => {
            let offset_nonnegative = args.get(1).is_some_and(|reg| get(state, *reg).lo >= 0);
            if offset_nonnegative {
                Range { lo: 0, hi: 255 }
            } else {
                Range { lo: -1, hi: 255 }
            }
        }
        BuiltinFunction::MemWriteU8 | BuiltinFunction::MemWriteI64 => Range { lo: -1, hi: 0 },
        _ => Range::top(),
    }
}
