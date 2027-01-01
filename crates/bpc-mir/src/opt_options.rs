use std::cell::RefCell;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PhaseOrder {
    #[default]
    Default,
    BitPackFirst,
    PolyhedralFirst,
    LutFirst,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OptimizeOptions {
    pub flags: u8,
    pub force_tile_l1: Option<usize>,
    pub force_lanes: Option<usize>,
    pub lut_max_entries: Option<usize>,
    pub phase_order: PhaseOrder,
}

impl OptimizeOptions {
    pub const FULL_GRANLUND: u8 = 1 << 0;
    pub const VECTORIZE_FIRST: u8 = 1 << 1;
    pub const VECTORIZE_SECOND: u8 = 1 << 2;
    pub const FORCE_UNROLL: u8 = 1 << 3;
    pub const SPECULATE_BRANCHES: u8 = 1 << 4;
    pub const PACK_SCALARS: u8 = 1 << 5;

    pub fn granlund() -> Self {
        Self {
            flags: Self::FULL_GRANLUND,
            ..Self::default()
        }
    }

    pub const fn full_granlund(self) -> bool {
        self.flags & Self::FULL_GRANLUND != 0
    }

    pub const fn vectorize_first(self) -> bool {
        self.flags & Self::VECTORIZE_FIRST != 0
    }

    pub const fn vectorize_second(self) -> bool {
        self.flags & Self::VECTORIZE_SECOND != 0
    }

    pub const fn force_unroll(self) -> bool {
        self.flags & Self::FORCE_UNROLL != 0
    }

    pub const fn speculate_branches(self) -> bool {
        self.flags & Self::SPECULATE_BRANCHES != 0
    }

    pub const fn pack_scalars(self) -> bool {
        self.flags & Self::PACK_SCALARS != 0
    }
}

impl Default for OptimizeOptions {
    fn default() -> Self {
        Self {
            flags: Self::VECTORIZE_SECOND,
            force_tile_l1: None,
            force_lanes: None,
            lut_max_entries: None,
            phase_order: PhaseOrder::Default,
        }
    }
}

fn initial_options() -> Option<OptimizeOptions> {
    None
}

thread_local! {
    static ACTIVE: RefCell<Option<OptimizeOptions>> = RefCell::new(initial_options());
}

pub fn current_options() -> OptimizeOptions {
    ACTIVE.with(|slot| (*slot.borrow()).unwrap_or_default())
}

pub struct ActiveGuard {
    previous: Option<OptimizeOptions>,
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        let previous = self.previous;
        ACTIVE.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

pub fn activate(options: OptimizeOptions) -> ActiveGuard {
    let previous = ACTIVE.with(|slot| {
        let mut state = slot.borrow_mut();
        let previous = *state;
        *state = Some(options);
        previous
    });
    ActiveGuard { previous }
}
