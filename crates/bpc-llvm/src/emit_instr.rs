use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::runtime::{runtime_name, supported};
use crate::support::{PTR, VOID};
use bpc_mir::MirInstr;
mod emit_instr_part1;
mod emit_instr_part2;
pub use self::emit_instr_part2::*;
