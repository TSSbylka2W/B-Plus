use crate::neuro_agent_ir::{FlowBlock, FlowIr};
use crate::neuro_agent_ir_dataflow::dataflow_edges;

pub fn build_program(
    name: &str,
    params: &[(String, String)],
    return_type: &str,
    description: &str,
) -> Option<FlowIr> {
    let parts = crate::neuro_agent_ir_program_ring::synth_ring(description, params)
        .or_else(|| crate::neuro_agent_ir_program_modular::synth_modular(description, params))
        .or_else(|| crate::neuro_agent_ir_program_swar::synth_swar(description, params))
        .or_else(|| crate::neuro_agent_ir_program_call::synth_call(description, params))
        .or_else(|| {
            crate::neuro_agent_ir_program_collection::synth_collection(
                description,
                params,
                return_type,
            )
        })?;
    let helpers = crate::neuro_agent_ir_helpers::helpers_for(&parts.stmts);
    let mut stmts = parts.stmts;
    if !matches!(stmts.last(), Some(crate::neuro_agent_ir::IrStmt::Return(_))) {
        stmts.push(crate::neuro_agent_ir_program_util::return_stmt(
            crate::neuro_agent_ir_program_util::int(-1),
        ));
    }
    let explicit_rules = stmts.len().max(1);
    let mut ir = FlowIr::empty();
    name.clone_into(&mut ir.name);
    ir.params = params.to_vec();
    return_type.clone_into(&mut ir.return_type);
    ir.globals = parts.globals;
    ir.helpers = helpers;
    ir.looped = parts.looped;
    ir.blocks = vec![FlowBlock {
        label: "entry".to_owned(),
        stmts,
        successors: Vec::new(),
    }];
    ir.explicit_rules = explicit_rules;
    ir.dataflow = dataflow_edges(&ir.consts, &ir.blocks);
    Some(ir)
}
