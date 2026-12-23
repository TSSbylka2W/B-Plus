pub const DEFAULT_TILE: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AoSoaLayout {
    pub fields: usize,
    pub field_bytes: usize,
    pub tile: usize,
}

impl AoSoaLayout {
    pub const fn new(fields: usize, field_bytes: usize, tile: usize) -> Option<Self> {
        if fields == 0 || field_bytes == 0 || tile == 0 {
            return None;
        }
        Some(Self {
            fields,
            field_bytes,
            tile,
        })
    }

    pub const fn record_bytes(self) -> usize {
        self.fields.saturating_mul(self.field_bytes)
    }

    pub const fn tile_bytes(self) -> usize {
        self.record_bytes().saturating_mul(self.tile)
    }

    pub fn tiles(self, records: usize) -> usize {
        records.div_ceil(self.tile)
    }

    pub fn padded_records(self, records: usize) -> usize {
        self.tiles(records).saturating_mul(self.tile)
    }

    pub fn output_bytes(self, records: usize) -> Option<usize> {
        self.padded_records(records)
            .checked_mul(self.record_bytes())
    }

    pub fn aos_offset(self, record: usize, field: usize) -> Option<usize> {
        if record >= usize::MAX / self.record_bytes().max(1) || field >= self.fields {
            return None;
        }
        let base = record.checked_mul(self.fields)?.checked_add(field)?;
        base.checked_mul(self.field_bytes)
    }

    pub fn aosoa_offset(self, records: usize, record: usize, field: usize) -> Option<usize> {
        if field >= self.fields || record >= self.padded_records(records) {
            return None;
        }
        let tile_index = record / self.tile;
        let lane = record % self.tile;
        let tile_base = tile_index.checked_mul(self.tile_bytes())?;
        let field_base = field
            .checked_mul(self.tile)?
            .checked_mul(self.field_bytes)?;
        tile_base
            .checked_add(field_base)?
            .checked_add(lane.checked_mul(self.field_bytes)?)
    }

    pub fn aos_to_aosoa(self, input: &[u8]) -> Option<Vec<u8>> {
        if !input.len().is_multiple_of(self.record_bytes()) {
            return None;
        }
        let records = input.len() / self.record_bytes();
        let mut output = vec![0_u8; self.output_bytes(records)?];
        for record in 0..records {
            for field in 0..self.fields {
                let source = self.aos_offset(record, field)?;
                let target = self.aosoa_offset(records, record, field)?;
                let bytes = input.get(source..source + self.field_bytes)?;
                output
                    .get_mut(target..target + self.field_bytes)?
                    .copy_from_slice(bytes);
            }
        }
        Some(output)
    }

    pub fn aosoa_to_aos(self, input: &[u8]) -> Option<Vec<u8>> {
        let tile_bytes = self.tile_bytes();
        if tile_bytes == 0 || !input.len().is_multiple_of(tile_bytes) {
            return None;
        }
        let padded = (input.len() / tile_bytes).checked_mul(self.tile)?;
        let mut output = Vec::new();
        for record in 0..padded {
            let mut row = vec![0_u8; self.record_bytes()];
            for field in 0..self.fields {
                let source = self.aosoa_offset(padded, record, field)?;
                let target = field.checked_mul(self.field_bytes)?;
                let bytes = input.get(source..source + self.field_bytes)?;
                row.get_mut(target..target + self.field_bytes)?
                    .copy_from_slice(bytes);
            }
            output.extend_from_slice(&row);
        }
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::{AoSoaLayout, DEFAULT_TILE};

    fn sample(records: usize, fields: usize, field_bytes: usize) -> Vec<u8> {
        let mut data = Vec::new();
        for record in 0..records {
            for field in 0..fields {
                for byte in 0..field_bytes {
                    data.push(u8::try_from((record * 17 + field * 5 + byte) % 256).unwrap_or(0));
                }
            }
        }
        data
    }

    #[test]
    fn round_trips_partial_tiles() {
        let Some(layout) = AoSoaLayout::new(4, 2, DEFAULT_TILE) else {
            return;
        };
        for records in [1, 3, 8, 11, 17] {
            let aos = sample(records, 4, 2);
            let Some(aosoa) = layout.aos_to_aosoa(&aos) else {
                panic!("conversion failed");
            };
            assert_eq!(aosoa.len(), layout.output_bytes(records).unwrap_or(0));
            let Some(back) = layout.aosoa_to_aos(&aosoa) else {
                panic!("reverse conversion failed");
            };
            assert_eq!(&back[..aos.len()], &aos[..]);
        }
    }

    #[test]
    fn fields_are_grouped_within_each_tile() {
        let Some(layout) = AoSoaLayout::new(2, 1, 4) else {
            return;
        };
        let input = [1_u8, 2, 3, 4, 5, 6, 7, 8];
        let Some(output) = layout.aos_to_aosoa(&input) else {
            panic!("conversion failed");
        };
        assert_eq!(output, vec![1, 3, 5, 7, 2, 4, 6, 8]);
    }

    #[test]
    fn rejects_bad_dimensions_and_shapes() {
        assert!(AoSoaLayout::new(0, 1, 4).is_none());
        assert!(AoSoaLayout::new(1, 0, 4).is_none());
        assert!(AoSoaLayout::new(1, 1, 0).is_none());
        let Some(layout) = AoSoaLayout::new(2, 2, 4) else {
            return;
        };
        assert!(layout.aos_to_aosoa(&[1, 2, 3]).is_none());
        assert!(layout.aosoa_to_aos(&[1, 2, 3, 4, 5]).is_none());
    }
}
