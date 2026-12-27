//! Last Roll's synchronous, single-instance linear-memory ABI.
//!
//! Call lr_prepare once before serving interactive queries. Allocate an input
//! with lr_alloc, fill it, call an operation, then free it with the
//! original pointer and length. Boards are six u8 occupancies in
//! point order. Only live allocations with the expected lengths are accepted.
//! Numeric queries return a probability or NaN. Other operations return zero
//! on success or a nonzero error code. Copy result/error UTF-8 bytes before
//! the next operation. Output pointers are borrowed and must never be freed.
//!
//! Inputs stay owned by Rust. No operation dereferences a caller-supplied
//! address or trusts a foreign length when reconstructing a buffer.
#![deny(unsafe_op_in_unsafe_fn)]

use race_oracle::{
    Board, Error, ExplainCard, Oracle, REFERENCE_REVISION, Roll, Tablebase, curated_puzzles,
    daily_puzzle, witness::WitnessV2,
};
use std::cell::RefCell;
use std::collections::BTreeMap;

const MAX_INPUT: usize = 4 * 1024 * 1024;

// The worker requests a card and the original bytes for the same play.
// Keep just that occurrence, including the observed order of the dice.
struct Explanation {
    proof: WitnessV2,
    raw: String,
    with_card: Option<String>,
}

impl Explanation {
    fn render(&mut self, card: bool) -> Result<String, Error> {
        if !card {
            return Ok(self.raw.clone());
        }
        if let Some(json) = &self.with_card {
            return Ok(json.clone());
        }
        let view = ExplainCard::from_witness(&self.proof)?.to_json();
        let json = format!(r#"{{"card":{view},"witness":{}}}"#, self.raw);
        self.with_card = Some(json.clone());
        Ok(json)
    }
}

#[derive(Default)]
struct Session {
    inputs: BTreeMap<usize, Box<[u8]>>,
    result: String,
    error: String,
    table: Option<Tablebase>,
    explanation: Option<Explanation>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::default();
}

impl Session {
    fn input(&self, ptr: usize, len: usize) -> Option<&[u8]> {
        self.inputs
            .get(&ptr)
            .filter(|b| b.len() == len)
            .map(AsRef::as_ref)
    }

    fn board(&self, ptr: usize) -> Result<Board, Error> {
        let counts = self.input(ptr, 6).ok_or(Error::InvalidPoint)?;
        let board = Board::new(counts.try_into().map_err(|_| Error::InvalidPoint)?)?;
        if board.checkers() > 6 {
            return Err(Error::TooManyCheckers);
        }
        Ok(board)
    }

