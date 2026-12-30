pub const CORE_LAYERS: u8 = 0x1f;
pub const SANDBOX_LAYERS: u8 = 0x60;
pub const ALL_LAYERS: u8 = 0x7f;

fn asks_sandbox(raw: &str) -> bool {
    let mut current = String::new();
    for ch in raw.chars() {
        if ch.is_alphabetic() {
            for lower in ch.to_lowercase() {
                current.push(lower);
            }
        } else if !current.is_empty() {
            if sandbox_word(&current) {
                return true;
            }
            current.clear();
        }
    }
    !current.is_empty() && sandbox_word(&current)
}

fn sandbox_word(word: &str) -> bool {
    matches!(
        word,
        "example"
            | "examples"
            | "pattern"
            | "patterns"
            | "sample"
            | "samples"
            | "пример"
            | "примеры"
            | "паттерн"
            | "шаблон"
    )
}

pub fn effective_layers(requested: u8, raw_query: &str) -> u8 {
    let base = if requested == 0 {
        CORE_LAYERS
    } else {
        requested & ALL_LAYERS
    };
    if base == CORE_LAYERS && asks_sandbox(raw_query) {
        base | SANDBOX_LAYERS
    } else {
        base
    }
}

pub fn layer_mask(layers: u8) -> u8 {
    if layers == 0 {
        CORE_LAYERS
    } else {
        layers & ALL_LAYERS
    }
}

pub fn allows(layer: u8, layers: u8) -> bool {
    let index = layer.saturating_sub(1).min(6);
    layer_mask(layers) & (1_u8 << index) != 0
}
