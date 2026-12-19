#![forbid(unsafe_code)]

mod error;
mod ids;
mod ir;
mod lower;
mod verify;

pub use error::BirError;
pub use ids::{BlockId, RegId};
pub use ir::{
    BirBlock, BirConst, BirFunction, BirGlobal, BirInstr, BirPattern, BirProgram, BirReg,
    BirTerminator, Place, PlaceRoot, Projection,
};
pub use lower::lower_program;
pub use verify::verify_program;

#[cfg(test)]
mod bir_tests;
