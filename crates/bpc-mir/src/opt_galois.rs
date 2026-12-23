use crate::ir::MirFunction;
use crate::opt_galois_sparse::SparseSolution;
use crate::opt_lattice::Fact;

pub fn galois_states(function: &MirFunction) -> Vec<Option<Vec<Fact>>> {
    let blocks = function.blocks.len();
    let count = function.vregs.len();
    let Some(solution) = crate::opt_galois_sparse::solve(function) else {
        return vec![None; blocks];
    };
    let SparseSolution { live, states } = solution;
    let mut result = vec![None; blocks];
    for (index, state) in states.into_iter().enumerate() {
        let Some(values) = state else {
            continue;
        };
        let mut dense = vec![Fact::top(); count];
        if let Some(live_list) = live.live_list.get(index) {
            for (&reg, &fact) in live_list.iter().zip(values.iter()) {
                if let Some(slot) = dense.get_mut(reg.index()) {
                    *slot = fact;
                }
            }
        }
        result[index] = Some(dense);
    }
    result
}
