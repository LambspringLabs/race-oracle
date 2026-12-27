use race_oracle::{
    Board, Error, ExactQuery, ExplainCard, Oracle, ROLLS, Roll, Rules, Tablebase, curated_puzzles,
    daily_puzzle, witness::WitnessV2,
};
use std::collections::HashSet;
use std::process::Command;

fn oracle() -> &'static Oracle {
    Oracle::six_checker().unwrap()
}

fn board(text: &str) -> Board {
    Board::from_distances(&text.bytes().map(|b| b - b'0').collect::<Vec<_>>()).unwrap()
}

fn check_card(proof: &WitnessV2) -> ExplainCard {
    let card = ExplainCard::from_witness(proof).unwrap();
    assert_eq!(card.proof_class, "SOLVER_EXACT");
    assert!(card.reconciliation_residual <= 1e-6);
    let cells: Vec<_> = card.grid.iter().flatten().copied().collect();
    assert_eq!(
        card.rolls_better_for_preferred,
        cells.iter().filter(|&&x| x > 0.0).count() as u8
    );
    assert_eq!(
        card.rolls_better_for_played,
        cells.iter().filter(|&&x| x < 0.0).count() as u8
    );
    assert_eq!(
        card.rolls_better_for_preferred + card.rolls_better_for_played + card.rolls_tied,
        36
    );
    assert!((cells.iter().sum::<f64>() / 36.0 - proof.total_difference).abs() <= 1e-6);
    let mut weight = 0;
    for row in &proof.hypothetical_suffix {
        let [a, b] = row.roll.dice().map(|n| (n - 1) as usize);
        let delta = card.grid[a][b];
        assert_eq!(delta, card.grid[b][a]);
        assert!((delta * f64::from(row.weight) / 36.0 - row.contribution).abs() < 1e-15);
        weight += row.weight;
    }
    assert_eq!(weight, 36);
    let mut ranked: Vec<_> = proof
        .hypothetical_suffix
        .iter()
        .enumerate()
        .filter(|(_, r)| r.contribution != 0.0)
        .collect();
    ranked.sort_by(|a, b| b.1.contribution.abs().total_cmp(&a.1.contribution.abs()));
    assert_eq!(card.top_swings.len(), ranked.len().min(3));
    for (s, (index, row)) in card.top_swings.iter().zip(ranked) {
        assert_eq!(
            (s.index, s.dice, s.contribution),
            (index, row.roll.dice(), row.contribution)
        );
    }
    card
}

#[test]
fn exact_subgraphs_match_full_and_smaller_oracles() {
    let mut query = ExactQuery::new().unwrap();
    assert_eq!(query.visited_pairs(), 0);
    let ace = board("1");
    assert_eq!(query.value(ace, ace), Ok(1.0));
    assert_eq!(query.visited_pairs(), 2);
    assert_eq!(query.value(ace, ace), Ok(1.0));
    assert_eq!(query.visited_pairs(), 2);
    assert_eq!(
        query.value(Board::EMPTY, Board::EMPTY),
        Err(Error::BothEmpty)
    );
    assert_eq!(
        query.value(board("1111111"), ace),
        Err(Error::TooManyCheckers)
    );
    assert_eq!(
        query.optimal(ace, Board::EMPTY, ROLLS[0]),
        Err(Error::GameOver)
    );

    let full = oracle();
    let mut cases = vec![
        (board("6666"), board("1333"), ROLLS[0], board("5555")),
        (
            board("122236"),
            board("111223"),
            Roll::new(3, 4).unwrap(),
            board("12223"),
        ),
        (board("666666"), board("666666"), ROLLS[0], board("446666")),
    ];
    let live = &full.boards()[1..];
    for i in 0..512 {
        let k = (12347 * i + 7) % live.len().pow(2);
        let (us, them) = (live[k / live.len()], live[k % live.len()]);
        let roll = Roll::new((i % 6 + 1) as u8, (i / 6 % 6 + 1) as u8).unwrap();
        let legal = full.legal(us, roll).unwrap();
        cases.push((us, them, roll, legal[i % legal.len()]));
    }
    let smaller: Vec<_> = (1..6)
        .map(|k| Oracle::solve(k, Rules::Cubeless).unwrap())
        .collect();
    for k in 1..=5 {
        let us = Board::from_distances(&vec![6; k]).unwrap();
        cases.push((us, ace, ROLLS[1], full.legal(us, ROLLS[1]).unwrap()[0]));
    }
    let mut limits = HashSet::new();
    for (us, them, roll, played) in cases {
        let limit = us.checkers().max(them.checkers());
        limits.insert(limit);
        let expected = full.explain(us, them, roll, played).unwrap();
        let actual = query.explain(us, them, roll, played).unwrap();
        let text = full.witness_json(&expected).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(query.witness_json(&actual).unwrap(), text);
        assert_eq!(query.value(us, them), full.value(us, them));
        assert_eq!(query.legal(us, roll), full.legal(us, roll));
        assert_eq!(query.optimal(us, them, roll), full.optimal(us, them, roll));
        check_card(&actual);
        if limit < 6 {
            let small = &smaller[limit as usize - 1];
            let proof = small.explain(us, them, roll, played).unwrap();
            assert_eq!(small.witness_json(&proof).unwrap(), text);
        }
    }
    assert_eq!(limits.len(), 6);
    assert!(query.visited_pairs() < live.len() * (live.len() + 2));
}

