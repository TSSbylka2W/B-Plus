use super::capabilities::Capability;
use bpc_parser::ast::FunctionItem;
use std::collections::BTreeSet;

pub(super) fn declared_capabilities(function: &FunctionItem) -> BTreeSet<Capability> {
    let mut capabilities = BTreeSet::new();
    for attribute in &function.attributes {
        if attribute.name != "needs" {
            continue;
        }
        if let Some(arg) = &attribute.arg {
            for name in arg.split(',') {
                if let Some(capability) = Capability::from_type_name(name.trim()) {
                    capabilities.insert(capability);
                }
            }
        }
    }
    capabilities
}
