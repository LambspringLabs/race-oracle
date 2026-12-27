//! Six-checker scalar and transition export. An independent LRP2 transcript
//! is mandatory. No file I/O, executable invocation or release side effects.
use crate::cubeless::{Probability, WeightedSum};
use crate::{Error, Oracle, REFERENCE_REVISION, ROLLS};

const LIMIT_BYTES: usize = 4 * 1024 * 1024;
const MAX_ERROR: f64 = 1e-6;

fn expect(stream: &mut &[u8], expected: &[u8]) -> Result<(), Error> {
    *stream = stream
        .strip_prefix(expected)
        .ok_or(Error::ReferenceMismatch)?;
    Ok(())
}

fn expect_row(stream: &mut &[u8], ids: &[u16]) -> Result<(), Error> {
    expect(stream, &(ids.len() as u16).to_le_bytes())?;
    for id in ids {
        expect(stream, &id.to_le_bytes())?;
    }
    Ok(())
}

impl Oracle {
    /// Compare every six-checker edge and every four-checker live pair,
    /// including forced plays and the complete sets of maximizing ties.
    fn check_reference(&self, mut stream: &[u8]) -> Result<(), Error> {
        expect(&mut stream, b"LRP2")?;
        for n in [73_289_u32, 371, 0, 545_699, 11_074, 157] {
            expect(&mut stream, &n.to_le_bytes())?;
        }
        let mut small = Vec::new();
        let mut ranks = vec![u16::MAX; self.boards.len()];
        for (id, &board) in self.boards.iter().enumerate() {
            expect(&mut stream, &board.counts())?;
            for roll in ROLLS {
                expect_row(&mut stream, self.graph.row(id, roll))?;
            }
            if board.checkers() <= 4 {
                ranks[id] = small.len() as u16;
                small.push(board);
            }
        }
        if small.len() != 210 {
            return Err(Error::ReferenceMismatch);
        }
        for board in &small {
            expect(&mut stream, &board.counts())?;
        }
        for &p in &small[1..] {
            for &q in &small[1..] {
                let (bytes, rest) = stream
                    .split_first_chunk::<8>()
                    .ok_or(Error::ReferenceMismatch)?;
                stream = rest;
                let reference = f64::from_le_bytes(*bytes);
                if !(0.0..=1.0).contains(&reference)
                    || (self.value(p, q)? - reference).abs() > 1e-15
                {
                    return Err(Error::ReferenceMismatch);
                }
                for limb in self.at(self.id(p)?, self.id(q)?).numerator() {
                    expect(&mut stream, &limb.to_le_bytes())?;
                }
                for roll in ROLLS {
                    let ids = self
                        .optimal(p, q, roll)?
                        .into_iter()
                        .map(|b| self.id(b).map(|id| ranks[id]))
                        .collect::<Result<Vec<_>, _>>()?;
                    expect_row(&mut stream, &ids)?;
                }
            }
        }
        if !stream.is_empty() {
            return Err(Error::ReferenceMismatch);
        }
        Ok(())
    }

    // Verify terminals and dependencies, then maximize direct win utilities
    // in a separate pass over the complete table.
    fn check_plane(&self) -> Result<(), Error> {
        let n = self.boards.len();
        if self.at(0, 0) != Probability::UNKNOWN {
            return Err(Error::InvalidProbability);
        }
        for id in 1..n {
            if self.at(id, 0) != Probability::ZERO || self.at(0, id) != Probability::ONE {
                return Err(Error::InvalidProbability);
            }
            for roll in ROLLS {
                let row = self.graph.row(id, roll);
                if row.is_empty()
                    || row.iter().any(|&child| {
                        let child = child as usize;
                        child >= id || self.boards[child].pips() >= self.boards[id].pips()
                    })
                {
                    return Err(Error::InvalidDependency);
                }
            }
        }
        if self.values[1..].iter().any(|&v| v > Probability::ONE) {
            return Err(Error::InvalidProbability);
        }
        for q in 1..n {
            for p in 1..n {
                let mut sum = WeightedSum::default();
                for roll in ROLLS {
                    let win = self
                        .graph
                        .row(p, roll)
                        .iter()
                        .map(|&child| self.at(q, child as usize).complement())
                        .max()
                        .ok_or(Error::InvalidDependency)?;
                    sum.add(win, roll.weight());
                }
                if sum.mean()? != self.at(p, q) {
                    return Err(Error::InvalidProbability);
                }
            }
        }
        Ok(())
    }

    /// Produce LR06 only after the independent and full-plane checks pass.
    /// The bytes contain no proof records. Never use f32 to break action ties.
    pub fn verified_export(&self, reference: &[u8]) -> Result<Vec<u8>, Error> {
        if self.limit != 6 {
            return Err(Error::InvalidLimit);
        }
        if self.boards.len() != 924 || self.arc_count() != 69_022 {
            return Err(Error::InvalidDependency);
        }
        self.check_reference(reference)?;
        self.check_plane()?;

        let mut out = Vec::with_capacity(LIMIT_BYTES);
        out.extend_from_slice(b"LR06");
        for n in [
            REFERENCE_REVISION,
            self.boards.len() as u32,
            self.arc_count() as u32,
        ] {
            out.extend(n.to_le_bytes());
        }
        for board in &self.boards {
            out.extend(board.counts());
        }
        out.extend(u32::MAX.to_le_bytes()); // invalid pair (empty, empty)
        for value in &self.values[1..] {
            let exact = value.as_f64();
            let compact = exact as f32;
            if !compact.is_finite() || (f64::from(compact) - exact).abs() > MAX_ERROR {
                return Err(Error::InvalidProbability);
            }
            out.extend(compact.to_le_bytes());
        }
        for &offset in &self.graph.offsets {
            out.extend(offset.to_le_bytes());
        }
        for &child in &self.graph.children {
            out.extend(child.to_le_bytes());
        }
        if out.len() > LIMIT_BYTES {
            return Err(Error::InvalidLimit);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rules;

    #[test]
    fn cycle_missing_edge_unsolved_and_wrong_values_block_verification() {
        let mut table = Oracle::solve(2, Rules::Cubeless).unwrap();
        let original = table.graph.children[0];
        table.graph.children[0] = 1;
        assert_eq!(table.check_plane(), Err(Error::InvalidDependency));
        table.graph.children[0] = original;
        let end = &mut table.graph.offsets[22];
        *end = 0;
        assert_eq!(table.check_plane(), Err(Error::InvalidDependency));
        table.graph.offsets[22] = 1;
        let i = table.boards.len() + 1;
        table.values[i] = Probability::UNKNOWN;
        assert_eq!(table.check_plane(), Err(Error::InvalidProbability));
        table.values[i] = Probability::ZERO;
        assert_eq!(table.check_plane(), Err(Error::InvalidProbability));
        table.values[i] = Probability::ONE;
        table.check_plane().unwrap();
    }
}
