#![forbid(unsafe_code)]

mod error;
mod ids;
mod ir;
mod lower;
mod opt;
mod opt_algebra;
mod opt_assign;
mod opt_bce;
mod opt_bce_refine;
mod opt_branch;
mod opt_cast;
mod opt_cfg;
mod opt_chain;
mod opt_closed_form;
mod opt_closed_form_body;
mod opt_closed_form_emit;
mod opt_const;
mod opt_copy;
mod opt_ctfe;
mod opt_ctfe_exec;
mod opt_ctfe_mem;
mod opt_dom;
mod opt_dse;
mod opt_inline;
mod opt_inline_remap;
mod opt_licm;
mod opt_loop;
mod opt_mem;
mod opt_range;
mod opt_range_ops;
mod opt_report;
mod opt_select;
mod opt_select_apply;
mod opt_select_div;
mod opt_select_scan;
mod opt_select_view;
mod opt_simplify;
mod opt_slot_analysis;
mod opt_slot_copy;
mod opt_stream_fusion;
mod opt_stream_fusion_apply;
mod opt_stream_fusion_loops;
mod opt_stream_fusion_mem;
mod opt_stream_fusion_ops;
mod opt_stream_fusion_plan;
mod opt_strength;
mod opt_string_apply;
mod opt_string_cfg;
mod opt_string_escape;
mod opt_string_free;
mod opt_string_fresh;
mod opt_string_live;
#[cfg(test)]
mod opt_tiling;
#[cfg(test)]
mod opt_tiling_loops;
mod verify;

#[cfg(test)]
mod mir_tests;
#[cfg(test)]
mod opt_ctfe_tests;
#[cfg(test)]
mod opt_fuzz_gen;
#[cfg(test)]
mod opt_fuzz_ops;
#[cfg(test)]
mod opt_fuzz_shrink;
#[cfg(test)]
mod opt_fuzz_tests;
#[cfg(test)]
mod opt_inline_tests;
#[cfg(test)]
mod opt_select_tests;
#[cfg(test)]
mod opt_stage5_range_tests;
#[cfg(test)]
mod opt_stage5_tests;
#[cfg(test)]
mod opt_stream_fusion_tests;
#[cfg(test)]
mod opt_tests;
#[cfg(test)]
mod opt_tiling_tests;

pub use error::MirError;
pub use ids::{MirBlockId, MirSlotId, MirVReg};
pub use ir::{
    MirBlock, MirConst, MirFunction, MirGlobal, MirInstr, MirProgram, MirSlot, MirTerminator,
    MirVRegInfo,
};
pub use lower::lower_program;
pub use opt::optimize_program;
pub use opt_range::{Range, nonnegative_positions, position_ranges};
pub use opt_report::{InstrFacts, range_facts};
pub use verify::verify_program;
