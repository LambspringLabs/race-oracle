use crate::Error;

pub(crate) const MAX_CHECKERS: u8 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rules {
    Cubeless,
    Cube,
    Match,
}

/// Occupancies at distances 1 through 6. Borne-off checkers are implicit.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Board(pub(crate) [u8; 6]);

impl Board {
    pub const EMPTY: Self = Self([0; 6]);

    pub fn new(counts: [u8; 6]) -> Result<Self, Error> {
        if counts.iter().copied().map(u16::from).sum::<u16>() > u16::from(MAX_CHECKERS) {
            return Err(Error::TooManyCheckers);
        }
        Ok(Self(counts))
    }

    pub fn from_distances(points: &[u8]) -> Result<Self, Error> {
        if points.len() > MAX_CHECKERS.into() {
            return Err(Error::TooManyCheckers);
        }
        let mut counts = [0; 6];
        for &point in points {
            if !(1..=6).contains(&point) {
                return Err(Error::InvalidPoint);
            }
            counts[usize::from(point - 1)] += 1;
        }
        Ok(Self(counts))
    }

    pub fn counts(self) -> [u8; 6] {
        self.0
    }

    pub fn checkers(self) -> u8 {
        self.0.iter().sum()
    }

    pub fn pips(self) -> u8 {
        self.0.iter().zip(1..=6).map(|(&n, i)| n * i).sum()
    }

    pub(crate) fn enumerate(limit: u8) -> Vec<Self> {
        fn visit(out: &mut Vec<Board>, mut board: Board, point: usize, left: u8) {
            if point == 6 {
                out.push(board);
            } else {
                for n in 0..=left {
                    board.0[point] = n;
                    visit(out, board, point + 1, left - n);
                }
            }
        }
        let mut boards = Vec::new();
        visit(&mut boards, Self::EMPTY, 0, limit);
        // At equal pips no sorted distance list can be a strict prefix of another.
        boards.sort_unstable_by_key(|b| (b.pips(), std::cmp::Reverse(*b)));
        boards
    }
}

/// Keeps the observed order. A table lookup folds the two permutations together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Roll([u8; 2]);

impl Roll {
    pub fn new(first: u8, second: u8) -> Result<Self, Error> {
        if !(1..=6).contains(&first) || !(1..=6).contains(&second) {
            return Err(Error::InvalidDie);
        }
        Ok(Self([first, second]))
    }

    pub fn dice(self) -> [u8; 2] {
        self.0
    }

    pub const fn weight(self) -> u8 {
        if self.0[0] == self.0[1] { 1 } else { 2 }
    }

    pub(crate) fn index(self) -> usize {
        let [a, b] = self.0;
        let lo = a.min(b);
        usize::from((lo - 1) * (14 - lo) / 2 + a.abs_diff(b))
    }
}

pub const ROLLS: [Roll; 21] = {
    let mut rolls = [Roll([1, 1]); 21];
    let mut a = 1;
    let mut i = 0;
    while a <= 6 {
        let mut b = a;
        while b <= 6 {
            rolls[i] = Roll([a, b]);
            i += 1;
            b += 1;
        }
        a += 1;
    }
    rolls
};
