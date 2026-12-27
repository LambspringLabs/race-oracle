//! A fixed cycle of cubeless daily positions and a separate lesson collection.
use crate::{Board, Error, Roll, transitions::legal_actions};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PuzzleSpec {
    pub puzzle_id: String,
    pub title: &'static str,
    pub us: Board,
    pub them: Board,
    pub dice: Roll,
    pub difficulty: &'static str,
    pub legal_actions: Vec<Board>,
    pub hint_tag: &'static str,
    pub curated_note: Option<&'static str>,
}

impl PuzzleSpec {
    /// The catalog contains only fixed text and numeric date/slot identifiers.
    pub fn to_json(&self) -> String {
        let actions: Vec<_> = self.legal_actions.iter().map(|b| b.counts()).collect();
        let note = self
            .curated_note
            .map_or_else(|| "null".to_owned(), |s| format!("{s:?}"));
        format!(
            concat!(
                r#"{{"puzzle_id":{:?},"title":{:?},"us":{:?},"them":{:?},"dice":{:?},"#,
                r#""difficulty":{:?},"legal_actions":{:?},"hint_tag":{:?},"curated_note":{}}}"#
            ),
            self.puzzle_id,
            self.title,
            self.us.counts(),
            self.them.counts(),
            self.dice.dice(),
            self.difficulty,
            actions,
            self.hint_tag,
            note
        )
    }
}

// Both board lists use checker distances in the same notation as the CLI.
// Keep only the questions. The common move generator supplies every answer.
struct Race(
    &'static [u8],
    &'static [u8],
    [u8; 2],
    &'static str,
    &'static str,
    &'static str,
);

impl Race {
    fn puzzle(
        &self,
        puzzle_id: String,
        curated_note: Option<&'static str>,
    ) -> Result<PuzzleSpec, Error> {
        let Self(ours, theirs, [a, b], title, difficulty, hint_tag) = *self;
        let us = Board::from_distances(ours)?;
        let them = Board::from_distances(theirs)?;
        let dice = Roll::new(a, b)?;
        Ok(PuzzleSpec {
            puzzle_id,
            title,
            us,
            them,
            dice,
            difficulty,
            legal_actions: legal_actions(us, dice),
            hint_tag,
            curated_note,
        })
    }
}

// Proleptic Gregorian civil day, with 1970-01-01 as day zero. Even the
// largest u16 year is below 24 million days from the start of year one.
fn utc_day(year: u16, month: u8, day: u8) -> Result<i32, Error> {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let lengths = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if year == 0 || !(1..=12).contains(&month) {
        return Err(Error::InvalidDate);
    }
    let index = usize::from(month - 1);
    if day == 0 || day > lengths[index] {
        return Err(Error::InvalidDate);
    }
    let y = i32::from(year) - 1;
    let before_year = 365 * y + y / 4 - y / 100 + y / 400;
    let before_month: i32 = lengths[..index].iter().copied().map(i32::from).sum();
    Ok(before_year + before_month + i32::from(day) - 1 - 719_162)
}

/// Select a position from a supplied UTC calendar date. Each successive slot
/// advances by one position, including for dates before the Unix epoch.
pub fn daily_puzzle(year: u16, month: u8, day: u8, slot: u8) -> Result<PuzzleSpec, Error> {
    let index = (utc_day(year, month, day)? + i32::from(slot)).rem_euclid(DAILY.len() as i32);
    DAILY[index as usize].puzzle(format!("daily-{year:04}-{month:02}-{day:02}-{slot}"), None)
}

pub fn curated_puzzles() -> Vec<PuzzleSpec> {
    CURATED
        .iter()
        .map(|(id, race, note)| {
            race.puzzle((*id).to_owned(), Some(note))
                .expect("valid curated position")
        })
        .collect()
}

