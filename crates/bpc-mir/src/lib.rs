#![forbid(unsafe_code)]

mod error;
mod ids;
mod ir;
mod lower;
mod verify;

pub use error::MirError;
pub use ids::{MirBlockId, MirSlotId, MirVReg};
pub use ir::{
    MirBlock, MirConst, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator,
    MirVRegInfo,
};
pub use lower::lower_program;
pub use verify::verify_program;

#[cfg(test)]
mod mir_tests;
