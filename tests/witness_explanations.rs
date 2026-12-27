use std::io::{BufWriter, Write};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use race_oracle::{
    Board, Error, Oracle, ROLLS, Roll, Rules,
    witness::{Terminal, WitnessV2},
};

fn table() -> &'static Oracle {
    static TABLE: OnceLock<Oracle> = OnceLock::new();
    TABLE.get_or_init(|| Oracle::solve(6, Rules::Cubeless).unwrap())
}

fn board(points: &[u8]) -> Board {
    Board::from_distances(points).unwrap()
}

fn four_sixes() -> WitnessV2 {
    table()
        .explain(
            board(&[6; 4]),
            board(&[1, 3, 3, 3]),
            ROLLS[0],
            board(&[5; 4]),
        )
        .unwrap()
}

#[test]
fn one_sided_distribution_loses_to_conditioned_play() {
    let proof = four_sixes();
    assert_eq!(proof.ties, [board(&[4, 4, 6, 6])]);
    assert_eq!(proof.preferred_action, proof.ties[0]);
    assert!((proof.total_difference - 11579.0 / 3359232.0).abs() < 1e-15);
    assert!((proof.preferred_value - proof.played_value - proof.total_difference).abs() < 1e-15);
    assert!(
        proof
            .hypothetical_suffix
            .iter()
            .any(|r| r.contribution > 0.0)
    );
    table().replay(&proof).unwrap();
}

#[test]
fn direct_terminal_never_invents_a_response() {
    let roll = Roll::new(2, 1).unwrap();
    let p = board(&[1, 2]);
    let ace = board(&[1]);
    let proof = table().explain(p, ace, roll, ace).unwrap();
    assert_eq!(proof.observed_roll.dice(), [2, 1]);
    assert_eq!(proof.total_difference, 1.0);
    for row in &proof.hypothetical_suffix {
        assert_eq!(row.played.chosen_reply, Some(Board::EMPTY));
        assert_eq!(row.played.terminal, Terminal::Loss);
        assert_eq!(row.preferred.terminal, Terminal::Win);
        assert_eq!(row.preferred.chosen_reply, None);
        assert!(row.preferred.legal_actions.is_empty() && row.preferred.ties.is_empty());
        assert_eq!(row.preferred.them, ace);
        assert_eq!(row.contribution, f64::from(row.weight) / 36.0);
    }
    let won = table().explain(p, ace, roll, Board::EMPTY).unwrap();
    assert_eq!(won.total_difference, 0.0);
    assert!(
        won.hypothetical_suffix
            .iter()
            .all(|r| r.played.terminal == Terminal::Win)
    );
    assert_eq!(table().explain(p, ace, roll, p), Err(Error::IllegalPlay));
    assert_eq!(
        table().explain(p, Board::EMPTY, roll, ace),
        Err(Error::GameOver)
    );
}

#[test]
fn retain_all_ties_and_do_not_criticize_an_equivalent_play() {
    // Neither legal play finishes before the opponent bears off the lone ace.
    let us = board(&[5, 6]);
    let them = board(&[1]);
    let roll = Roll::new(1, 2).unwrap();
    let legal = table().legal(us, roll).unwrap();
    assert!(legal.len() > 1);
    let last = *legal.last().unwrap();
    let proof = table().explain(us, them, roll, last).unwrap();
    assert_eq!(proof.ties, legal);
    assert_eq!(proof.preferred_action, last);
    assert_eq!(proof.total_difference, 0.0);
    assert!(
        proof
            .hypothetical_suffix
            .iter()
            .all(|r| r.preferred == r.played)
    );
}

