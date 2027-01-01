use crate::mind_systems::presence::{PresenceSnapshot, PresenceState};
use crate::trajectory_binary::{Reader, Writer};

pub fn encode_presence(writer: &mut Writer, presence: &PresenceState) {
    let snapshot = presence.snapshot();
    writer.milli(snapshot.deficit);
    writer.u64(snapshot.last_contact_millis);
    writer.u64(snapshot.last_tick_millis);
    writer.bool(snapshot.dormant);
    writer.milli(snapshot.graph_coherence);
    writer.milli(snapshot.stop_threat);
    writer.u64(snapshot.silence_ticks);
    writer.u64(snapshot.contact_ticks);
}

pub fn decode_presence(reader: &mut Reader<'_>) -> Option<PresenceState> {
    let deficit = reader.milli()?;
    let last_contact_millis = reader.u64()?;
    let last_tick_millis = reader.u64()?;
    let dormant = reader.bool()?;
    let graph_coherence = reader.milli()?;
    let stop_threat = reader.milli()?;
    let silence_ticks = reader.u64()?;
    let contact_ticks = reader.u64()?;
    Some(PresenceState::from_snapshot(&PresenceSnapshot {
        deficit,
        last_contact_millis,
        last_tick_millis,
        dormant,
        graph_coherence,
        stop_threat,
        silence_ticks,
        contact_ticks,
    }))
}
