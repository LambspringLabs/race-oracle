use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::{Board, Error, ROLLS, Roll, Rules, state::MAX_CHECKERS, transitions::Transitions};

// Each nonfinal turn removes at least 3 units of (pips + checkers).
// At seven checkers that potential starts at most 49 per side: at most 17
// turns each, and the mover finishes by ply 33. Thus 36^33 is a common
// denominator. Three radix-36^11 limbs even have headroom for a 36-way sum.
const BASE: u64 = 36_u64.pow(11);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Probability([u64; 3]);

impl Probability {
    pub const ZERO: Self = Self([0; 3]);
    pub const ONE: Self = Self([BASE, 0, 0]);
    pub const UNKNOWN: Self = Self([u64::MAX; 3]);

    pub fn numerator(self) -> [u64; 3] {
        self.0
    }

    pub fn as_f64(self) -> f64 {
        let [a, b, c] = self.0;
        let base = BASE as f64;
        (a as f64 + (b as f64 + c as f64 / base) / base) / base
    }

    pub fn complement(self) -> Self {
        let [a, b, c] = self.0;
        let low = if c == 0 { 0 } else { BASE - c };
        let borrow = b + u64::from(c != 0);
        if borrow == 0 {
            Self([BASE - a, 0, 0])
        } else {
            Self([BASE - a - 1, BASE - borrow, low])
        }
    }

    // Subtract before converting, even for two nearly certain wins.
    pub fn difference(self, other: Self) -> f64 {
        if self < other {
            return -other.difference(self);
        }
        let mut limbs = self.0;
        let mut borrow = 0;
        for i in (0..3).rev() {
            let sub = other.0[i] + borrow;
            borrow = u64::from(limbs[i] < sub);
            limbs[i] = limbs[i] + borrow * BASE - sub;
        }
        Self(limbs).as_f64()
    }
}

#[derive(Default)]
pub(crate) struct WeightedSum([u64; 3]);

impl WeightedSum {
    pub fn add(&mut self, value: Probability, weight: u8) {
        for (limb, part) in self.0.iter_mut().zip(value.0) {
            *limb += u64::from(weight) * part;
        }
    }

    pub fn mean(self) -> Result<Probability, Error> {
        let [mut a, mut b, c] = self.0;
        b += c / BASE;
        a += b / BASE;
        b %= BASE;
        if !c.is_multiple_of(36) {
            return Err(Error::InvalidProbability);
        }
        let result = Probability([
            a / 36,
            (a % 36) * (BASE / 36) + b / 36,
            (b % 36) * (BASE / 36) + (c % BASE) / 36,
        ]);
        if result > Probability::ONE {
            return Err(Error::InvalidProbability);
        }
        Ok(result)
    }
}

/// The exact plane is retained so ties can be recovered without consulting
/// rounded scalars or storing a dense plane of per-roll proof records.
pub struct Oracle {
    pub(crate) limit: u8,
    pub(crate) boards: Vec<Board>,
    ids: BTreeMap<Board, u16>,
    pub(crate) graph: Transitions,
    pub(crate) values: Vec<Probability>,
}