    fn explain(
        &mut self,
        us: usize,
        them: usize,
        d1: u32,
        d2: u32,
        played: usize,
        card: bool,
    ) -> Result<String, Error> {
        let (us, them, played) = (self.board(us)?, self.board(them)?, self.board(played)?);
        let dice = roll(d1, d2)?;
        if let Some(previous) = &mut self.explanation {
            let p = &previous.proof;
            if (p.us, p.them, p.observed_roll, p.played_action) == (us, them, dice, played) {
                return previous.render(card);
            }
        }
        let table = Oracle::six_checker()?;
        let proof = table.explain(us, them, dice, played)?;
        let raw = table.witness_json(&proof)?;
        self.explanation
            .insert(Explanation {
                proof,
                raw,
                with_card: None,
            })
            .render(card)
    }
}

fn roll(a: u32, b: u32) -> Result<Roll, Error> {
    Roll::new(
        a.try_into().map_err(|_| Error::InvalidDie)?,
        b.try_into().map_err(|_| Error::InvalidDie)?,
    )
}

fn boards(items: Vec<Board>) -> String {
    format!(
        "{:?}",
        items.into_iter().map(Board::counts).collect::<Vec<_>>()
    )
}

fn operation<T>(f: impl FnOnce(&mut Session) -> Result<T, Error>) -> Result<T, u32> {
    SESSION.with_borrow_mut(|s| {
        s.result.clear();
        s.error.clear();
        f(s).map_err(|error| {
            s.error = error.to_string();
            error as u32 + 1
        })
    })
}

fn json(f: impl FnOnce(&mut Session) -> Result<String, Error>) -> u32 {
    operation(|s| {
        s.result = f(s)?;
        Ok(0)
    })
    .unwrap_or_else(|code| code)
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_alloc(len: usize) -> *mut u8 {
    SESSION.with_borrow_mut(|s| {
        // Bound live inputs even when an embedding forgets to release them.
        if len == 0 || len > MAX_INPUT || s.inputs.len() >= 8 {
            return std::ptr::null_mut();
        }
        let mut data = vec![0; len].into_boxed_slice();
        let ptr = data.as_mut_ptr();
        s.inputs.insert(ptr as usize, data);
        ptr
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_free(ptr: *mut u8, len: usize) {
    SESSION.with_borrow_mut(|s| {
        if s.input(ptr as usize, len).is_some() {
            s.inputs.remove(&(ptr as usize));
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_result_ptr() -> *const u8 {
    SESSION.with_borrow(|s| s.result.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_result_len() -> usize {
    SESSION.with_borrow(|s| s.result.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_error_ptr() -> *const u8 {
    SESSION.with_borrow(|s| s.error.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_error_len() -> usize {
    SESSION.with_borrow(|s| s.error.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_last_error_ptr() -> *const u8 {
    lr_error_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_last_error_len() -> usize {
    lr_error_len()
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_prepare() -> u32 {
    json(|_| {
        Oracle::six_checker()?;
        Ok("true".to_owned())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_version() -> u32 {
    json(|_| {
        Ok(format!(
            r#"{{"schema":"WitnessV2","reference_revision":{REFERENCE_REVISION},"max_checkers":6,"rules":"cubeless"}}"#
        ))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_value(us: usize, them: usize) -> f64 {
    operation(|s| {
        let (us, them) = (s.board(us)?, s.board(them)?);
        Oracle::six_checker()?.value(us, them)
    })
    .unwrap_or(f64::NAN)
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_legal_json(us: usize, d1: u32, d2: u32) -> u32 {
    json(|s| {
        let us = s.board(us)?;
        Ok(boards(Oracle::six_checker()?.legal(us, roll(d1, d2)?)?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_optimal_json(us: usize, them: usize, d1: u32, d2: u32) -> u32 {
    json(|s| {
        let (us, them) = (s.board(us)?, s.board(them)?);
        let table = Oracle::six_checker()?;
        Ok(boards(table.optimal(us, them, roll(d1, d2)?)?))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_explain_witness_json(
    us: usize,
    them: usize,
    d1: u32,
    d2: u32,
    played: usize,
) -> u32 {
    json(|s| s.explain(us, them, d1, d2, played, false))
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_explain_card_json(
    us: usize,
    them: usize,
    d1: u32,
    d2: u32,
    played: usize,
) -> u32 {
    json(|s| s.explain(us, them, d1, d2, played, true))
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_daily_puzzle_json(year: u32, month: u32, day: u32, slot: u32) -> u32 {
    json(|_| {
        let byte = |n: u32| u8::try_from(n).map_err(|_| Error::InvalidDate);
        Ok(daily_puzzle(
            year.try_into().map_err(|_| Error::InvalidDate)?,
            byte(month)?,
            byte(day)?,
            byte(slot)?,
        )?
        .to_json())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_curated_puzzles_json() -> u32 {
    json(|_| {
        let items = curated_puzzles()
            .iter()
            .map(|p| p.to_json())
            .collect::<Vec<_>>();
        Ok(format!("[{}]", items.join(",")))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_clear_lr06() {
    SESSION.with_borrow_mut(|s| s.table = None);
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_load_lr06(ptr: usize, len: usize) -> u32 {
    json(|s| {
        s.table = None;
        let bytes = s.input(ptr, len).ok_or(Error::ReferenceMismatch)?;
        let table = Tablebase::from_lr06_bytes(bytes)?;
        let stats = table.stats_json();
        s.table = Some(table);
        Ok(stats)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_lr06_value(us: usize, them: usize) -> f64 {
    operation(|s| {
        s.table
            .as_ref()
            .ok_or(Error::ReferenceMismatch)?
            .scalar_value(s.board(us)?, s.board(them)?)
    })
    .unwrap_or(f64::NAN)
}

#[unsafe(no_mangle)]
pub extern "C" fn lr_check_rules(code: u32) -> u32 {
    json(|_| match code {
        0 => Ok(r#"{"rules":"cubeless"}"#.to_owned()),
        1 => Err(Error::UnsupportedCube),
        2 => Err(Error::UnsupportedMatch),
        _ => Err(Error::InvalidLimit),
    })
}
