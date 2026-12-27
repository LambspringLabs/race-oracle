//! Lazy evaluation over the same graph, exact arithmetic and proof builder as Oracle.
use crate::{
    Board, Error, Oracle, Roll, cubeless::Probability, transitions::Transitions, witness::WitnessV2,
};

/// Reuse one query across a session. The dense index reserves about 20 MiB,
/// but no pair is evaluated until needed. Calling value while the user considers
/// a position primes every legal decision for that pair.
pub struct ExactQuery {
    table: Oracle,
    visited: usize,
}

impl ExactQuery {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            table: Oracle::unfilled(6)?,
            visited: 0,
        })
    }

    pub fn visited_pairs(&self) -> usize {
        self.visited
    }

    fn evaluate(&mut self, p: usize, q: usize) -> Result<Probability, Error> {
        visit(
            &self.table.graph,
            self.table.boards.len(),
            &mut self.table.values,
            &mut self.visited,
            p,
            q,
        )
    }

    pub fn value(&mut self, us: Board, them: Board) -> Result<f64, Error> {
        let (p, q) = (self.table.id(us)?, self.table.id(them)?);
        Ok(self.evaluate(p, q)?.as_f64())
    }

    pub fn legal(&self, us: Board, roll: Roll) -> Result<Vec<Board>, Error> {
        self.table.legal(us, roll)
    }

    // A roll-specific query needs only the subgraphs below this row.
    fn prepare(&mut self, us: Board, them: Board, roll: Roll) -> Result<(), Error> {
        let (p, q) = (self.table.id(us)?, self.table.id(them)?);
        match (p, q) {
            (0, 0) => return Err(Error::BothEmpty),
            (0, _) | (_, 0) => return Err(Error::GameOver),
            _ => {}
        }
        let table = &mut self.table;
        for &child in table.graph.row(p, roll) {
            visit(
                &table.graph,
                table.boards.len(),
                &mut table.values,
                &mut self.visited,
                q,
                child as usize,
            )?;
            if child == 0 {
                // A direct win has no opponent reply. The proof reads the
                // same terminal in the original mover's perspective too.
                visit(
                    &table.graph,
                    table.boards.len(),
                    &mut table.values,
                    &mut self.visited,
                    0,
                    q,
                )?;
            }
        }
        Ok(())
    }

    pub fn optimal(&mut self, us: Board, them: Board, roll: Roll) -> Result<Vec<Board>, Error> {
        self.prepare(us, them, roll)?;
        self.table.optimal(us, them, roll)
    }

    pub fn explain(
        &mut self,
        us: Board,
        them: Board,
        roll: Roll,
        played: Board,
    ) -> Result<WitnessV2, Error> {
        self.prepare(us, them, roll)?;
        self.table.explain(us, them, roll, played)
    }

    pub fn witness_json(&mut self, proof: &WitnessV2) -> Result<String, Error> {
        self.prepare(proof.us, proof.them, proof.observed_roll)?;
        self.table.witness_json(proof)
    }
}

fn visit(
    graph: &Transitions,
    n: usize,
    values: &mut [Probability],
    visited: &mut usize,
    p: usize,
    q: usize,
) -> Result<Probability, Error> {
    let index = p * n + q;
    let known = values[index];
    if known != Probability::UNKNOWN {
        return Ok(known);
    }
    // Transitions::build checked that each child strictly reduces pips.
    // Thus the recursion cannot revisit an unfinished pair.
    let result = match (p, q) {
        (0, 0) => return Err(Error::BothEmpty),
        (0, _) => Probability::ONE,
        (_, 0) => Probability::ZERO,
        _ => Oracle::bellman(graph, p, |child| visit(graph, n, values, visited, q, child))?,
    };
    values[index] = result;
    *visited += 1;
    Ok(result)
}
