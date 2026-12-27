#![forbid(unsafe_code)]

mod bitplane;
mod knowledge;
mod knowledge_base;
mod knowledge_errors;
mod model;
mod query;
mod store;
mod workspace;

pub use bitplane::BitPlane;
pub use knowledge::builtin_vault;
pub use model::{MAX_NODES, Node, Vault, extract_links, tokenize};
pub use query::{QueryOptions, Slice, query, query_ref};
pub use store::{NodeRef, VaultRef};
pub use workspace::{build_vault, default_index_path, index_workspace, load_index, scan_workspace};
