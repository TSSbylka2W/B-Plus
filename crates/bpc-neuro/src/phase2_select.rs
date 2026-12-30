use crate::phase2_evolve_verify::FormulaCandidateScore;

pub const STATIC_POOL_PER_SEED: usize = 48;

type Entry = (String, FormulaCandidateScore, usize);

fn rank_key(entry: &Entry) -> (u8, i32, i64, i64, i64) {
    let (source, score, _) = entry;
    let tier = if score.passed && score.improved {
        3_u8
    } else if score.passed {
        2_u8
    } else if score.progress_milli > 0 {
        1_u8
    } else {
        0_u8
    };
    let cost = crate::neuro_agent_opt::estimate_cost(source);
    let length = i64::try_from(source.len()).unwrap_or(i64::MAX);
    (
        tier,
        score.reward_milli,
        i64::from(score.progress_milli),
        cost.saturating_neg(),
        length.saturating_neg(),
    )
}

pub fn select_window(
    pool: Vec<String>,
    scores: Vec<FormulaCandidateScore>,
    limit: usize,
) -> (Vec<String>, Vec<FormulaCandidateScore>) {
    let mut entries: Vec<Entry> = pool
        .into_iter()
        .enumerate()
        .map(|(index, source)| {
            let score = scores.get(index).copied().unwrap_or_default();
            (source, score, index)
        })
        .collect();
    if entries.is_empty() || limit == 0 {
        return (Vec::new(), Vec::new());
    }
    let cheapest = entries
        .iter()
        .enumerate()
        .min_by_key(|(_, (source, _, index))| {
            (
                crate::neuro_agent_opt::estimate_cost(source),
                source.len(),
                *index,
            )
        })
        .map(|(position, _)| position)
        .unwrap_or(0);
    let cheapest_entry = entries
        .get(cheapest)
        .cloned()
        .unwrap_or((String::new(), FormulaCandidateScore::default(), 0));
    entries.sort_by(|left, right| {
        rank_key(right)
            .cmp(&rank_key(left))
            .then_with(|| left.2.cmp(&right.2))
    });
    entries.truncate(limit.min(entries.len()));
    if !cheapest_entry.0.is_empty()
        && !entries.iter().any(|entry| entry.2 == cheapest_entry.2)
    {
        if let Some(last) = entries.last_mut() {
            *last = cheapest_entry;
        }
    }
    let sources = entries.iter().map(|entry| entry.0.clone()).collect();
    let picked = entries.iter().map(|entry| entry.1).collect();
    (sources, picked)
}

#[cfg(test)]
mod tests {
    use super::select_window;
    use crate::phase2_evolve_verify::FormulaCandidateScore;

    #[test]
    fn window_prefers_measured_progress_over_cheapest_stub() {
        let pool = vec![
            "a".to_owned(),
            "pub fn f() -> i64 { 0 }".to_owned(),
            "pub fn f() -> i64 { 1 + 2 + 3 }".to_owned(),
        ];
        let scores = vec![
            FormulaCandidateScore::default(),
            FormulaCandidateScore {
                passed: false,
                improved: false,
                reward_milli: -100,
                progress_milli: 600,
                instructions: 0,
            },
            FormulaCandidateScore {
                passed: true,
                improved: true,
                reward_milli: 1000,
                progress_milli: 850,
                instructions: 3,
            },
        ];
        let (sources, picked) = select_window(pool, scores, 2);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0], "pub fn f() -> i64 { 1 + 2 + 3 }");
        assert!(picked[0].passed);
        assert!(sources.iter().any(|item| item == "a"));
    }
}