#[test]
fn golden_bytes_and_direct_terminal_grid() {
    let mut query = ExactQuery::new().unwrap();
    let play = |q: &mut ExactQuery, b| {
        q.explain(board("12"), board("1"), Roll::new(2, 1).unwrap(), b)
            .unwrap()
    };
    let won = play(&mut query, Board::EMPTY);
    let raw = query.witness_json(&won).unwrap();
    // Pinned baseline CLI output, removing exactly its one final LF.
    assert_eq!(raw.len(), 8051);
    assert_eq!(
        Tablebase::sha256_hex(raw.as_bytes()),
        "6b34a4c26b877b8eb9bd5f58b98c85ae7edba2462ac82fb5126ca553293a7d03"
    );
    assert_eq!(check_card(&won).rolls_tied, 36);
    let proof = play(&mut query, board("1"));
    let card = check_card(&proof);
    assert_eq!(card.grid, [[1.0; 6]; 6]);
    assert_eq!(
        (card.immediate_wins_preferred, card.immediate_wins_played),
        (36, 0)
    );
    assert_eq!(
        (
            card.opponent_immediate_wins_preferred,
            card.opponent_immediate_wins_played
        ),
        (0, 36)
    );
    let reject = |change: fn(&mut WitnessV2)| {
        let mut bad = proof.clone();
        change(&mut bad);
        assert_eq!(ExplainCard::from_witness(&bad), Err(Error::InvalidProof));
    };
    reject(|w| w.hypothetical_suffix.clear());
    reject(|w| w.hypothetical_suffix[0].contribution = f64::NAN);
    reject(|w| w.hypothetical_suffix[0].weight = 2);
    reject(|w| w.hypothetical_suffix[0].preferred.chosen_reply = Some(Board::EMPTY));
    reject(|w| w.total_difference = 0.5);
}

#[test]
fn explain_card_rejects_forged_and_incomplete_optimal_ties() {
    let table = oracle();
    let roll = Roll::new(2, 1).unwrap();
    let ace = board("1");
    let pair = board("12");
    let reject = |proof: &WitnessV2| {
        assert_eq!(table.replay(proof), Err(Error::InvalidProof));
        assert_eq!(ExplainCard::from_witness(proof), Err(Error::InvalidProof));
    };

    // A legal but losing alternative appended to the direct win.
    let mut won = table.explain(pair, ace, roll, Board::EMPTY).unwrap();
    assert_eq!(won.ties, [Board::EMPTY]);
    assert!(table.legal(pair, roll).unwrap().contains(&ace));
    won.ties.push(ace);
    reject(&won);

    // Removing another true tie still leaves the played move in the list.
    let mut tied = table
        .explain(board("56"), ace, ROLLS[1], board("35"))
        .unwrap();
    assert_eq!(tied.ties.len(), 3);
    tied.ties.retain(|&action| action != board("44"));
    assert_eq!(tied.ties.len(), 2);
    reject(&tied);

    let mut reply = table.explain(pair, pair, roll, ace).unwrap();
    let branch = &mut reply.hypothetical_suffix[1].played;
    assert_eq!(branch.ties, [Board::EMPTY]);
    assert!(branch.legal_actions.contains(&ace));
    branch.ties.push(ace);
    reject(&reply);
}

