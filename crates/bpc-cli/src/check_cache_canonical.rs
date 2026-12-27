use crate::check_cache_canonical_item::encode_item;
use crate::check_cache_canonical_stmt::encode_block;
use crate::check_cache_sha256::{digest, hex};
use bpc_parser::ast::{Item, ItemKind, Program};
use std::collections::BTreeSet;

const ENCODER_DOMAIN: &[u8] = b"bpc-check-canonical/1";

pub(crate) struct CanonicalEncoder {
    bytes: Vec<u8>,
}

impl CanonicalEncoder {
    pub(crate) fn new() -> Self {
        Self {
            bytes: ENCODER_DOMAIN.to_vec(),
        }
    }

    pub(crate) fn tag(&mut self, tag: u8) {
        self.bytes.push(tag);
    }

    pub(crate) fn flag(&mut self, value: bool) {
        self.bytes.push(u8::from(value));
    }

    pub(crate) fn count(&mut self, value: usize) {
        self.u64(u64::try_from(value).map_or(u64::MAX, |length| length));
    }

    pub(crate) fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn i128(&mut self, value: i128) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn text(&mut self, value: &str) {
        self.count(value.len());
        self.bytes.extend_from_slice(value.as_bytes());
    }

    fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

pub fn item_key(item: &Item) -> String {
    let mut encoder = CanonicalEncoder::new();
    encode_item(&mut encoder, item);
    hex(&digest(&encoder.finish()))
}

pub fn body_digest(item: &Item) -> String {
    item_key(item)
}

pub fn interface_digest(program: &Program, file: &str, compiler: &str) -> String {
    let mut encoder = CanonicalEncoder::new();
    encoder.tag(0x10);
    encoder.text(compiler);
    encoder.text(file);
    encoder.flag(program.forbid_unsafe());
    encoder.count(program.tests().len());
    for test in program.tests() {
        encoder.text(&test.name);
        encoder.count(test.provided.len());
        for provider in &test.provided {
            encoder.text(provider);
        }
        encode_block(&mut encoder, &test.body);
    }
    encoder.count(program.items().len());
    for item in program.items() {
        if matches!(&item.kind, ItemKind::Function(_)) {
            encoder.tag(0);
        } else {
            encode_item(&mut encoder, item);
        }
    }
    hex(&digest(&encoder.finish()))
}

pub fn collect_item_references(item: &Item) -> BTreeSet<String> {
    crate::check_cache_canonical_refs::collect_item(&item.kind)
}
