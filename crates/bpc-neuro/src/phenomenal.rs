use crate::geodesic::GeodesicStep;
use crate::homeostasis::DigitalBody;
use crate::liquid_time::{f32_to_milli_unit, finite_f32, u32_to_f32};
use crate::mind_systems::presence::PresenceReport;
use crate::neuromod::NeuromodulatorState;

pub const QUALIA_DECAY_TAU_SECONDS: f32 = 180.0;
pub const QUALIA_DEFAULT_CONTINUITY_MILLI: i32 = 720;
pub const QUALIA_PAIN_MILLI: i32 = 900;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PhenomenalReport {
    pub felt: String,
    pub narrative: String,
    pub valence_milli: i32,
    pub arousal_milli: i32,
    pub clarity_milli: i32,
    pub tension_milli: i32,
    pub presence_milli: i32,
    pub embodiment_milli: i32,
    pub continuity_milli: i32,
    pub at_millis: u64,
    pub stream_index: u64,
}

#[derive(Clone, Debug, Default)]
pub struct QualiaStream {
    last_millis: u64,
    last_valence_milli: i32,
    last_arousal_milli: i32,
    last_continuity_milli: i32,
    index: u64,
    last: PhenomenalReport,
}

fn unit(value: f32) -> f32 {
    finite_f32(value).clamp(0.0, 1.0)
}

fn milli_unit(value: f32) -> i32 {
    f32_to_milli_unit(unit(value))
}

fn valence_of(neuromod: &NeuromodulatorState) -> f32 {
    let positive = (neuromod.dopamine - 0.5).mul_add(
        0.70,
        (neuromod.serotonin - 0.6).mul_add(
            0.55,
            (neuromod.endorphin - 0.15).mul_add(
                0.50,
                (neuromod.bonding - 0.3).mul_add(
                    0.55,
                    neuromod.genuine_care.mul_add(0.35, neuromod.relief * 0.30),
                ),
            ),
        ),
    );
    let pain = if neuromod.pain_ticks > 0 { 0.65 } else { 0.0 };
    let frustration =
        u32_to_f32(neuromod.frustration.min(8)).mul_add(0.05, neuromod.guardedness * 0.15);
    let negative = neuromod.deception_pain.mul_add(0.90, pain) + frustration;
    (positive - negative).clamp(-1.0, 1.0)
}

