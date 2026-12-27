//! Counterfactual teaching proofs for cubeless checker plays.
use std::fmt::{self, Write};

use crate::cubeless::{Probability, WeightedSum};
use crate::{Board, Error, Oracle, REFERENCE_REVISION, ROLLS, Roll};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    Win,
    Loss,
    Ongoing,
}

/// All utilities and afterstates keep the original player's perspective.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub legal_actions: Vec<Board>,
    pub ties: Vec<Board>,
    pub chosen_reply: Option<Board>,
    pub us: Board,
    pub them: Board,
    pub terminal: Terminal,
    pub utility: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RollWitness {
    pub roll: Roll,
    pub weight: u8,
    pub played: Reply,
    pub preferred: Reply,
    pub contribution: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WitnessV2 {
    pub us: Board,
    pub them: Board,
    pub observed_roll: Roll,
    pub played_action: Board,
    pub preferred_action: Board,
    pub ties: Vec<Board>,
    pub played_value: f64,
    pub preferred_value: f64,
    pub total_difference: f64,
    pub hypothetical_suffix: Vec<RollWitness>,
}

impl Oracle {
    fn reply(&self, us: Board, them: Board, roll: Roll) -> Result<(Reply, Probability), Error> {
        let (legal_actions, ties) = if us == Board::EMPTY {
            (vec![], vec![]) // Direct terminal utility. No invented reply.
        } else {
            (self.legal(them, roll)?, self.optimal(them, us, roll)?)
        };
        let chosen_reply = ties.first().copied();
        let them = chosen_reply.unwrap_or(them);
        let terminal = match (us, them) {
            (Board::EMPTY, _) => Terminal::Win,
            (_, Board::EMPTY) => Terminal::Loss,
            _ => Terminal::Ongoing,
        };
        let value = self.at(self.id(us)?, self.id(them)?);
        let reply = Reply {
            legal_actions,
            ties,
            chosen_reply,
            us,
            them,
            terminal,
            utility: value.as_f64(),
        };
        Ok((reply, value))
    }

    /// Compare a legal played afterstate with the best one for this roll.
    /// An already optimal play is its own counterfactual, even in a tie.
    pub fn explain(
        &self,
        us: Board,
        them: Board,
        observed_roll: Roll,
        played_action: Board,
    ) -> Result<WitnessV2, Error> {
        if self.limit > 6 {
            return Err(Error::InvalidLimit);
        }
        let ties = self.optimal(us, them, observed_roll)?;
        if !self.legal(us, observed_roll)?.contains(&played_action) {
            return Err(Error::IllegalPlay);
        }
        let preferred_action = if ties.contains(&played_action) {
            played_action
        } else {
            ties[0]
        };
        let opponent = self.id(them)?;
        let played_value = self.at(opponent, self.id(played_action)?).complement();
        let preferred_value = self.at(opponent, self.id(preferred_action)?).complement();
        let mut played_sum = WeightedSum::default();
        let mut preferred_sum = WeightedSum::default();
        let mut hypothetical_suffix = Vec::with_capacity(21);
        for roll in ROLLS {
            let weight = roll.weight();
            let (played, a) = self.reply(played_action, them, roll)?;
            let (preferred, b) = self.reply(preferred_action, them, roll)?;
            played_sum.add(a, weight);
            preferred_sum.add(b, weight);
            hypothetical_suffix.push(RollWitness {
                roll,
                weight,
                played,
                preferred,
                contribution: b.difference(a) * f64::from(weight) / 36.0,
            });
        }
        // Compare both exact sums with independently indexed pre-roll values.
        if played_sum.mean()? != played_value
            || preferred_sum.mean()? != preferred_value
            || preferred_value < played_value
        {
            return Err(Error::InvalidProof);
        }
        let total_difference = preferred_value.difference(played_value);
        let displayed: f64 = hypothetical_suffix.iter().map(|r| r.contribution).sum();
        if !displayed.is_finite() || (displayed - total_difference).abs() > 1e-6 {
            return Err(Error::InvalidProof);
        }
        Ok(WitnessV2 {
            us,
            them,
            observed_roll,
            played_action,
            preferred_action,
            ties,
            played_value: played_value.as_f64(),
            preferred_value: preferred_value.as_f64(),
            total_difference,
            hypothetical_suffix,
        })
    }

    pub fn replay(&self, proof: &WitnessV2) -> Result<(), Error> {
        let expected = self.explain(
            proof.us,
            proof.them,
            proof.observed_roll,
            proof.played_action,
        )?;
        if proof != &expected {
            return Err(Error::InvalidProof);
        }
        Ok(())
    }

    /// Serialize only a fully replayed proof. All strings are fixed tokens.
    /// Issue detached pins with `reference/pin.mjs` over the final UTF-8 bytes.
    /// This string has no line ending. The CLI appends one LF on stdout.
    pub fn witness_json(&self, proof: &WitnessV2) -> Result<String, Error> {
        self.replay(proof)?;
        let mut out = String::new();
        proof
            .write_json(&mut out)
            .map_err(|_| Error::InvalidProof)?;
        Ok(out)
    }
}

fn boards_json(out: &mut String, boards: &[Board]) -> fmt::Result {
    out.push('[');
    for (i, board) in boards.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        write!(out, "{:?}", board.counts())?;
    }
    out.push(']');
    Ok(())
}