// The order and length pin the daily calendar. All 36 questions have a
// unique best play at least 0.015 ahead of the next best legal board.
#[rustfmt::skip]
const DAILY: [Race; 36] = [
    Race(&[2, 3, 4, 5], &[1, 2, 3, 4], [2, 4], "Four in a row", "Easy", "bear-off"),
    Race(&[2, 2, 2, 4, 5, 6], &[1, 2, 3, 4, 5, 6], [1, 3], "Three on the two", "Hard", "distribution"),
    Race(&[1, 1, 2, 3, 4, 6], &[1, 1, 1, 5, 5], [2, 2], "Double twos", "Medium", "doubles"),
    Race(&[2, 2, 4, 6, 6], &[2, 3, 5, 5], [2, 6], "Twin sixes", "Easy", "bear-off"),
    Race(&[2, 4, 4, 4, 6], &[2, 2, 3, 4, 5], [1, 2], "Four-point tower", "Hard", "distribution"),
    Race(&[2, 2, 5, 6], &[1, 2, 4, 5], [1, 3], "The missing three", "Medium", "die-order"),
    Race(&[1, 3, 4, 5, 5], &[1, 2, 3, 4, 5], [2, 6], "A pair of fives", "Medium", "overshoot"),
    Race(&[1, 2, 2, 3, 4, 6], &[2, 2, 3, 4, 4], [2, 6], "Six against five", "Easy", "bear-off"),
    Race(&[1, 1, 2, 5, 5, 6], &[1, 1, 3, 4, 5, 6], [3, 4], "A seven-pip choice", "Hard", "close-call"),
    Race(&[1, 3, 5, 6], &[2, 2, 2, 4], [3, 6], "The home stretch", "Easy", "bear-off"),
    Race(&[1, 2, 2, 4, 5], &[1, 2, 4, 5, 5], [1, 3], "Aces and threes", "Medium", "die-order"),
    Race(&[2, 2, 2, 3, 6], &[1, 1, 3, 4], [2, 2], "Three twos", "Medium", "doubles"),
    Race(&[1, 3, 3, 5, 6], &[1, 2, 4, 5, 6], [1, 4], "Two threes", "Hard", "distribution"),
    Race(&[1, 1, 2, 4, 5, 6], &[1, 2, 4, 4, 5], [4, 5], "The high pair", "Easy", "bear-off"),
    Race(&[2, 2, 4, 6], &[1, 3, 3, 5], [1, 3], "Four against four", "Hard", "close-call"),
    Race(&[3, 4, 4, 6], &[2, 2, 5, 5], [1, 2], "The small roll", "Medium", "die-order"),
    Race(&[1, 1, 3, 3, 4, 4], &[2, 3, 3, 4, 5], [1, 4], "Three pairs", "Easy", "bear-off"),
    Race(&[1, 3, 4, 5, 6], &[2, 3, 4, 4, 5], [2, 5], "A gap at two", "Medium", "distribution"),
    Race(&[2, 2, 3, 4, 4, 6], &[1, 2, 3, 5, 5], [3, 3], "Double threes", "Easy", "doubles"),
    Race(&[1, 4, 5, 6], &[2, 2, 4, 5], [2, 3], "Five pips", "Medium", "die-order"),
    Race(&[1, 2, 2, 4, 4, 5], &[1, 1, 3, 4, 5, 6], [1, 3], "The low pair", "Hard", "close-call"),
    Race(&[2, 2, 3, 3, 4], &[1, 2, 3, 4, 5], [1, 5], "A five to spare", "Medium", "overshoot"),
    Race(&[3, 3, 3, 4, 4], &[2, 2, 2, 4], [1, 3], "Two stacks", "Medium", "distribution"),
    Race(&[1, 1, 2, 2, 6], &[1, 1, 1, 2, 4], [1, 3], "A lone six", "Easy", "die-order"),
    Race(&[2, 2, 3, 3, 5, 5], &[2, 2, 4, 4, 5], [2, 3], "Even stacks", "Medium", "bear-off"),
    Race(&[3, 3, 5, 6], &[1, 2, 4, 5], [1, 2], "The short step", "Hard", "distribution"),
    Race(&[3, 3, 4, 4, 5], &[2, 2, 4, 6], [4, 5], "Two choices", "Easy", "bear-off"),
    Race(&[1, 2, 2, 4, 5, 6], &[1, 3, 3, 4, 5], [2, 2], "Four steps", "Hard", "doubles"),
    Race(&[1, 1, 2, 5, 6], &[2, 2, 3, 4, 4], [1, 3], "The open middle", "Medium", "die-order"),
    Race(&[2, 4, 5, 6], &[1, 1, 3, 5], [4, 6], "The long roll", "Easy", "bear-off"),
    Race(&[2, 5, 5, 6], &[1, 3, 4, 6], [1, 3], "Breaking a pair", "Medium", "distribution"),
    Race(&[1, 3, 3, 4, 4, 5], &[1, 2, 4, 5, 6], [3, 5], "Middle points", "Easy", "bear-off"),
    Race(&[3, 3, 5, 6], &[2, 2, 3, 4], [2, 2], "Four twos", "Hard", "doubles"),
    Race(&[1, 2, 2, 5, 6], &[1, 2, 3, 4, 5], [4, 6], "The near pair", "Medium", "distribution"),
    Race(&[1, 2, 4, 4, 6], &[1, 2, 3, 4, 5], [1, 3], "A single ace", "Hard", "die-order"),
    Race(&[1, 1, 1, 3, 4, 6], &[1, 2, 3, 4, 4], [1, 6], "Three aces", "Easy", "bear-off"),
];

