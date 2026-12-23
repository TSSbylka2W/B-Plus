#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConstExpr {
    Const(i128),
    Param { negative: bool, name: String },
    Add(Box<Self>, Box<Self>),
    Sub(Box<Self>, Box<Self>),
}

pub type RangeBound = ConstExpr;

impl ConstExpr {
    #[must_use]
    pub fn as_const(&self) -> Option<i128> {
        match self {
            Self::Const(value) => Some(*value),
            Self::Param { .. } => None,
            Self::Add(left, right) => left
                .as_const()
                .and_then(|a| right.as_const().and_then(|b| a.checked_add(b))),
            Self::Sub(left, right) => left
                .as_const()
                .and_then(|a| right.as_const().and_then(|b| a.checked_sub(b))),
        }
    }

    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Self::Const(value) => value.to_string(),
            Self::Param { negative, name } => {
                if *negative {
                    format!("-{name}")
                } else {
                    name.clone()
                }
            }
            Self::Add(left, right) => format!("{} + {}", left.render(), right.render()),
            Self::Sub(left, right) => format!("{} - {}", left.render(), right.render()),
        }
    }

    #[must_use]
    pub fn combine(left: Self, right: Self, add: bool) -> Option<Self> {
        if let (Some(a), Some(b)) = (left.as_const(), right.as_const()) {
            let value = if add {
                a.checked_add(b)
            } else {
                a.checked_sub(b)
            }?;
            return Some(Self::Const(value));
        }
        Some(if add {
            Self::Add(Box::new(left), Box::new(right))
        } else {
            Self::Sub(Box::new(left), Box::new(right))
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeExpr {
    Named(String),
    Range {
        base: String,
        lo: RangeBound,
        hi: RangeBound,
    },
    Array {
        length: Option<String>,
        element: Box<Self>,
    },
    Reference(Box<Self>),
    MutableReference(Box<Self>),
    Plastic(Box<Self>),
    Pointer(Box<Self>),
    Function {
        params: Vec<Self>,
        ret: Box<Self>,
    },
}

impl TypeExpr {
    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Self::Named(name) => name.clone(),
            Self::Range { base, lo, hi } => {
                format!("{base}[{}..{}]", lo.render(), hi.render())
            }
            Self::Pointer(inner) => format!("*{}", inner.render()),
            Self::Reference(inner) => format!("&{}", inner.render()),
            Self::MutableReference(inner) => format!("&mut {}", inner.render()),
            Self::Plastic(inner) => format!("&plastic {}", inner.render()),
            Self::Function { params, ret } => {
                let params: Vec<String> = params.iter().map(Self::render).collect();
                format!("fn({}) -> {}", params.join(","), ret.render())
            }
            Self::Array { length, element } => {
                if let Some((min, max)) = self.as_bounded_bytes() {
                    let upper = max.map_or_else(String::new, |value| value.to_string());
                    return format!("Bytes<{min}..{upper}>");
                }
                let size = length.as_deref().unwrap_or("");
                format!("[{size}]{}", element.render())
            }
        }
    }

    #[must_use]
    pub fn bounded_bytes(min: u64, max: Option<u64>) -> Self {
        let mut length = min.to_string();
        length.push_str("..");
        if let Some(max) = max {
            length.push_str(&max.to_string());
        }
        Self::Array {
            length: Some(length),
            element: Box::new(Self::Named("u8".to_owned())),
        }
    }

    #[must_use]
    pub fn as_bounded_bytes(&self) -> Option<(u64, Option<u64>)> {
        let Self::Array { length, element } = self else {
            return None;
        };
        if !matches!(element.as_ref(), Self::Named(name) if name == "u8") {
            return None;
        }
        let (min, max) = length.as_deref()?.split_once("..")?;
        let min = min.parse::<u64>().ok()?;
        let max = if max.is_empty() {
            None
        } else {
            Some(max.parse::<u64>().ok()?)
        };
        Some((min, max))
    }

    #[must_use]
    pub fn parse_text(text: &str) -> Option<Self> {
        crate::ast::type_text::parse(text)
    }
}

#[must_use]
pub const fn int_bounds(name: &str) -> Option<(i128, i128)> {
    match name.as_bytes() {
        b"i8" => Some((-128, 128)),
        b"i16" => Some((-32_768, 32_768)),
        b"i32" => Some((-2_147_483_648, 2_147_483_648)),
        b"i64" => Some((-9_223_372_036_854_775_808, 9_223_372_036_854_775_808)),
        b"u8" => Some((0, 256)),
        b"u16" => Some((0, 65_536)),
        b"u32" => Some((0, 4_294_967_296)),
        b"u64" => Some((0, 18_446_744_073_709_551_616)),
        _ => None,
    }
}

#[must_use]
pub fn valid_range(base: &str, lo: i128, hi: i128) -> bool {
    let Some((min, max_exclusive)) = int_bounds(base) else {
        return false;
    };
    lo >= min && hi > lo && hi <= max_exclusive
}

#[must_use]
pub fn valid_range_bounds(base: &str, lo: &ConstExpr, hi: &ConstExpr) -> bool {
    let Some((min, max_exclusive)) = int_bounds(base) else {
        return false;
    };
    match (lo.as_const(), hi.as_const()) {
        (Some(lo), Some(hi)) => valid_range(base, lo, hi),
        (lo, hi) => {
            lo.is_none_or(|value| value >= min && value < max_exclusive)
                && hi.is_none_or(|value| value > min && value <= max_exclusive)
        }
    }
}
