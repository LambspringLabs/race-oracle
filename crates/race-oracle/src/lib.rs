//! Exact, two-sided cubeless home-board races. All probabilities refer to the mover.
//!
//! ```
//! use race_oracle::{Board, Oracle, Roll, Rules};
//! # fn main() -> Result<(), race_oracle::Error> {
//! let table = Oracle::solve(4, Rules::Cubeless)?;
//! let us = Board::from_distances(&[6; 4])?;
//! let them = Board::from_distances(&[1, 3, 3, 3])?;
//! let played = Board::from_distances(&[5; 4])?;
//! let proof = table.explain(us, them, Roll::new(1, 1)?, played)?;
//! assert_eq!(proof.preferred_action, Board::from_distances(&[4, 4, 6, 6])?);
//! table.replay(&proof)?;
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]

mod cubeless;
mod exact_query;
mod explain_card;
mod export;
mod puzzle;
mod state;
mod tablebase;
mod transitions;
pub mod witness;

pub use cubeless::Oracle;
pub use exact_query::ExactQuery;
pub use explain_card::{ExplainCard, Swing};
pub use puzzle::{PuzzleSpec, curated_puzzles, daily_puzzle};
pub use state::{Board, ROLLS, Roll, Rules};
pub use tablebase::Tablebase;

pub const REFERENCE_REVISION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidLimit,
    InvalidPoint,
    TooManyCheckers,
    InvalidDie,
    BothEmpty,
    GameOver,
    UnsupportedCube,
    UnsupportedMatch,
    IllegalPlay,
    InvalidDependency,
    InvalidProbability,
    ReferenceMismatch,
    InvalidProof,
    InvalidDate,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}
