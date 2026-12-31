use crate::neuro_agent::AgentTask;
use crate::verify_pool_types::CodeLanguage;

fn struct_name(signature: &str) -> Option<String> {
    let mut tokens = signature.split_whitespace();
    while let Some(token) = tokens.next() {
        if token == "struct" {
            let raw = tokens.next()?;
            let name = raw
                .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                .next()
                .unwrap_or("");
            if !name.is_empty() {
                return Some(name.to_owned());
            }
        }
    }
    None
}

fn wants_ring_buffer(lower: &str) -> bool {
    (lower.contains("ring") || lower.contains("circular buffer"))
        && (lower.contains("fixed")
            || lower.contains("capacity")
            || lower.contains("push")
            || lower.contains("evict"))
}

pub fn struct_candidates(task: &AgentTask, text: &str) -> Vec<String> {
    if task.language != CodeLanguage::Rust || !task.signature.contains("struct ") {
        return Vec::new();
    }
    let lower = text.to_lowercase();
    if !wants_ring_buffer(&lower) {
        return Vec::new();
    }
    let Some(name) = struct_name(&task.signature) else {
        return Vec::new();
    };
    let source = format!(
        "pub struct {name} {{\n    capacity: usize,\n    items: Vec<i64>,\n}}\n\nimpl {name} {{\n    pub fn new(capacity: usize) -> Self {{\n        Self {{ capacity, items: Vec::new() }}\n    }}\n\n    pub fn push(&mut self, value: i64) {{\n        if self.capacity == 0 {{\n            return;\n        }}\n        if self.items.len() >= self.capacity {{\n            self.items.remove(0);\n        }}\n        self.items.push(value);\n    }}\n\n    pub fn len(&self) -> usize {{\n        self.items.len()\n    }}\n\n    pub fn is_empty(&self) -> bool {{\n        self.items.is_empty()\n    }}\n\n    pub fn to_vec(&self) -> Vec<i64> {{\n        self.items.clone()\n    }}\n}}\n"
    );
    vec![source]
}