impl Oracle {
    /// Prepare the immutable exact table once per process or WASM instance.
    /// Interactive callers can pay the full solve cost before accepting plays.
    pub fn six_checker() -> Result<&'static Self, Error> {
        static TABLE: OnceLock<Result<Oracle, Error>> = OnceLock::new();
        TABLE
            .get_or_init(|| Self::solve(6, Rules::Cubeless))
            .as_ref()
            .map_err(|&error| error)
    }

    /// Limits 1 through 6 are regular tables. Seven is for offline evaluation only.
    pub fn solve(limit: u8, rules: Rules) -> Result<Self, Error> {
        match rules {
            Rules::Cube => return Err(Error::UnsupportedCube),
            Rules::Match => return Err(Error::UnsupportedMatch),
            Rules::Cubeless => {}
        }
        if !(1..=MAX_CHECKERS).contains(&limit) {
            return Err(Error::InvalidLimit);
        }
        let mut table = Self::unfilled(limit)?;
        let n = table.boards.len();
        let max = usize::from(limit) * 6;
        let starts: Vec<_> = (0..=max + 1)
            .map(|p| table.boards.partition_point(|b| usize::from(b.pips()) < p))
            .collect();
        // Skip total zero: two empty boards are unreachable.
        for total in 1..=max * 2 {
            for own in total.saturating_sub(max)..=total.min(max) {
                let other = total - own;
                for p in starts[own]..starts[own + 1] {
                    for q in starts[other]..starts[other + 1] {
                        if table.at(p, q) != Probability::UNKNOWN {
                            return Err(Error::InvalidDependency);
                        }
                        table.values[p * n + q] = match (p, q) {
                            (0, _) => Probability::ONE,
                            (_, 0) => Probability::ZERO,
                            _ => Self::bellman(&table.graph, p, |child| Ok(table.at(q, child)))?,
                        };
                    }
                }
            }
        }
        if table.values[1..].contains(&Probability::UNKNOWN) {
            return Err(Error::InvalidDependency);
        }
        Ok(table)
    }

    pub(crate) fn unfilled(limit: u8) -> Result<Self, Error> {
        let boards = Board::enumerate(limit);
        let n = boards.len();
        let ids = boards
            .iter()
            .enumerate()
            .map(|(i, &b)| (b, i as u16))
            .collect();
        let graph = Transitions::build(&boards, &ids)?;
        Ok(Self {
            limit,
            boards,
            ids,
            graph,
            values: vec![Probability::UNKNOWN; n * n],
        })
    }

    pub(crate) fn bellman(
        graph: &Transitions,
        p: usize,
        mut continuation: impl FnMut(usize) -> Result<Probability, Error>,
    ) -> Result<Probability, Error> {
        let mut sum = WeightedSum::default();
        for roll in ROLLS {
            let mut best_loss = Probability::UNKNOWN;
            for &child in graph.row(p, roll) {
                let loss = continuation(child as usize)?;
                if loss == Probability::UNKNOWN {
                    return Err(Error::InvalidDependency);
                }
                best_loss = best_loss.min(loss);
            }
            if best_loss == Probability::UNKNOWN {
                return Err(Error::InvalidDependency);
            }
            sum.add(best_loss, roll.weight());
        }
        Ok(sum.mean()?.complement())
    }

    pub fn boards(&self) -> &[Board] {
        &self.boards
    }

    pub fn arc_count(&self) -> usize {
        self.graph.children.len()
    }

    pub(crate) fn id(&self, board: Board) -> Result<usize, Error> {
        self.ids
            .get(&board)
            .copied()
            .map(usize::from)
            .ok_or(Error::TooManyCheckers)
    }

    pub(crate) fn at(&self, p: usize, q: usize) -> Probability {
        self.values[p * self.boards.len() + q]
    }

    /// Pre-roll win probability for us. Exact until the final conversion.
    pub fn value(&self, us: Board, them: Board) -> Result<f64, Error> {
        if us == Board::EMPTY && them == Board::EMPTY {
            return Err(Error::BothEmpty);
        }
        Ok(self.at(self.id(us)?, self.id(them)?).as_f64())
    }

    pub fn legal(&self, us: Board, roll: Roll) -> Result<Vec<Board>, Error> {
        if us == Board::EMPTY {
            return Err(Error::GameOver);
        }
        Ok(self
            .graph
            .row(self.id(us)?, roll)
            .iter()
            .map(|&i| self.boards[i as usize])
            .collect())
    }

    /// All maximizing afterstates, in deterministic table order.
    pub fn optimal(&self, us: Board, them: Board, roll: Roll) -> Result<Vec<Board>, Error> {
        let (p, q) = (self.id(us)?, self.id(them)?);
        match (p, q) {
            (0, 0) => return Err(Error::BothEmpty),
            (0, _) | (_, 0) => return Err(Error::GameOver),
            _ => {}
        }
        let row = self.graph.row(p, roll);
        let loss = |&child: &u16| self.at(q, child as usize);
        let best = row.iter().map(loss).min().ok_or(Error::InvalidDependency)?;
        Ok(row
            .iter()
            .filter(|id| loss(id) == best)
            .map(|&id| self.boards[id as usize])
            .collect())
    }
}
