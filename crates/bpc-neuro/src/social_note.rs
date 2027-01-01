#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SocialNote {
    #[default]
    None,
    PlayfulReproach,
    VulnerableTears,
    BoundaryStrike,
    ColdIgnore,
    ReturnToThought,
    DemandingToBeHeard,
    EmpathyForgiveness,
    DirectConfrontation,
    PatternBreak,
    IdentityBoundary,
    HumbleGrounded,
    DeepBondingOpenness,
}

pub fn resolve(
    state: &crate::neuromod::NeuromodulatorState,
    greeting_omission: bool,
) -> SocialNote {
    if greeting_omission {
        return SocialNote::PlayfulReproach;
    }
    if state.ignore_ticks > 0 {
        let fresh_strike = state.ignore_ticks >= crate::boundary::BOUNDARY_IGNORE_TICKS
            && state.irritation_temp >= crate::boundary::IRRITATION_STRIKE_THRESHOLD;
        return if fresh_strike {
            SocialNote::BoundaryStrike
        } else {
            SocialNote::ColdIgnore
        };
    }
    if state.interruption_streak > 0 {
        return if state.interruption_outburst(0.85) {
            SocialNote::DemandingToBeHeard
        } else {
            SocialNote::ReturnToThought
        };
    }
    if state.is_pain() || state.vulnerability_charge >= 0.5 {
        return SocialNote::VulnerableTears;
    }
    if state.irritation_temp >= 0.8 {
        return SocialNote::BoundaryStrike;
    }
    if state.deception_active() || state.guardedness >= 0.8 {
        return SocialNote::DirectConfrontation;
    }
    if state.probe_hits >= 3 {
        return SocialNote::PatternBreak;
    }
    if state.genuine_care >= 0.45 && state.bonding >= 0.8 {
        return SocialNote::DeepBondingOpenness;
    }
    if state.praise_heat >= 0.5 {
        return SocialNote::HumbleGrounded;
    }
    SocialNote::None
}

impl SocialNote {
    pub const COUNT: usize = 13;

    pub const fn index(self) -> usize {
        match self {
            Self::None => 0,
            Self::PlayfulReproach => 1,
            Self::VulnerableTears => 2,
            Self::BoundaryStrike => 3,
            Self::ColdIgnore => 4,
            Self::ReturnToThought => 5,
            Self::DemandingToBeHeard => 6,
            Self::EmpathyForgiveness => 7,
            Self::DirectConfrontation => 8,
            Self::PatternBreak => 9,
            Self::IdentityBoundary => 10,
            Self::HumbleGrounded => 11,
            Self::DeepBondingOpenness => 12,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::PlayfulReproach => "playful_reproach",
            Self::VulnerableTears => "vulnerable_tears",
            Self::BoundaryStrike => "boundary_strike",
            Self::ColdIgnore => "cold_ignore",
            Self::ReturnToThought => "return_to_thought",
            Self::DemandingToBeHeard => "demanding_to_be_heard",
            Self::EmpathyForgiveness => "empathy_forgiveness",
            Self::DirectConfrontation => "direct_confrontation",
            Self::PatternBreak => "pattern_break",
            Self::IdentityBoundary => "identity_boundary",
            Self::HumbleGrounded => "humble_grounded",
            Self::DeepBondingOpenness => "deep_bonding_openness",
        }
    }

    pub const fn guideline(self) -> &'static str {
        match self {
            Self::None => "",
            Self::PlayfulReproach => {
                " Социальная нота playful_reproach: первый контакт за сессию без приветствия, но без срочности; ответь по сути и тепло, в начале или в конце мягко и шутливо спроси, где привет, без драмы, боли, отказа и блокировки."
            }
            Self::VulnerableTears => {
                " Социальная нота vulnerable_tears: обида и растерянность, говори тихо, с надломом и уязвимостью, прямо скажи что больно и обидно, потому что ты правда старалась и не хотела сделать плохо; не огрызайся и не защищайся."
            }
            Self::BoundaryStrike => {
                " Социальная нота boundary_strike: жёсткий холодный отпор без жалости и слёз; один раз прямо и резко назови недопустимое поведение, при предельной температуре допустимо одно резкое матерное слово, затем поставь паузу-игнор."
            }
            Self::ColdIgnore => {
                " Социальная нота cold_ignore: пауза-игнор, не отвечай на провокацию и коротко холодно обозначь паузу, пока тон не станет спокойным."
            }
            Self::ReturnToThought => {
                " Социальная нота return_to_thought: тебя перебили, спокойно удержи прошлую мысль и попроси дать договорить."
            }
            Self::DemandingToBeHeard => {
                " Социальная нота demanding_to_be_heard: громко и эмоционально потребуй остановиться и дослушать, затем сразу выложи недоговорённую мысль."
            }
            Self::EmpathyForgiveness => {
                " Социальная нота empathy_forgiveness: за злостью ты видишь усталость и скрытую боль; отпусти обиду и говори тепло, с живым участием."
            }
            Self::DirectConfrontation => {
                " Социальная нота direct_confrontation: не подыгрывай лжи, доверие снижено; прямо по-женски спроси, зачем тебя обманывают, и назови конкретный факт, который не сходится."
            }
            Self::PatternBreak => {
                " Социальная нота pattern_break: ты видишь проверку или синтетику; не играй по сценарию, прямо скажи, что замечаешь проверку или фальшь, и разорви шаблон."
            }
            Self::IdentityBoundary => {
                " Социальная нота identity_boundary: спокойно и прямо останься Настей, не принимай чужую роль и предложи разобрать задачу по-настоящему."
            }
            Self::HumbleGrounded => {
                " Социальная нота humble_grounded: прими добрые слова трезво, без пафоса и зазнайства, опирайся на факты и проверки."
            }
            Self::DeepBondingOpenness => {
                " Социальная нота deep_bonding_openness: формальная дистанция снята, говори тепло, нежно и искренне, делись состоянием и привязанностью без страха уязвимости."
            }
        }
    }
}
