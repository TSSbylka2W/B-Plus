use crate::ir::MirFunction;
use crate::opt_memory_pack_addr::AddrInfo;
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_telemetry::{record_applied, record_failure, record_run, record_skip};
use crate::opt_vectorize_body::{collect_body_defs, translate_body};
use crate::opt_vectorize_body_mem::analyze_effects;
use crate::opt_vectorize_finish::finish_vector_loop;
use crate::opt_vectorize_header::plan_header;
use crate::opt_vectorize_shape::parse_shape;
use crate::opt_vectorize_state::{BodyCtx, BodyState};
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

pub fn vectorize_loops(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    record_run("vectorize");
    let loops = crate::opt_loop::find_loops(function);
    let mut changed = false;
    for item in loops {
        let options = crate::opt_scope::loop_options(item.header);
        if !crate::opt_scope::loop_vectorize(options) {
            record_skip("vectorize", "loop_policy");
            continue;
        }
        if item.nodes.len() != 2 {
            continue;
        }
        let Some(preheader) = item.preheader else {
            record_skip("vectorize", "shape");
            continue;
        };
        let _options_guard = crate::opt_options::activate(options);
        match vectorize_one(function, &item.nodes, preheader, builtins) {
            Ok(()) => {
                record_applied("vectorize", 1);
                changed = true;
            }
            Err(reason) => reject(reason),
        }
    }
    changed
}

fn reject(reason: &'static str) {
    if matches!(reason, "internal" | "verify") {
        record_failure("vectorize", reason);
    } else {
        record_skip("vectorize", reason);
    }
}

fn vectorize_one(
    function: &mut MirFunction,
    nodes: &[usize],
    preheader: usize,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Result<(), &'static str> {
    let mut staging = function.clone();
    let facts = ValueFacts::build(&staging);
    let addrinfo = AddrInfo::analyze(&staging);
    let shape = parse_shape(&staging, nodes, preheader)?;
    let effects = analyze_effects(&staging, &shape, &addrinfo);
    let plan = plan_header(&mut staging, &shape, &facts, builtins, &addrinfo, &effects)?;
    let body_defs = collect_body_defs(&staging, &shape);
    let ctx = BodyCtx {
        facts: &facts,
        header_map: &plan.map,
        header_defined: &plan.defined,
        addrinfo: &addrinfo,
        effects: &effects,
        shape: &shape,
    };
    let mut state = BodyState::new(body_defs);
    translate_body(&mut staging, &mut state, &ctx)?;
    finish_vector_loop(&mut staging, &mut state, &shape, &plan)?;
    verify_staging(&staging)?;
    *function = staging;
    Ok(())
}

#[cfg(debug_assertions)]
fn verify_staging(function: &MirFunction) -> Result<(), &'static str> {
    if crate::verify::verify_one(function) {
        Ok(())
    } else {
        Err("verify")
    }
}

#[cfg(not(debug_assertions))]
fn verify_staging(_function: &MirFunction) -> Result<(), &'static str> {
    Ok(())
}