const CURATED: &[(&str, Race, &str)] = &[
    (
        "four-sixes-11",
        Race(
            &[6, 6, 6, 6],
            &[1, 3, 3, 3],
            [1, 1],
            "4-Sixes (1-1)",
            "Hard",
            "doubles",
        ),
        "One-sided finish distributions favor 5555. Against 1333, leaving 4466 wins more often by exactly 11579/3359232.",
    ),
    (
        "f32-tie-34",
        Race(
            &[1, 2, 2, 2, 3, 6],
            &[1, 1, 1, 2, 2, 3],
            [3, 4],
            "Float32 Tie Trap (3-4)",
            "Hard",
            "close-call",
        ),
        "Leaving 12222 beats 12223 by about 2.94011942e-8 in win probability. The two opponent probabilities round to the same float32.",
    ),
    (
        "last-roll-24-vs-1",
        Race(
            &[2, 4],
            &[1],
            [2, 4],
            "Last Roll 24 vs 1",
            "Easy",
            "last-roll",
        ),
        "Before rolling, you win on 23/36 ordered rolls. The displayed dice are already fixed. The solver refuses cube and match requests.",
    ),
    (
        "one-and-five",
        Race(
            &[2, 4, 4, 4, 5],
            &[2, 3, 4, 4, 5],
            [1, 5],
            "One above the stack",
            "Medium",
            "overshoot",
        ),
        "A five can take off the most distant checker. Consider when to use the ace.",
    ),
    (
        "four-and-five",
        Race(
            &[1, 4, 5, 6],
            &[1, 3, 3, 4],
            [4, 5],
            "A choice at six",
            "Easy",
            "bear-off",
        ),
        "Compare taking checkers off with moving the six-point checker closer.",
    ),
    (
        "three-twos",
        Race(
            &[2, 2, 2, 4, 6],
            &[1, 2, 4, 4],
            [2, 4],
            "A crowded two",
            "Medium",
            "die-order",
        ),
        "The six-point checker can use both dice. Compare that choice with using them separately.",
    ),
    (
        "five-points",
        Race(
            &[1, 2, 3, 4, 5],
            &[1, 2, 3, 5],
            [2, 5],
            "Five points covered",
            "Hard",
            "close-call",
        ),
        "Compare the four different boards you can leave after both dice.",
    ),
    (
        "high-three-six",
        Race(
            &[2, 2, 3, 3, 4, 6],
            &[1, 2, 3, 4, 5],
            [3, 6],
            "Three and six",
            "Easy",
            "bear-off",
        ),
        "How many checkers can you remove before your opponent rolls?",
    ),
    (
        "four-aces",
        Race(
            &[1, 2, 4, 5, 6],
            &[1, 2, 2, 4, 4],
            [1, 1],
            "Four aces",
            "Hard",
            "doubles",
        ),
        "A double gives you four moves. Compare spending them together with spreading them out.",
    ),
    (
        "two-low-pairs",
        Race(
            &[1, 1, 2, 2, 5, 6],
            &[1, 1, 3, 4, 5],
            [1, 5],
            "Two low pairs",
            "Medium",
            "distribution",
        ),
        "Compare the next rolls after moving a high checker and after taking checkers off.",
    ),
    (
        "three-and-four",
        Race(
            &[2, 2, 4, 5, 6],
            &[1, 2, 3, 4, 5],
            [3, 4],
            "The middle dice",
            "Medium",
            "die-order",
        ),
        "Compare moving the six-point checker with the three and with the four.",
    ),
    (
        "missing-three",
        Race(
            &[2, 4, 5, 6],
            &[1, 3, 5, 5],
            [1, 3],
            "A gap at three",
            "Hard",
            "distribution",
        ),
        "Compare the boards that spread checkers across several points with the boards that leave pairs.",
    ),
];
