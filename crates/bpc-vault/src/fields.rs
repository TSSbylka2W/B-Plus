use crate::bitplane::BitPlane;
use crate::semantic::{Trigram, push_trigrams};
use crate::similarity::bucket;
use crate::store::{NodeRef, VaultRef};
use crate::text::{combined_text, occurrences, stem};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

pub struct DocFields {
    pub index: usize,
    pub body_len: usize,
    pub counts: BTreeMap<String, usize>,
    pub header: BTreeSet<String>,
    pub tags: BTreeSet<String>,
    pub trigrams: HashSet<Trigram>,
    pub plane: BitPlane,
}

fn add_plane_token(token: &str, stemmed: &str, plane: &mut BitPlane) {
    plane.insert(bucket(token));
    if stemmed != token && stemmed.chars().count() >= 2 {
        plane.insert(bucket(stemmed));
    }
}

fn index_part(
    text: &str,
    set: &mut BTreeSet<String>,
    trigrams: &mut HashSet<Trigram>,
    plane: &mut BitPlane,
) {
    for token in occurrences(text) {
        set.insert(token.clone());
        let stemmed = stem(&token);
        if stemmed.chars().count() >= 2 {
            set.insert(stemmed.clone());
        }
        push_trigrams(&token, trigrams);
        add_plane_token(&token, &stemmed, plane);
    }
}

pub fn doc_fields(node: &NodeRef<'_>, index: usize) -> DocFields {
    let mut counts = BTreeMap::new();
    let mut body_len = 0_usize;
    let mut trigrams = HashSet::new();
    let mut plane = BitPlane::empty();
    for token in occurrences(node.body) {
        body_len += 1;
        let stemmed = stem(&token);
        *counts.entry(token.clone()).or_insert(0) += 1;
        if stemmed != token && stemmed.chars().count() >= 2 {
            *counts.entry(stemmed.clone()).or_insert(0) += 1;
        }
        push_trigrams(&token, &mut trigrams);
        add_plane_token(&token, &stemmed, &mut plane);
    }
    let mut header = BTreeSet::new();
    let mut tags = BTreeSet::new();
    let header_text = combined_text(node.id, node.title, "", "");
    index_part(&header_text, &mut header, &mut trigrams, &mut plane);
    let tags_text = node.tags.replace('\u{1f}', " ");
    index_part(&tags_text, &mut tags, &mut trigrams, &mut plane);
    DocFields {
        index,
        body_len,
        counts,
        header,
        tags,
        trigrams,
        plane,
    }
}

fn view_fingerprint(view: &VaultRef<'_>) -> u64 {
    let mut hasher = DefaultHasher::new();
    for node in &view.nodes {
        node.layer.hash(&mut hasher);
        node.hits.hash(&mut hasher);
        node.stamp.hash(&mut hasher);
        node.immutable.hash(&mut hasher);
        node.id.hash(&mut hasher);
        node.title.hash(&mut hasher);
        node.tags.hash(&mut hasher);
        node.body.hash(&mut hasher);
    }
    hasher.finish()
}

type DocCache = Option<(u64, Arc<Vec<DocFields>>)>;

fn cache() -> &'static Mutex<DocCache> {
    static CACHE: OnceLock<Mutex<DocCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn cached_docs(view: &VaultRef<'_>) -> Arc<Vec<DocFields>> {
    let fingerprint = view_fingerprint(view);
    if let Ok(guard) = cache().lock()
        && let Some((cached, docs)) = guard.as_ref()
        && *cached == fingerprint
    {
        return Arc::clone(docs);
    }
    let docs: Vec<DocFields> = view
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| doc_fields(node, index))
        .collect();
    let shared = Arc::new(docs);
    if let Ok(mut guard) = cache().lock() {
        *guard = Some((fingerprint, Arc::clone(&shared)));
    }
    shared
}
