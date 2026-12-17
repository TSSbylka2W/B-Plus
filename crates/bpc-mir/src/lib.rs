#![forbid(unsafe_code)]

mod error;
mod ids;
mod ir;
mod lower;
mod opt;
mod opt_bce;
mod opt_bce_refine;
mod opt_cast;
mod opt_cfg;
mod opt_const;
mod opt_copy;
mod opt_dom;
mod opt_licm;
mod opt_loop;
mod opt_range;
mod opt_simplify;
mod verify;

#[cfg(test)]
mod mir_tests;
#[cfg(test)]
mod opt_tests;

pub use error::MirError;
pub use ids::{MirBlockId, MirSlotId, MirVReg};
pub use ir::{
    MirBlock, MirConst, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator,
    MirVRegInfo,
};
pub use lower::lower_program;
pub use opt::optimize_program;
pub use verify::verify_program;