impl Reply {
    fn write_json(&self, out: &mut String) -> fmt::Result {
        out.push_str(r#"{"legal_actions":"#);
        boards_json(out, &self.legal_actions)?;
        out.push_str(r#","ties":"#);
        boards_json(out, &self.ties)?;
        out.push_str(r#","chosen_reply":"#);
        match self.chosen_reply {
            Some(b) => write!(out, "{:?}", b.counts())?,
            None => out.push_str("null"),
        }
        let kind = match self.terminal {
            Terminal::Win => "win",
            Terminal::Loss => "loss",
            Terminal::Ongoing => "ongoing",
        };
        write!(
            out,
            r#","afterstate":{{"us":{:?},"them":{:?}}},"terminal":"{kind}","utility":{}}}"#,
            self.us.counts(),
            self.them.counts(),
            self.utility
        )
    }
}

impl WitnessV2 {
    fn write_json(&self, out: &mut String) -> fmt::Result {
        write!(
            out,
            r#"{{"schema_version":"WitnessV2","reference_kind":"SOLVER_EXACT","reference_revision":{REFERENCE_REVISION},"#
        )?;
        out.push_str(r#""rule_context":"cubeless","decision_kind":"checker_play","outcome_units":"win_probability","#);
        write!(
            out,
            r#""position":{{"us":{:?},"them":{:?}}},"#,
            self.us.counts(),
            self.them.counts()
        )?;
        write!(
            out,
            r#""observed_prefix":{{"dice":{:?},"played_action":{:?}}},"#,
            self.observed_roll.dice(),
            self.played_action.counts()
        )?;
        write!(
            out,
            r#""counterfactual":{{"preferred_action":{:?},"ties":"#,
            self.preferred_action.counts()
        )?;
        boards_json(out, &self.ties)?;
        write!(
            out,
            r#"}},"independent_expected":{{"played":{},"preferred":{}}},"total_difference":{},"#,
            self.played_value, self.preferred_value, self.total_difference
        )?;
        out.push_str(r#""verified_motifs":[],"rejected_motifs":[],"counterexamples":[],"omissions":[],"template_id":"roll_delta_v1","hypothetical_suffix":["#);
        for (i, row) in self.hypothetical_suffix.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            write!(
                out,
                r#"{{"dice":{:?},"weight":{},"played":"#,
                row.roll.dice(),
                row.weight
            )?;
            row.played.write_json(out)?;
            out.push_str(r#","preferred":"#);
            row.preferred.write_json(out)?;
            write!(out, r#","contribution":{}}}"#, row.contribution)?;
        }
        out.push_str("]}");
        Ok(())
    }
}
