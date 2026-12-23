use crate::SynthError;
use bpc_diagnostics::ByteSpan;

pub type Edit = (ByteSpan, String);

pub fn slice(source: &str, span: ByteSpan) -> Result<&str, SynthError> {
    let start = usize::try_from(span.start())
        .map_err(|_| SynthError::new("byte span start does not fit in memory"))?;
    let end = usize::try_from(span.end())
        .map_err(|_| SynthError::new("byte span end does not fit in memory"))?;
    source
        .get(start..end)
        .ok_or_else(|| SynthError::new("byte span is out of bounds"))
}

pub fn splice(source: &str, span: ByteSpan, edits: &mut [Edit]) -> Result<String, SynthError> {
    edits.sort_by_key(|(edit_span, _)| edit_span.start());
    let start = usize::try_from(span.start())
        .map_err(|_| SynthError::new("byte span start does not fit in memory"))?;
    let end = usize::try_from(span.end())
        .map_err(|_| SynthError::new("byte span end does not fit in memory"))?;
    source
        .get(start..end)
        .ok_or_else(|| SynthError::new("byte span is out of bounds"))?;
    let mut output = String::new();
    let mut cursor = start;
    for (edit_span, text) in edits {
        let edit_start = usize::try_from(edit_span.start())
            .map_err(|_| SynthError::new("edit span start does not fit in memory"))?;
        let edit_end = usize::try_from(edit_span.end())
            .map_err(|_| SynthError::new("edit span end does not fit in memory"))?;
        if edit_start < cursor || edit_end > end || edit_end < edit_start {
            return Err(SynthError::new("overlapping or out-of-range source edits"));
        }
        let unchanged = source
            .get(cursor..edit_start)
            .ok_or_else(|| SynthError::new("edit span is out of bounds"))?;
        output.push_str(unchanged);
        output.push_str(text);
        cursor = edit_end;
    }
    let tail = source
        .get(cursor..end)
        .ok_or_else(|| SynthError::new("edit span is out of bounds"))?;
    output.push_str(tail);
    Ok(output)
}
