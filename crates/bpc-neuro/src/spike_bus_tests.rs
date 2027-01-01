use super::{
    KIND_DMN, KIND_GEODESIC, RING_CAPACITY, Spike, SpikeBus, SpscRing, pack_spike, unpack_spike,
};

#[test]
fn packed_spike_round_trips_kind_and_magnitude() {
    let spike = Spike {
        kind: KIND_DMN,
        magnitude: 0.75,
    };
    let decoded = unpack_spike(pack_spike(spike));
    assert_eq!(decoded.kind, KIND_DMN);
    assert!((decoded.magnitude - 0.75).abs() < 1.0e-5);
}

#[test]
fn ring_is_bounded_and_reports_overflow() {
    let ring = SpscRing::new();
    for value in 0..RING_CAPACITY {
        assert!(ring.try_push(u64::try_from(value + 1).unwrap_or(0)));
    }
    assert_eq!(ring.len(), RING_CAPACITY);
    assert!(!ring.try_push(7));
    assert_eq!(ring.dropped(), 1);
    let first = ring.try_pop();
    assert_eq!(first, Some(1));
    assert!(ring.try_push(9));
}

#[test]
fn bus_delivers_broadcast_without_echoing_to_sender() {
    let bus = SpikeBus::new(4);
    let spike = Spike {
        kind: KIND_GEODESIC,
        magnitude: 1.25,
    };
    assert_eq!(bus.broadcast(1, spike), 3);
    assert_eq!(bus.drain(1).len(), 0);
    for dest in [0_usize, 2, 3] {
        let drained = bus.drain(dest);
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].kind, KIND_GEODESIC);
        assert!((drained[0].magnitude - 1.25).abs() < 1.0e-5);
    }
    assert_eq!(bus.dropped(), 0);
}
