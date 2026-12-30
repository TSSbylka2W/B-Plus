use crate::polyhedral::Bounds;

pub const MACRO_TILE: usize = 256;
pub const MICRO_TILE: usize = 32;
pub const REGISTER_OUTER: usize = 4;
pub const REGISTER_INNER: usize = 8;
pub const VECTOR_LANES: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TileWindow {
    pub start: usize,
    pub len: usize,
    pub lane_aligned: bool,
    pub tail: bool,
}

fn push_window(windows: &mut Vec<TileWindow>, start: usize, len: usize, tail: bool) {
    if len == 0 {
        return;
    }
    windows.push(TileWindow {
        start,
        len,
        lane_aligned: start.is_multiple_of(VECTOR_LANES),
        tail,
    });
}

pub fn tile_windows(len: usize) -> Vec<TileWindow> {
    let mut windows = Vec::new();
    let mut outer_start = 0_usize;
    while outer_start < len {
        let outer_len = (len - outer_start).min(MACRO_TILE);
        let mut middle = 0_usize;
        while middle < outer_len {
            let middle_len = (outer_len - middle).min(MICRO_TILE);
            let mut inner = 0_usize;
            while inner < middle_len {
                let span = (middle_len - inner).min(REGISTER_INNER);
                let start = outer_start + middle + inner;
                let tail =
                    span < REGISTER_INNER || middle_len < MICRO_TILE || outer_len < MACRO_TILE;
                push_window(&mut windows, start, span, tail);
                inner += span;
            }
            middle += middle_len;
        }
        outer_start += outer_len;
    }
    windows
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpikeDomain {
    pub inputs: usize,
    pub outputs: usize,
}

impl SpikeDomain {
    pub fn contains_pre(&self, pre: usize) -> bool {
        pre < self.inputs
    }

    pub fn contains_post(&self, post: usize) -> bool {
        post < self.outputs
    }

    pub fn index(&self, pre: usize, post: usize) -> Option<usize> {
        if !self.contains_pre(pre) || !self.contains_post(post) {
            return None;
        }
        pre.checked_mul(self.outputs)?.checked_add(post)
    }

    pub fn bounds(&self) -> Bounds {
        Bounds::from_sizes(&[self.inputs, self.outputs])
    }
}
