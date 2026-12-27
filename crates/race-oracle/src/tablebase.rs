//! Reader for the independently verified six-checker LR06 export.
use crate::{Board, Error, REFERENCE_REVISION, ROLLS, Roll, transitions::Transitions};

#[path = "sha256.rs"]
mod sha256;

const BOARDS: usize = 924;
const ARCS: usize = 69_022;
const BYTES: usize = 3_636_328;
const _: () = assert!(BYTES <= 4 * 1024 * 1024);
// Pin the output of Oracle::verified_export, including the rounded scalar plane.
const SHA256: &str = "17322693d1e3481fc84dfa80620ef261b67b9f3d15bb61e94b9dd52564274520";

/// Compressed probabilities for display and legal moves in canonical order.
/// Use [`crate::Oracle`] for exact rankings, ties and explanations.
pub struct Tablebase {
    boards: Vec<Board>,
    ids: Vec<u16>,
    values: Vec<f32>,
    graph: Transitions,
}

impl std::fmt::Debug for Tablebase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tablebase")
            .field("boards", &self.board_count())
            .field("arcs", &self.arc_count())
            .finish_non_exhaustive()
    }
}

// Six checkers (including those off) and six point separators fit in 12 bits.
// Set the separator bits only. Trailing zeros represent borne-off checkers.
fn key(board: Board) -> usize {
    let mut bits = 0;
    let mut position = 0;
    for count in board.counts() {
        position += count;
        bits |= 1 << position;
        position += 1;
    }
    bits
}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], Error> {
    let (word, rest) = input.split_first_chunk().ok_or(Error::ReferenceMismatch)?;
    *input = rest;
    Ok(*word)
}

fn read_values(input: &mut &[u8]) -> Result<Vec<f32>, Error> {
    if u32::from_le_bytes(take(input)?) != u32::MAX {
        return Err(Error::InvalidProbability);
    }
    let mut values = Vec::with_capacity(BOARDS * BOARDS);
    values.push(f32::NAN); // Both empty is unreachable and rejected at lookup.
    for i in 1..BOARDS * BOARDS {
        let value = f32::from_le_bytes(take(input)?);
        if !(0.0..=1.0).contains(&value)
            || (i < BOARDS && value != 1.0)
            || (i % BOARDS == 0 && value != 0.0)
        {
            return Err(Error::InvalidProbability);
        }
        values.push(value);
    }
    Ok(values)
}

fn read_graph(input: &mut &[u8], boards: &[Board]) -> Result<Transitions, Error> {
    let mut offsets = Vec::with_capacity(BOARDS * ROLLS.len() + 1);
    for _ in 0..=BOARDS * ROLLS.len() {
        offsets.push(u32::from_le_bytes(take(input)?));
    }
    if offsets[0] != 0 || offsets.last() != Some(&(ARCS as u32)) || !offsets.is_sorted() {
        return Err(Error::InvalidDependency);
    }
    let mut children = Vec::with_capacity(ARCS);
    for _ in 0..ARCS {
        children.push(u16::from_le_bytes(take(input)?));
    }
    let graph = Transitions { offsets, children };
    for (id, board) in boards.iter().enumerate() {
        let pips = board.pips();
        for roll in ROLLS {
            let row = graph.row(id, roll);
            if row.is_empty() != (id == 0)
                || !row.is_sorted_by(|a, b| a < b)
                || row.iter().any(|&child| {
                    let child = usize::from(child);
                    child >= id || boards[child].pips() >= pips
                })
            {
                return Err(Error::InvalidDependency);
            }
        }
    }
    Ok(graph)
}

impl Tablebase {
    /// Accept only the complete revision-one export. The digest also covers
    /// structurally plausible changes to scalar values or legal moves.
    pub fn from_lr06_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != BYTES || REFERENCE_REVISION != 1 {
            return Err(Error::ReferenceMismatch);
        }
        let mut input = bytes
            .strip_prefix(b"LR06")
            .ok_or(Error::ReferenceMismatch)?;
        for expected in [REFERENCE_REVISION, BOARDS as u32, ARCS as u32] {
            if u32::from_le_bytes(take(&mut input)?) != expected {
                return Err(Error::ReferenceMismatch);
            }
        }
        let boards = Board::enumerate(6);
        if boards.len() != BOARDS {
            return Err(Error::ReferenceMismatch);
        }
        let mut ids = vec![u16::MAX; 1 << 12];
        for (id, &board) in boards.iter().enumerate() {
            if take::<6>(&mut input)? != board.counts() {
                return Err(Error::ReferenceMismatch);
            }
            ids[key(board)] = id as u16;
        }
        let values = read_values(&mut input)?;
        let graph = read_graph(&mut input, &boards)?;
        if !input.is_empty() || Self::sha256_hex(bytes) != SHA256 {
            return Err(Error::ReferenceMismatch);
        }
        Ok(Self {
            boards,
            ids,
            values,
            graph,
        })
    }

    fn id(&self, board: Board) -> Result<usize, Error> {
        if board.checkers() > 6 {
            return Err(Error::TooManyCheckers);
        }
        Ok(usize::from(self.ids[key(board)]))
    }

    /// Mover's pre-roll win probability, rounded to f32 by the exporter.
    pub fn scalar_value(&self, us: Board, them: Board) -> Result<f64, Error> {
        if us == Board::EMPTY && them == Board::EMPTY {
            return Err(Error::BothEmpty);
        }
        let index = self.id(us)? * BOARDS + self.id(them)?;
        Ok(f64::from(self.values[index]))
    }

    pub fn legal(&self, us: Board, roll: Roll) -> Result<Vec<Board>, Error> {
        if us == Board::EMPTY {
            return Err(Error::GameOver);
        }
        Ok(self
            .graph
            .row(self.id(us)?, roll)
            .iter()
            .map(|&id| self.boards[usize::from(id)])
            .collect())
    }

    pub fn board_count(&self) -> usize {
        self.boards.len()
    }

    pub fn arc_count(&self) -> usize {
        self.graph.children.len()
    }

    pub fn stats_json(&self) -> String {
        format!(
            r#"{{"bytes":{BYTES},"boards":{},"arcs":{},"revision":{REFERENCE_REVISION},"sha256":"{SHA256}"}}"#,
            self.board_count(),
            self.arc_count()
        )
    }

    pub fn sha256_hex(bytes: &[u8]) -> String {
        sha256::hex(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_board_keys_are_distinct_and_in_range() {
        let mut seen = [false; 1 << 12];
        for board in Board::enumerate(6) {
            let index = key(board);
            assert!(!seen[index]);
            seen[index] = true;
        }
        assert_eq!(seen.iter().filter(|&&b| b).count(), BOARDS);
    }
}