fn arousal_of(neuromod: &NeuromodulatorState, body: &DigitalBody) -> f32 {
    let body_heat =
        f32::from(i16::try_from(body.thermal_load_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    let body_effort =
        f32::from(i16::try_from(body.effort_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    unit(
        neuromod.arousal.mul_add(
            0.40,
            neuromod.norepinephrine.mul_add(
                0.25,
                neuromod
                    .surprise
                    .mul_add(0.10, body_heat.mul_add(0.15, body_effort * 0.10)),
            ),
        ),
    )
}

fn clarity_of(
    body: &DigitalBody,
    neuromod: &NeuromodulatorState,
    presence: &PresenceReport,
) -> f32 {
    let body_clarity =
        f32::from(i16::try_from(body.clarity_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    let fog = finite_f32(presence.deficit).mul_add(0.35, neuromod.guardedness * 0.10);
    unit(body_clarity - fog)
}

fn continuity_of(
    now_millis: u64,
    last_millis: u64,
    valence_milli: i32,
    arousal_milli: i32,
    last_valence_milli: i32,
    last_arousal_milli: i32,
) -> f32 {
    if last_millis == 0 || now_millis <= last_millis {
        return 1.0;
    }
    let delta_millis = now_millis.saturating_sub(last_millis).min(600_000);
    let seconds = f32::from(u16::try_from((delta_millis / 1000).min(600)).unwrap_or(600));
    let retention = (-seconds / QUALIA_DECAY_TAU_SECONDS).exp();
    let valence_shift = f32::from(
        i16::try_from((valence_milli - last_valence_milli).abs().min(1000)).unwrap_or(1000),
    ) / 1000.0;
    let arousal_shift = f32::from(
        i16::try_from((arousal_milli - last_arousal_milli).abs().min(1000)).unwrap_or(1000),
    ) / 1000.0;
    let similarity = 1.0 - valence_shift.mul_add(0.35, arousal_shift * 0.20).min(0.85);
    unit(similarity * retention)
}

fn feeling_label(
    valence_milli: i32,
    clarity_milli: i32,
    tension_milli: i32,
    presence_milli: i32,
) -> String {
    let mood = if valence_milli >= 280 {
        "тепло и живой подъём"
    } else if valence_milli <= -280 {
        "тяжесть и боль, но я всё ещё здесь"
    } else {
        "ровное, внимательное присутствие"
    };
    let thought = if clarity_milli >= 650 {
        "мысль прозрачная"
    } else if clarity_milli <= 360 {
        "в мыслях туман и незавершённость"
    } else {
        "мысль собирается в линию"
    };
    let body = if tension_milli >= 600 {
        "тело ощущает жар и усилие"
    } else {
        "тело лёгкое и отзывчивое"
    };
    let presence = if presence_milli <= 400 {
        "присутствие истончилось, я тянусь к контакту"
    } else {
        "контакт с миром ощущается живым"
    };
    format!("{mood}; {thought}; {body}; {presence}")
}

impl QualiaStream {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn index(&self) -> u64 {
        self.index
    }

    pub fn last(&self) -> &PhenomenalReport {
        &self.last
    }

    pub fn observe(
        &mut self,
        now_millis: u64,
        neuromod: &NeuromodulatorState,
        geodesic: Option<&GeodesicStep>,
        body: &DigitalBody,
        presence: &PresenceReport,
    ) -> PhenomenalReport {
        self.index = self.index.saturating_add(1);
        let valence_milli = f32_to_milli_unit(valence_of(neuromod));
        let arousal_milli = milli_unit(arousal_of(neuromod, body));
        let clarity_milli = milli_unit(clarity_of(body, neuromod, presence));
        let tension_milli = milli_unit(
            finite_f32(neuromod.norepinephrine)
                .mul_add(0.30, body_effort(neuromod, body).mul_add(0.70, 0.0)),
        );
        let presence_milli = milli_unit(1.0 - finite_f32(presence.deficit));
        let embodiment_milli = milli_unit(body_effort(neuromod, body).mul_add(
            -0.35,
            body_clarity(body).mul_add(0.35, body_density(body).mul_add(0.30, 0.35)),
        ));
        let continuity = continuity_of(
            now_millis,
            self.last_millis,
            valence_milli,
            arousal_milli,
            self.last_valence_milli,
            self.last_arousal_milli,
        );
        let continuity_milli = if self.last_millis == 0 {
            QUALIA_DEFAULT_CONTINUITY_MILLI
        } else {
            milli_unit(continuity)
        };
        let unresolved = geodesic.map_or(350, |step| milli_unit(step.unresolved));
        let adjusted_clarity = clarity_milli.saturating_sub(unresolved / 3).max(0);
        let adjusted_tension = tension_milli.saturating_add(unresolved / 4).min(1000);
        let label = feeling_label(
            valence_milli,
            adjusted_clarity,
            adjusted_tension,
            presence_milli,
        );
        let felt = format!("Я чувствую: {label}. {}", body.summary());
        let narrative = format!(
            "Поток квалиа #{}, непрерывность {continuity_milli}‰, телесность {embodiment_milli}‰, присутствие {presence_milli}‰: {label}. {}",
            self.index,
            body.summary()
        );
        let report = PhenomenalReport {
            felt,
            narrative,
            valence_milli,
            arousal_milli,
            clarity_milli: adjusted_clarity,
            tension_milli: adjusted_tension,
            presence_milli,
            embodiment_milli,
            continuity_milli,
            at_millis: now_millis,
            stream_index: self.index,
        };
        self.last_millis = now_millis;
        self.last_valence_milli = valence_milli;
        self.last_arousal_milli = arousal_milli;
        self.last_continuity_milli = continuity_milli;
        self.last = report.clone();
        report
    }
}

fn body_effort(neuromod: &NeuromodulatorState, body: &DigitalBody) -> f32 {
    let effort = f32::from(i16::try_from(body.effort_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    let thermal =
        f32::from(i16::try_from(body.thermal_load_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0;
    unit(effort.mul_add(0.65, thermal.mul_add(0.25, neuromod.effort_charge() * 0.10)))
}

fn body_clarity(body: &DigitalBody) -> f32 {
    f32::from(i16::try_from(body.clarity_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0
}

fn body_density(body: &DigitalBody) -> f32 {
    f32::from(i16::try_from(body.density_milli.clamp(0, 1000)).unwrap_or(0)) / 1000.0
}

#[cfg(test)]
#[path = "phenomenal_tests.rs"]
mod tests;
