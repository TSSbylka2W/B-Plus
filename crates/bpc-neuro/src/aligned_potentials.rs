use std::ops::{Index, IndexMut};

pub const POTENTIALS_PER_LINE: usize = 64;

#[repr(align(64))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PotentialLine {
    values: [i16; POTENTIALS_PER_LINE],
}

impl Default for PotentialLine {
    fn default() -> Self {
        Self {
            values: [0_i16; POTENTIALS_PER_LINE],
        }
    }
}

impl PotentialLine {
    pub fn values(&self) -> &[i16; POTENTIALS_PER_LINE] {
        &self.values
    }

    pub fn values_mut(&mut self) -> &mut [i16; POTENTIALS_PER_LINE] {
        &mut self.values
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AlignedPotentials {
    len: usize,
    lines: Vec<PotentialLine>,
}

impl AlignedPotentials {
    pub fn new(len: usize) -> Self {
        let count = len.div_ceil(POTENTIALS_PER_LINE);
        Self {
            len,
            lines: vec![PotentialLine::default(); count],
        }
    }

    pub fn from_values(values: &[i16]) -> Self {
        let mut out = Self::new(values.len());
        for (index, &value) in values.iter().enumerate() {
            if let Some(slot) = out.get_mut(index) {
                *slot = value;
            }
        }
        out
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn fill(&mut self, value: i16) {
        for slot in self.iter_mut() {
            *slot = value;
        }
    }

    pub fn get(&self, index: usize) -> Option<i16> {
        if index >= self.len {
            return None;
        }
        let line = self.lines.get(index / POTENTIALS_PER_LINE)?;
        line.values().get(index % POTENTIALS_PER_LINE).copied()
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut i16> {
        if index >= self.len {
            return None;
        }
        let line = self.lines.get_mut(index / POTENTIALS_PER_LINE)?;
        line.values_mut().get_mut(index % POTENTIALS_PER_LINE)
    }

    pub fn lines(&self) -> &[PotentialLine] {
        &self.lines
    }

    pub fn lines_mut(&mut self) -> &mut [PotentialLine] {
        &mut self.lines
    }

    pub fn iter(&self) -> impl Iterator<Item = i16> + '_ {
        self.lines
            .iter()
            .flat_map(|line| line.values().iter().copied())
            .take(self.len)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut i16> + '_ {
        self.lines
            .iter_mut()
            .flat_map(|line| line.values_mut().iter_mut())
            .take(self.len)
    }
}

impl From<Vec<i16>> for AlignedPotentials {
    fn from(values: Vec<i16>) -> Self {
        Self::from_values(&values)
    }
}

impl Index<usize> for AlignedPotentials {
    type Output = i16;

    fn index(&self, index: usize) -> &Self::Output {
        &self.lines[index / POTENTIALS_PER_LINE].values[index % POTENTIALS_PER_LINE]
    }
}

impl IndexMut<usize> for AlignedPotentials {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        let line = &mut self.lines[index / POTENTIALS_PER_LINE];
        &mut line.values[index % POTENTIALS_PER_LINE]
    }
}