#[test]
fn full_lr06_parity_and_corruption_controls() {
    let reference = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-B", "../../reference/independent_solver.py", "--binary"])
        .output()
        .unwrap();
    assert!(
        reference.status.success(),
        "{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    let full = oracle();
    let bytes = full.verified_export(&reference.stdout).unwrap();
    assert_eq!(bytes.len(), 3_636_328);
    assert!(bytes.len() <= 4 * 1024 * 1024);
    let table = Tablebase::from_lr06_bytes(&bytes).unwrap();
    assert_eq!((table.board_count(), table.arc_count()), (924, 69_022));
    assert_eq!(
        table.scalar_value(Board::EMPTY, Board::EMPTY),
        Err(Error::BothEmpty)
    );
    assert_eq!(
        table.scalar_value(board("1111111"), board("1")),
        Err(Error::TooManyCheckers)
    );
    let mut checked = 0;
    let mut max_error = 0.0_f64;
    for &us in full.boards() {
        for roll in ROLLS {
            assert_eq!(table.legal(us, roll), full.legal(us, roll));
        }
        for &them in full.boards() {
            if (us, them) == (Board::EMPTY, Board::EMPTY) {
                continue;
            }
            let diff = table.scalar_value(us, them).unwrap() - full.value(us, them).unwrap();
            max_error = max_error.max(diff.abs());
            checked += 1;
        }
    }
    assert_eq!(checked, 853_775);
    assert!(max_error <= 1e-6);
    println!("Checked {checked} LR06 pairs, max error {max_error:e}");
    let reject = |offset: usize, change: &[u8], error| {
        let mut bad = bytes.clone();
        bad[offset..offset + change.len()].copy_from_slice(change);
        assert_eq!(Tablebase::from_lr06_bytes(&bad).unwrap_err(), error);
    };
    let plane = 16 + 6 * 924;
    let offsets = plane + 924 * 924 * 4;
    let edges = offsets + (924 * 21 + 1) * 4;
    for offset in [0, 4, 8, 12, 16] {
        reject(offset, &[bytes[offset] ^ 1], Error::ReferenceMismatch);
    }
    reject(plane, &[0], Error::InvalidProbability);
    reject(
        plane + 4,
        &f32::NAN.to_le_bytes(),
        Error::InvalidProbability,
    );
    reject(
        plane + 4 * 925,
        &0.75_f32.to_le_bytes(),
        Error::ReferenceMismatch,
    );
    reject(
        offsets + 22 * 4,
        &0_u32.to_le_bytes(),
        Error::InvalidDependency,
    );
    reject(edges, &1_u16.to_le_bytes(), Error::InvalidDependency);
    assert_eq!(
        Tablebase::from_lr06_bytes(&bytes[..bytes.len() - 1]).unwrap_err(),
        Error::ReferenceMismatch
    );
    let mut extra = bytes;
    extra.push(0);
    assert_eq!(
        Tablebase::from_lr06_bytes(&extra).unwrap_err(),
        Error::ReferenceMismatch
    );
}

#[test]
fn daily_calendar_and_landmarks() {
    let full = oracle();
    let mut unique = HashSet::new();
    let mut n = 0;
    for (month, length) in (1..=12).zip([31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]) {
        for day in 1..=length {
            let p = daily_puzzle(2026, month, day, 1).unwrap();
            assert_eq!(p, daily_puzzle(2026, month, day, 1).unwrap());
            assert_eq!(p.puzzle_id, format!("daily-2026-{month:02}-{day:02}-1"));
            assert!((4..=6).contains(&p.us.checkers()) && (4..=6).contains(&p.them.checkers()));
            assert_eq!(p.legal_actions, full.legal(p.us, p.dice).unwrap());
            assert!(p.legal_actions.len() >= 2);
            let best = full.optimal(p.us, p.them, p.dice).unwrap();
            assert_eq!(best.len(), 1);
            let mut varied = false;
            for &a in &p.legal_actions {
                if best.contains(&a) {
                    continue;
                }
                let proof = full.explain(p.us, p.them, p.dice, a).unwrap();
                assert!(proof.total_difference >= 0.015, "{}", p.puzzle_id);
                let card = check_card(&proof);
                varied |= card.grid.iter().flatten().any(|&x| x != card.grid[0][0]);
            }
            assert!(varied);
            unique.insert((p.us, p.them, p.dice.dice()));
            n += 1;
        }
    }
    assert_eq!((n, unique.len()), (365, 36));
    for (y, m, d) in [
        (0, 1, 1),
        (2026, 2, 29),
        (2026, 2, 30),
        (2026, 13, 1),
        (2026, 0, 10),
        (1900, 2, 29),
        (2026, 4, 31),
        (2026, 3, 0),
    ] {
        assert_eq!(daily_puzzle(y, m, d, 1), Err(Error::InvalidDate));
    }
    for year in [2000, 2024] {
        assert!(daily_puzzle(year, 2, 29, 0).is_ok());
    }
    assert_eq!(
        daily_puzzle(2026, 12, 31, 2).unwrap().us,
        daily_puzzle(2027, 1, 1, 1).unwrap().us
    );
    let landmarks = curated_puzzles();
    assert!(landmarks.len() >= 10);
    for p in &landmarks {
        assert_eq!(p.legal_actions, full.legal(p.us, p.dice).unwrap());
        assert!(p.legal_actions.len() > 1);
    }
    let find = |id: &str| landmarks.iter().find(|p| p.puzzle_id == id).unwrap();
    for (id, decoy, preferred, difference) in [
        ("four-sixes-11", "5555", "4466", 11579.0 / 3359232.0),
        ("f32-tie-34", "12223", "12222", 2.94011942e-8),
    ] {
        let p = find(id);
        let w = full.explain(p.us, p.them, p.dice, board(decoy)).unwrap();
        assert_eq!(w.ties, [board(preferred)]);
        assert!((w.total_difference - difference).abs() < 1e-15);
    }
    let p = find("last-roll-24-vs-1");
    assert!((full.value(p.us, p.them).unwrap() - 23.0 / 36.0).abs() < 1e-15);
}
