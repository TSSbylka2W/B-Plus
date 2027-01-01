#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SourceOrigin {
    #[default]
    Ir,
    Nn,
    Cegis,
}

impl SourceOrigin {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ir => "ir",
            Self::Nn => "nn",
            Self::Cegis => "cegis",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TaggedSource {
    pub source: String,
    pub origin: SourceOrigin,
}

impl TaggedSource {
    pub fn new(source: String, origin: SourceOrigin) -> Self {
        Self { source, origin }
    }
}

pub fn flag_value(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub fn nn_only() -> bool {
    std::env::var("BPC_NN_ONLY").is_ok_and(|value| flag_value(&value))
}

pub fn bench_trace() -> bool {
    std::env::var("BPC_BENCH_TRACE").is_ok()
}
