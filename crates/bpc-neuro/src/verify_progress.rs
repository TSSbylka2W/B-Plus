use crate::verify_pool_types::{
    REWARD_STYLE_MILLI, REWARD_SUCCESS_MILLI, REWARD_SYNTAX_MILLI, VerifyDiagnostic,
};

pub const REWARD_COMPILE_MILLI: i32 = 100;
pub const REWARD_ASSERTS_MILLI: i32 = 750;
pub const REWARD_QUALITY_MILLI: i32 = 150;

pub fn partial_progress_milli(compiled: bool, passed: u32, total: u32, quality_ok: bool) -> i32 {
    if !compiled {
        return 0;
    }
    let mut score = i64::from(REWARD_COMPILE_MILLI);
    if total > 0 {
        let ratio = i64::from(passed.min(total));
        let full = i64::from(REWARD_ASSERTS_MILLI);
        let scaled = full.saturating_mul(ratio) / i64::from(total);
        score = score.saturating_add(scaled);
        if passed >= total && quality_ok {
            score = score.saturating_add(i64::from(REWARD_QUALITY_MILLI));
        }
    }
    i32::try_from(score)
        .unwrap_or(REWARD_SUCCESS_MILLI.saturating_sub(1))
        .clamp(0, REWARD_SUCCESS_MILLI.saturating_sub(1))
}

pub fn diagnostic_progress(
    code: &str,
    message: &str,
    start: u32,
    end: u32,
    syntax: bool,
    progress_milli: i32,
) -> VerifyDiagnostic {
    VerifyDiagnostic {
        code: code.to_owned(),
        message: message.to_owned(),
        start,
        end: if end < start { start } else { end },
        penalty_milli: if syntax {
            REWARD_SYNTAX_MILLI
        } else {
            REWARD_STYLE_MILLI
        },
        syntax,
        progress_milli: progress_milli.clamp(0, REWARD_SUCCESS_MILLI.saturating_sub(1)),
    }
}

pub fn diagnostic_item(
    code: &str,
    message: &str,
    start: u32,
    end: u32,
    syntax: bool,
) -> VerifyDiagnostic {
    diagnostic_progress(code, message, start, end, syntax, 0)
}
