use super::{
    AtomicU64, BITPLANE_WORDS, BitPlane256, BitmaskRing, BspScheduler, Ordering, SOMA_THREADS,
    SpinBarrier, thread,
};
impl BspScheduler {
    pub fn new() -> Self {
        Self::with_workers(SOMA_THREADS)
    }
    pub fn with_workers(workers: usize) -> Self {
        let workers = workers.clamp(1, 256);
        let words = workers.saturating_mul(BITPLANE_WORDS);
        let buffer = || (0..words).map(|_| AtomicU64::new(0)).collect();
        Self {
            workers,
            states: vec![BitPlane256::default(); workers],
            buffers: [buffer(), buffer()],
            active: BitmaskRing::new(workers),
            phase1: SpinBarrier::new(),
            phase2: SpinBarrier::new(),
            generation: AtomicU64::new(0),
            flushed: AtomicU64::new(0),
        }
    }
    pub fn run_ticks(&mut self, ticks: usize, seed: u8) {
        let workers = self.workers;
        for tick in 0..ticks {
            let parity = tick % 2;
            let read_parity = 1 - parity;
            let phase1_expected = self.phase1.current();
            let phase2_expected = self.phase2.current();
            let phase1 = &self.phase1;
            let phase2 = &self.phase2;
            let buffers = &self.buffers;
            let flushed = &self.flushed;
            let read = |slot: usize| {
                let base = slot.saturating_mul(BITPLANE_WORDS);
                let mut words = [0_u64; BITPLANE_WORDS];
                for (index, word) in words.iter_mut().enumerate() {
                    *word = buffers[read_parity]
                        .get(base.saturating_add(index))
                        .map_or(0, |cell| cell.load(Ordering::Acquire));
                }
                BitPlane256 { words }
            };
            let write = |slot: usize, mask: BitPlane256| {
                let base = slot.saturating_mul(BITPLANE_WORDS);
                for (index, word) in mask.words.iter().enumerate() {
                    if let Some(cell) = buffers[parity].get(base.saturating_add(index)) {
                        cell.store(*word, Ordering::Release);
                    }
                }
            };
            let masks = thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for (worker, state) in self.states.chunks_mut(1).enumerate() {
                    let read = &read;
                    let write = &write;
                    handles.push(scope.spawn(move || {
                        let Some(local) = state.first_mut() else {
                            return BitPlane256::default();
                        };
                        let incoming = read(worker.saturating_add(1) % workers);
                        let weight = u8::try_from(worker % 3).unwrap_or(0);
                        local.weighted_saturating_add(1_u8.saturating_add(weight), seed);
                        local.combine_saturating(incoming);
                        let mask = BitPlane256 {
                            words: [
                                local.words[0] & incoming.words[0],
                                local.words[1] | incoming.words[1],
                                local.words[2] ^ incoming.words[2],
                                local.words[3] & !incoming.words[3],
                            ],
                        };
                        phase1.wait(phase1_expected, workers);
                        write(worker, mask);
                        phase2.wait(phase2_expected, workers);
                        if worker == 0 {
                            flushed.fetch_add(1, Ordering::Release);
                        }
                        mask
                    }));
                }
                handles
                    .into_iter()
                    .filter_map(|handle| handle.join().ok())
                    .collect::<Vec<_>>()
            });
            for (worker, mask) in masks.iter().enumerate() {
                if mask.words.iter().any(|word| *word != 0) {
                    self.active.set(worker);
                } else {
                    self.active.clear(worker);
                }
            }
            self.generation.fetch_add(1, Ordering::Release);
        }
    }
}

impl Default for BspScheduler {
    fn default() -> Self {
        Self::new()
    }
}
