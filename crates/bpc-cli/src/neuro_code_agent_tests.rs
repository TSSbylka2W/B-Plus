use crate::neuro_code_agent::parse_task;
use bpc_neuro::neuro_agent::EditMode;

fn blueprint(extra: &str) -> String {
    format!(
        "{{\"language\":\"rust\",\"target_file\":\"src/edit.rs\",\"signature\":\"pub fn add(a: i64, b: i64) -> i64\",\"task\":\"return a + b\"{extra}}}"
    )
}

#[test]
fn parses_edit_mode_and_patch_span_forms() {
    let task = parse_task(&blueprint(",\"edit_mode\":\"replace_fn\"")).expect("task");
    assert_eq!(task.edit_mode, EditMode::ReplaceFn);

    let range = parse_task(&blueprint(
        ",\"edit_mode\":\"patch_span\",\"patch_span\":\"3..7\"",
    ))
    .expect("range");
    assert_eq!(range.edit_mode, EditMode::PatchSpan);
    assert_eq!(range.patch_start, Some(3));
    assert_eq!(range.patch_end, Some(7));

    let pair = parse_task(&blueprint(",\"patch_span\":[4,9]")).expect("pair");
    assert_eq!(pair.patch_start, Some(4));
    assert_eq!(pair.patch_end, Some(9));
}

#[test]
fn rejects_unknown_edit_mode_and_inverted_span() {
    assert!(parse_task(&blueprint(",\"edit_mode\":\"rewrite\"")).is_err());
    assert!(
        parse_task(&blueprint(
            ",\"edit_mode\":\"patch_span\",\"patch_span\":\"9..2\""
        ))
        .is_err()
    );
}