#[test]
fn float32_creates_a_false_optimum() {
    let us = board(&[1, 2, 2, 2, 3, 6]);
    let them = board(&[1, 1, 1, 2, 2, 3]);
    let played = board(&[1, 2, 2, 2, 3]);
    let best = board(&[1, 2, 2, 2, 2]);
    let loss = |b| table().value(them, b).unwrap();
    assert_eq!(loss(played) as f32, loss(best) as f32);
    assert!(loss(played) > loss(best));
    let proof = table()
        .explain(us, them, Roll::new(3, 4).unwrap(), played)
        .unwrap();
    assert_eq!(proof.ties, [best]);
    assert!((proof.total_difference - 2.94011942e-8).abs() < 1e-15);
}

#[test]
fn incomplete_illegal_wrong_weight_or_invented_evidence_cannot_be_published() {
    let proof = four_sixes();
    let reject = |modify: fn(&mut WitnessV2)| {
        let mut bad = proof.clone();
        modify(&mut bad);
        assert_eq!(table().replay(&bad), Err(Error::InvalidProof));
        assert_eq!(table().witness_json(&bad), Err(Error::InvalidProof));
    };
    reject(|p| p.hypothetical_suffix.clear());
    reject(|p| p.hypothetical_suffix.swap(0, 1));
    reject(|p| p.hypothetical_suffix[1].weight = 1);
    reject(|p| p.hypothetical_suffix[0].played.legal_actions.clear());
    reject(|p| p.hypothetical_suffix[0].preferred.chosen_reply = None);
    reject(|p| p.hypothetical_suffix[0].played.terminal = Terminal::Win);
    reject(|p| p.hypothetical_suffix[0].played.utility = f64::NAN);
    reject(|p| p.hypothetical_suffix[0].contribution += 0.01);
    reject(|p| p.preferred_action = p.played_action);
    reject(|p| p.ties.clear());
    reject(|p| p.total_difference = 0.0);
}

#[test]
fn ten_thousand_distinct_adversarial_positions_replay_offline() {
    let mut verifier = Command::new("node")
        .arg("../../tests/replay.mjs")
        .stdin(Stdio::piped())
        .spawn()
        .expect("Node.js is required to test the browser module");
    let mut input = BufWriter::new(verifier.stdin.take().unwrap());
    let table = table();
    let live = &table.boards()[1..];
    let mut max_error = 0.0_f64;
    let mut checked = 0;
    let mut improved = 0;
    let mut tied = 0;
    // Coprime stride permutes the full Cartesian product without replacement.
    let pairs = live.len().pow(2);
    for i in 0..pairs {
        let index = (i * 12_347 + 7) % pairs;
        let (us, them) = (live[index / live.len()], live[index % live.len()]);
        let roll = Roll::new((i % 6 + 1) as u8, (i / 6 % 6 + 1) as u8).unwrap();
        let legal = table.legal(us, roll).unwrap();
        if legal.len() < 2 {
            continue;
        }
        // Deliberately select the worst alternative, retaining genuine ties.
        let loss = |b| table.value(them, b).unwrap();
        let played = *legal
            .iter()
            .max_by(|&&a, &&b| loss(a).total_cmp(&loss(b)))
            .unwrap();
        let proof = table.explain(us, them, roll, played).unwrap();
        improved += usize::from(proof.total_difference > 0.0);
        tied += usize::from(proof.ties.len() > 1);
        let rows = &proof.hypothetical_suffix;
        assert_eq!(rows.len(), 21);
        assert_eq!(rows.iter().map(|r| r.weight).sum::<u8>(), 36);
        let sum: f64 = rows.iter().map(|r| r.contribution).sum();
        max_error = max_error.max((sum - proof.total_difference).abs());
        writeln!(input, "{}", table.witness_json(&proof).unwrap()).unwrap();
        checked += 1;
        if checked == 10_000 {
            break;
        }
    }
    input.flush().unwrap();
    drop(input);
    assert!(verifier.wait().unwrap().success());
    println!(
        "{checked} witnesses, {improved} strict improvements, {tied} tied optima, max residual {max_error:e}"
    );
    assert_eq!(checked, 10_000);
    assert!(improved > 0 && tied > 0);
    assert!(max_error <= 1e-6);
}
