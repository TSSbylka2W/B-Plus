use crate::ids::MirSlotId;
use crate::ir::MirFunction;
#[cfg(test)]
use crate::opt_polyhedral_env::Root;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum RootAlias {
    Same,
    Disjoint,
    Separate,
}

pub fn slot_disjoint(function: &MirFunction, slot: MirSlotId) -> bool {
    function
        .slots
        .get(slot.index())
        .is_some_and(|slot| slot.disjoint)
}

#[cfg(test)]
pub fn root_disjoint(function: &MirFunction, root: Root) -> bool {
    match root {
        Root::Slot(slot) => slot_disjoint(function, slot),
        Root::Global(_) => false,
    }
}

#[cfg(test)]
pub fn classify_roots(function: &MirFunction, first: Root, second: Root) -> RootAlias {
    if first == second {
        return RootAlias::Same;
    }
    if root_disjoint(function, first) || root_disjoint(function, second) {
        return RootAlias::Disjoint;
    }
    RootAlias::Separate
}

#[cfg(test)]
pub fn roots_may_alias(function: &MirFunction, first: Root, second: Root) -> bool {
    classify_roots(function, first, second) == RootAlias::Same
}

#[cfg(test)]
pub fn may_alias_without_check(function: &MirFunction, first: Root, second: Root) -> bool {
    matches!(classify_roots(function, first, second), RootAlias::Disjoint)
}
