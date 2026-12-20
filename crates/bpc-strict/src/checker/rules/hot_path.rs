use super::Rules;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Attribute, FunctionItem};

pub const MAX_CORE_INDEX: i64 = 63;

pub fn is_hot_path(attributes: &[Attribute]) -> bool {
    attributes
        .iter()
        .any(|attribute| attribute.name == "hot_path")
}

fn parse_core(raw: &str) -> Option<i64> {
    let value = raw.replace('_', "").parse::<i64>().ok()?;
    (0..=MAX_CORE_INDEX).contains(&value).then_some(value)
}

impl Rules<'_> {
    pub(super) fn check_performance_attributes(
        &mut self,
        function: &FunctionItem,
        item_span: ByteSpan,
    ) {
        let mut pins = function
            .attributes
            .iter()
            .filter(|attribute| attribute.name == "pin_core");
        if let Some(attribute) = pins.next()
            && (pins.next().is_some() || attribute.arg.as_deref().and_then(parse_core).is_none())
        {
            self.report(
                "E0466",
                format!(
                    "function `{}` has an invalid `#[pin_core(...)]` attribute",
                    function.name
                ),
                attribute.span,
                &format!("use one `#[pin_core(N)]` attribute with 0 <= N <= {MAX_CORE_INDEX}"),
            );
        }
        let mut hot = function
            .attributes
            .iter()
            .filter(|attribute| attribute.name == "hot_path");
        if let Some(attribute) = hot.next()
            && (hot.next().is_some() || attribute.arg.is_some())
        {
            self.report(
                "E0466",
                format!(
                    "function `{}` has an invalid `#[hot_path]` attribute",
                    function.name
                ),
                attribute.span,
                "use one argument-free `#[hot_path]` attribute; it implies `#[no_alloc]`, `#[stack_limit]`, and `#[pin_core]`",
            );
        }
        if is_hot_path(&function.attributes) {
            let explicit = function
                .attributes
                .iter()
                .find(|attribute| attribute.name == "stack_limit");
            if let Some(attribute) = explicit
                && let Some(raw) = attribute.arg.as_deref()
                && raw
                    .replace('_', "")
                    .parse::<i64>()
                    .is_ok_and(|value| value <= 0)
            {
                return;
            }
            if super::totality_frame::frame_bytes_function(function, self.checked, self.resolution)
                > super::totality::HOT_PATH_STACK_BYTES
                && explicit.is_none()
            {
                self.report(
                    "E0466",
                    format!(
                        "hot-path function `{}` exceeds the implicit {}-byte stack budget",
                        function.name,
                        super::totality::HOT_PATH_STACK_BYTES
                    ),
                    item_span,
                    "move large locals out of the hot path or set an explicit `#[stack_limit(N)]`",
                );
            }
        }
    }
}
