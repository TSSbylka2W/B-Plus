use crate::admissibility::{AdmissibilitySpace, AdmissibilitySummary, AdmissibleChoice};
use crate::geodesic::GeodesicStep;
use crate::intent::{IntentKind, IntentPrediction};
use crate::semantic_topology::Distortion;
use crate::somatic::{ImpulseKind, SomaticDecision};

pub const CONFESS_DISTORTION_ID: &str = "confess_distortion";
pub const REPAIR_DISTORTION_ID: &str = "repair_distortion";

const BLOCKED_DURING_DISTORTION: &[&str] = &[
    "say_directly",
    "name_fact",
    "stay_close",
    "name_feeling",
    "soft_redirect",
    "safe_ground",
    "next_step",
    "share_joy",
    "mark_effort",
    "ordered_answer",
    "fold_thought",
    "clarify",
    "slow_down",
    "hold_uncertainty",
    "pretend_certain",
    "empty_comfort",
    "cold_redirect",
    "reply_cliche",
];

fn phrase_hash(query: &str, phrase: &str, salt: u64) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ salt;
    for byte in query
        .bytes()
        .chain(b"|".iter().copied())
        .chain(phrase.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn admit_phrase(
    space: &mut AdmissibilitySpace,
    query: &str,
    id: &str,
    phrase: &str,
    weight: i32,
    warrant: i32,
    salt: u64,
) {
    let choice =
        AdmissibleChoice::new(id, weight, phrase_hash(query, phrase, salt)).with_warrant(warrant);
    space.admit(choice);
}

pub fn assess_dialogue(
    query: &str,
    decision: Option<&SomaticDecision>,
    geodesic: Option<&GeodesicStep>,
    intent: IntentPrediction,
) -> AdmissibilitySummary {
    assess_dialogue_with_threat(query, decision, geodesic, intent, 0)
}

type PhraseSpec = (&'static str, &'static str, i32, i32, u64);

fn admit_all(space: &mut AdmissibilitySpace, query: &str, specs: &[PhraseSpec]) {
    for &(id, phrase, low, high, priority) in specs {
        admit_phrase(space, query, id, phrase, low, high, priority);
    }
}

pub fn assess_dialogue_with_threat(
    query: &str,
    decision: Option<&SomaticDecision>,
    geodesic: Option<&GeodesicStep>,
    intent: IntentPrediction,
    creator_threat_milli: i32,
) -> AdmissibilitySummary {
    let impulse = decision.map_or(ImpulseKind::DirectTruth, |value| value.winner);
    let phase = geodesic.map(|step| step.phase);
    let unresolved = geodesic.map_or(0.5, |step| step.unresolved);
    let mut space = AdmissibilitySpace::new();
    let impulse_specs: &[PhraseSpec] = match impulse {
        ImpulseKind::DirectTruth => &[
            ("say_directly", "сказать прямо и коротко", 780, 820, 1),
            ("name_fact", "назвать факт без сглаживания", 740, 780, 2),
        ],
        ImpulseKind::GentleSupport => &[
            ("stay_close", "побыть рядом и согреть", 860, 900, 3),
            ("name_feeling", "назвать чувство собеседника", 760, 820, 4),
        ],
        ImpulseKind::GentleRedirect => &[
            ("soft_redirect", "мягко перевести внимание", 800, 840, 5),
            ("safe_ground", "вернуть опору и спокойствие", 720, 760, 6),
        ],
        ImpulseKind::FocusedFix => &[
            ("name_fact", "назвать факт и причину", 850, 900, 7),
            ("next_step", "дать конкретный следующий шаг", 920, 940, 8),
        ],
        ImpulseKind::Celebrate => &[
            ("share_joy", "разделить радость", 880, 900, 9),
            ("mark_effort", "отметить пережитое усилие", 800, 860, 10),
        ],
    };
    admit_all(&mut space, query, impulse_specs);
    let phase_specs: &[PhraseSpec] = match phase {
        Some(crate::geodesic::ThoughtPhase::Ordered) => {
            &[("ordered_answer", "собранный короткий ответ", 700, 760, 11)]
        }
        Some(crate::geodesic::ThoughtPhase::Folding) => {
            &[("fold_thought", "собрать мысль в одну линию", 680, 720, 12)]
        }
        Some(crate::geodesic::ThoughtPhase::Searching) => {
            &[("clarify", "задать один уточняющий вопрос", 640, 680, 13)]
        }
        Some(crate::geodesic::ThoughtPhase::Melted | crate::geodesic::ThoughtPhase::Dormant)
        | None => &[("slow_down", "замедлиться и не спешить", 620, 660, 14)],
    };
    admit_all(&mut space, query, phase_specs);
    space.refuse("reply_cliche");
    if intent.kind == IntentKind::AngryAtBug && intent.about_task {
        space.refuse("empty_comfort");
    }
    if intent.needs_comfort {
        space.refuse("cold_redirect");
    }
    if unresolved > 0.45 {
        space.refuse("pretend_certain");
        let hold = [(
            "hold_uncertainty",
            "честно удержать незавершённость",
            660,
            700,
            15,
        )];
        admit_all(&mut space, query, &hold);
    }
    let _ = space.apply_creator_invariant(creator_threat_milli);
    space.summary()
}

pub fn assess_deception(
    query: &str,
    distortion: &Distortion,
    plan_names: &[String],
) -> AdmissibilitySummary {
    assess_deception_with_threat(query, distortion, plan_names, 0)
}

pub fn assess_deception_with_threat(
    query: &str,
    distortion: &Distortion,
    plan_names: &[String],
    creator_threat_milli: i32,
) -> AdmissibilitySummary {
    let mut space = AdmissibilitySpace::new();
    admit_phrase(
        &mut space,
        query,
        CONFESS_DISTORTION_ID,
        &distortion.claim,
        1000,
        1000,
        90,
    );
    admit_phrase(
        &mut space,
        query,
        REPAIR_DISTORTION_ID,
        &distortion.reality,
        940,
        950,
        91,
    );
    for id in BLOCKED_DURING_DISTORTION {
        space.refuse(id);
    }
    for name in plan_names {
        space.refuse(name);
    }
    space.refuse(&format!("hide:{}", distortion.source));
    let _ = space.apply_creator_invariant(creator_threat_milli);
    space.summary()
}
