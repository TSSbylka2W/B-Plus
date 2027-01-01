#![forbid(unsafe_code)]

mod bitplane;
mod briefing;
mod briefing_notes;
mod briefing_rank;
mod briefing_sections;
mod callscan;
mod codesearch;
mod compiler_map;
mod context;
mod context_links;
mod corpus;
mod ctxcode;
mod docs;
mod fields;
mod fileview;
mod focus;
mod graph;
mod ident;
mod imports;
mod incremental;
mod index_cache;
mod knowledge;
mod knowledge_base;
mod knowledge_canonical;
mod knowledge_errors;
pub mod knowledge_opt;
mod knowledge_stdlib;
mod knowledge_stdlib_full;
mod layout_map;
mod life_decay;
mod life_graph;
mod life_recall;
mod life_sleep;
mod linecheck;
mod manifest;
mod model;
mod model_codec;
mod model_ops;
mod nodetarget;
mod root;
#[cfg(test)]
mod root_tests;
mod note_gate;
mod ops_matrix;
mod pipeline;
mod primitives;
mod query;
mod queryboost;
mod ranking;
mod refs;
mod scanutil;
mod search;
mod search_activation;
#[cfg(test)]
mod search_tests;
mod semantic;
mod sigscan;
mod similarity;
mod store;
mod strict;
mod subsystems;
mod subsystems_aux;
mod symindex;
mod sync;
mod synonyms;
mod template;
mod terms;
mod tests_links;
mod text;
mod traceview;
mod tree;
mod treebody;
mod workspace;

pub use bitplane::{BITPLANE_BITS, BitPlane, plane_bytes_for_nodes};
pub use briefing::{BRIEFING_LIMIT, briefing, briefing_with_changes};
pub use callscan::{CallSpan, extract_fn_calls};
pub use codesearch::{list_files, search_code};
pub use context::{context, context_in_root, default_context_limit};
pub use corpus::{ALL_LAYERS, CORE_LAYERS, SANDBOX_LAYERS};
pub use fileview::{file_briefing, file_briefing_mode, parse_line_range};
pub use ident::query_identifiers;
pub use imports::extract_imports;
pub use index_cache::{
    builtin_vault_shared, clear_cache, load_index_shared, vault_shared_for,
};
pub use knowledge::builtin_vault;
pub use life_decay::{
    DECAY_REMOVE_FLOOR, DECAY_WARM_VALENCE, DecayOutcome, decay_life_memories,
};
pub use life_graph::{
    LIFE_LAYER, LIFE_PREFIX, LIFE_TITLE, LifeEpisode, append_episode, build_episode_node,
};
pub use life_recall::{recall_life, recall_life_for_state, timeline};
pub use life_sleep::{
    SLEEP_DECAY, SLEEP_FLOOR_SALIENCE, SLEEP_MAX_AGE_MILLIS, SLEEP_MIN_AGE_MILLIS,
    SLEEP_PRUNE_SALIENCE, SleepReport, sleep_consolidate,
};
pub use linecheck::{
    MAX_FILE_LINES, WARN_FILE_LINES, comment_lines, comment_warning, line_warning,
    long_file_warnings,
};
pub use manifest::changed_files;
pub use knowledge_canonical::canonical_fix;
pub use knowledge_opt::{
    OPTIMIZATION_FORMULAS, OptimizationFormula, add_math_laws, optimization_formula,
};
pub use primitives::{add_primitives, corpus_primitive_nodes};
pub use model::{FORMAT_VERSION, MAX_NODES, Node, Vault, extract_links, tokenize};
pub use root::{
    CREATOR_NAME, ROOT_BODY, ROOT_LAYER, ROOT_NODE_ID, ROOT_NODE_TITLE, is_protected_node,
    is_root_id, root_node,
};
pub use note_gate::{MAX_NOTE_CHARS, note_is_fresh, validate_note};
pub use query::{DEFAULT_BUDGET, QueryOptions, Slice, query, query_ref, unix_now};
pub use refs::refs;
pub use search::layer_tier;
pub use sigscan::{SignatureSpan, extract_signature_spans, extract_signatures};
pub use similarity::{SIMILARITY_THRESHOLD, fact_similarity, node_bitplane, plane_similarity};
pub use store::{NodeRef, VaultRef};
pub use sync::{
    MEMORY_RESERVE, is_memory_node, sync_if_stale, sync_tree, sync_workspace, workspace_root,
    write_index_file,
};
pub use terms::{active_terms, expanded_terms};
pub use tests_links::related_tests;
pub use tree::TreeEntry;
pub use tree::entry_from_source as tree_entry_from_source;
pub use tree::parse_tree_entry;
pub use tree::parse_tree_header;
pub use tree::tree_nodes;
pub use treebody::{MAX_FUNCTION_LINES, MAX_RANGE_LINES, signature_range};
pub use text::stem;
pub use workspace::{build_vault, default_index_path, index_workspace, load_index, scan_workspace};
