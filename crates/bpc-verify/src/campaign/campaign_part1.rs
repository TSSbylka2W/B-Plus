use super::{
    CampaignConfig, DifferentialReport, Mismatch, append_mismatches, evaluate, generate,
    lower_source, mutate, remember, shrink_failing, summarize_diagnostics,
};
pub fn run_campaign(config: &CampaignConfig) -> DifferentialReport {
    let mut report = DifferentialReport::empty();
    let mut compared: Vec<&'static str> = Vec::new();
    let mut previous_seed = config.seed;
    for index in 0..config.programs {
        let offset = u64::try_from(index)
            .unwrap_or(0)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let seed = config.seed.wrapping_add(offset);
        let generated = if index % 4 == 3 {
            mutate(previous_seed, seed)
        } else {
            generate(seed)
        };
        previous_seed = generated.seed;
        report.checked = report.checked.saturating_add(1);
        let file = format!("generated_{seed}.bplus");
        match lower_source(&generated.source, &file) {
            Ok(program) => {
                let source = &generated.source;
                let evaluation = evaluate(&program, source, config);
                if !evaluation.raw.is_empty() {
                    let shrunk = if report.mismatches.is_empty() {
                        shrink_failing(source, &file, config)
                    } else {
                        source.clone()
                    };
                    append_mismatches(&mut report, source, &shrunk, &evaluation.raw);
                }
                remember(&mut report, &mut compared, evaluation);
            }
            Err(diagnostics) => {
                report.mismatches.push(Mismatch {
                    code: "V7-GEN-INVALID",
                    engine: "generator".to_owned(),
                    detail: summarize_diagnostics(&diagnostics),
                    source: generated.source.clone(),
                    shrunk: generated.source,
                });
            }
        }
    }
    report.engines_compared = compared.len();
    report
}
