use crate::senses::{SensoryEvent, SensoryKind};
use std::collections::VecDeque;

const TEMPO_WINDOW_MILLIS: u64 = 60_000;
const PAUSE_WINDOW_MILLIS: u64 = 120_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TempoState {
    Idle,
    Calm,
    Refactoring,
    IntenseDebug,
    Paused,
}

#[derive(Clone, Debug)]
pub struct DeveloperTempo {
    saves: VecDeque<u64>,
    builds: VecDeque<u64>,
    last_event: u64,
    window_millis: u64,
}

impl Default for DeveloperTempo {
    fn default() -> Self {
        Self {
            saves: VecDeque::new(),
            builds: VecDeque::new(),
            last_event: 0,
            window_millis: TEMPO_WINDOW_MILLIS,
        }
    }
}

fn count_within(queue: &VecDeque<u64>, now_millis: u64, window_millis: u64) -> u32 {
    let cutoff = now_millis.saturating_sub(window_millis);
    let count = queue
        .iter()
        .filter(|&&time| time >= cutoff && time <= now_millis)
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn trim_queue(queue: &mut VecDeque<u64>, cutoff: u64) {
    while queue.front().is_some_and(|&time| time < cutoff) {
        queue.pop_front();
    }
}

impl DeveloperTempo {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(&mut self, event: &SensoryEvent) {
        if event.kind == SensoryKind::Idle {
            return;
        }
        self.last_event = self.last_event.max(event.timestamp_millis);
        match event.kind {
            SensoryKind::FileModified | SensoryKind::FileCreated => {
                self.saves.push_back(event.timestamp_millis);
            }
            SensoryKind::Build | SensoryKind::CompilerError => {
                self.builds.push_back(event.timestamp_millis);
            }
            _ => {}
        }
        let cutoff = self.last_event.saturating_sub(self.window_millis);
        trim_queue(&mut self.saves, cutoff);
        trim_queue(&mut self.builds, cutoff);
    }

    pub fn observe_all(&mut self, events: &[SensoryEvent]) {
        for event in events {
            self.observe(event);
        }
    }

    pub fn save_rate(&self, now_millis: u64) -> u32 {
        count_within(&self.saves, now_millis, TEMPO_WINDOW_MILLIS)
    }

    pub fn recent_save_rate(&self, now_millis: u64) -> u32 {
        count_within(&self.saves, now_millis, 10_000)
    }

    pub fn state(&self, now_millis: u64) -> TempoState {
        if self.last_event == 0 {
            return TempoState::Idle;
        }
        if now_millis.saturating_sub(self.last_event) >= PAUSE_WINDOW_MILLIS {
            return TempoState::Paused;
        }
        let recent_saves = count_within(&self.saves, now_millis, 10_000);
        let minute_saves = self.save_rate(now_millis);
        let minute_builds = count_within(&self.builds, now_millis, TEMPO_WINDOW_MILLIS);
        if minute_builds >= 2 || recent_saves >= 4 {
            return TempoState::IntenseDebug;
        }
        if minute_saves >= 2 {
            return TempoState::Refactoring;
        }
        if minute_saves == 0 && now_millis.saturating_sub(self.last_event) >= 30_000 {
            return TempoState::Idle;
        }
        TempoState::Calm
    }
}

#[derive(Clone, Debug, Default)]
pub struct SensoryBus {
    events: Vec<SensoryEvent>,
}

impl SensoryBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, event: SensoryEvent) {
        self.events.push(event);
    }

    pub fn extend(&mut self, events: impl IntoIterator<Item = SensoryEvent>) {
        self.events.extend(events);
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn has_interrupt(&self) -> bool {
        self.events.iter().any(SensoryEvent::is_interrupt)
    }

    pub fn drain_sorted(&mut self) -> Vec<SensoryEvent> {
        let mut events = std::mem::take(&mut self.events);
        events.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then(left.timestamp_millis.cmp(&right.timestamp_millis))
        });
        events
    }
}
