//! A numerical summary of the two branches of a cubeless checker-play proof.

use crate::witness::{Terminal, WitnessV2};
use crate::{Error, Oracle};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swing {
    /// Zero-based row of the witness, in ROLLS order.
    pub index: usize,
    pub dice: [u8; 2],
    /// Signed difference already weighted by the row's frequency.
    pub contribution: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExplainCard {
    /// Unweighted utility differences for the ordered dice, ace through six.
    pub grid: [[f64; 6]; 6],
    pub rolls_better_for_preferred: u8,
    pub rolls_better_for_played: u8,
    pub rolls_tied: u8,
    pub immediate_wins_preferred: u8,
    pub immediate_wins_played: u8,
    pub opponent_immediate_wins_preferred: u8,
    pub opponent_immediate_wins_played: u8,
    pub top_swings: Vec<Swing>,
    pub reconciliation_residual: f64,
    pub proof_class: &'static str,
}

// Rounding allowance for checking arithmetic on the displayed probabilities.
// Neither best-play selection nor the sign of a cell uses this tolerance.
fn agrees(a: f64, b: f64) -> bool {
    (a - b).abs() <= 64.0 * f64::EPSILON
}

impl ExplainCard {
    /// Verify the entire witness, including all optimal ties at the root and
    /// each reply, against the shared exact oracle before deriving the card.
    pub fn from_witness(proof: &WitnessV2) -> Result<Self, Error> {
        Oracle::six_checker()?
            .replay(proof)
            .map_err(|_| Error::InvalidProof)?;

        let mut card = Self {
            grid: [[0.0; 6]; 6],
            rolls_better_for_preferred: 0,
            rolls_better_for_played: 0,
            rolls_tied: 0,
            immediate_wins_preferred: 0,
            immediate_wins_played: 0,
            opponent_immediate_wins_preferred: 0,
            opponent_immediate_wins_played: 0,
            top_swings: Vec::new(),
            reconciliation_residual: 0.0,
            proof_class: "SOLVER_EXACT",
        };
        let (mut played_sum, mut preferred_sum, mut total) = (0.0, 0.0, 0.0);
        for (index, row) in proof.hypothetical_suffix.iter().enumerate() {
            let roll = row.roll;
            let weight = row.weight;
            // The solver subtracted the exact numerators before conversion.
            // Subtracting the two displayed utilities can erase a real swing.
            let delta = row.contribution * 36.0 / f64::from(weight);
            if !agrees(delta, row.preferred.utility - row.played.utility) {
                return Err(Error::InvalidProof);
            }
            played_sum += row.played.utility * f64::from(weight);
            preferred_sum += row.preferred.utility * f64::from(weight);
            total += row.contribution;
            let [i, j] = roll.dice().map(|face| usize::from(face - 1));
            card.grid[i][j] = delta;
            card.grid[j][i] = delta;
            if delta > 0.0 {
                card.rolls_better_for_preferred += weight;
            } else if delta < 0.0 {
                card.rolls_better_for_played += weight;
            } else {
                card.rolls_tied += weight;
            }
            match row.preferred.terminal {
                Terminal::Win => card.immediate_wins_preferred += weight,
                Terminal::Loss => card.opponent_immediate_wins_preferred += weight,
                Terminal::Ongoing => {}
            }
            match row.played.terminal {
                Terminal::Win => card.immediate_wins_played += weight,
                Terminal::Loss => card.opponent_immediate_wins_played += weight,
                Terminal::Ongoing => {}
            }
            if delta != 0.0 {
                card.top_swings.push(Swing {
                    index,
                    dice: roll.dice(),
                    contribution: row.contribution,
                });
            }
        }
        card.reconciliation_residual = (total - proof.total_difference).abs();
        if !agrees(played_sum / 36.0, proof.played_value)
            || !agrees(preferred_sum / 36.0, proof.preferred_value)
            || card.reconciliation_residual > 1e-6
        {
            return Err(Error::InvalidProof);
        }
        // Stable sorting keeps canonical dice order when magnitudes agree.
        card.top_swings
            .sort_by(|a, b| b.contribution.abs().total_cmp(&a.contribution.abs()));
        card.top_swings.truncate(3);
        Ok(card)
    }

    pub fn to_json(&self) -> String {
        let swings = self
            .top_swings
            .iter()
            .map(|s| {
                format!(
                    r#"{{"index":{},"dice":{:?},"contribution":{}}}"#,
                    s.index, s.dice, s.contribution
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            concat!(
                r#"{{"grid":{:?},"rolls_better_for_preferred":{},"rolls_better_for_played":{},"#,
                r#""rolls_tied":{},"immediate_wins_preferred":{},"immediate_wins_played":{},"#,
                r#""opponent_immediate_wins_preferred":{},"opponent_immediate_wins_played":{},"#,
                r#""top_swings":[{}],"reconciliation_residual":{},"proof_class":"{}"}}"#
            ),
            self.grid,
            self.rolls_better_for_preferred,
            self.rolls_better_for_played,
            self.rolls_tied,
            self.immediate_wins_preferred,
            self.immediate_wins_played,
            self.opponent_immediate_wins_preferred,
            self.opponent_immediate_wins_played,
            swings,
            self.reconciliation_residual,
            self.proof_class
        )
    }
}
