use std::collections::BTreeMap;

use crate::{Board, Error, ROLLS, Roll};

/// Compressed rows indexed by (board, unordered roll), sorted unique afterstate IDs.
pub(crate) struct Transitions {
    pub offsets: Vec<u32>,
    pub children: Vec<u16>,
}

impl Transitions {
    pub fn build(boards: &[Board], ids: &BTreeMap<Board, u16>) -> Result<Self, Error> {
        let mut offsets = vec![0];
        let mut children = Vec::new();
        let mut outcomes = Vec::new();
        for &board in boards {
            for roll in ROLLS {
                if board != Board::EMPTY {
                    expand(board, roll, &mut outcomes);
                    let start = children.len();
                    for &child in &outcomes {
                        if child.pips() >= board.pips() {
                            return Err(Error::InvalidDependency);
                        }
                        children.push(*ids.get(&child).ok_or(Error::InvalidDependency)?);
                    }
                    if children.len() == start {
                        return Err(Error::InvalidDependency);
                    }
                    children[start..].sort_unstable();
                }
                offsets.push(children.len() as u32);
            }
        }
        Ok(Self { offsets, children })
    }

    #[inline]
    pub fn row(&self, id: usize, roll: Roll) -> &[u16] {
        let i = id * ROLLS.len() + roll.index();
        &self.children[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }
}

pub(crate) fn legal_actions(board: Board, roll: Roll) -> Vec<Board> {
    let mut outcomes = Vec::new();
    if board != Board::EMPTY {
        expand(board, roll, &mut outcomes);
        outcomes.sort_unstable_by_key(|b| (b.pips(), std::cmp::Reverse(*b)));
    }
    outcomes
}

fn expand(board: Board, roll: Roll, outcomes: &mut Vec<Board>) {
    outcomes.clear();
    let [a, b] = roll.dice();
    if a == b {
        play(board, &[a; 4], outcomes);
    } else {
        play(board, &[a, b], outcomes);
        play(board, &[b, a], outcomes);
    }
    outcomes.sort_unstable();
    outcomes.dedup();
}

// Without contact every die can be used until the last checker leaves.
// Any shorter winning sequence reaches the same empty afterstate.
fn play(board: Board, dice: &[u8], out: &mut Vec<Board>) {
    let Some((&die, rest)) = dice.split_first() else {
        out.push(board);
        return;
    };
    let Some(high) = board.0.iter().rposition(|&n| n > 0) else {
        out.push(board);
        return;
    };
    let die = usize::from(die);
    for i in (die - 1).min(high)..=high {
        if board.0[i] > 0 {
            let mut next = board;
            next.0[i] -= 1;
            if i >= die {
                next.0[i - die] += 1;
            }
            play(next, rest, out);
        }
    }
}
