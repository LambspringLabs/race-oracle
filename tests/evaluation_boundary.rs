use race_oracle::{Board, Error, Oracle, ROLLS, Roll, Rules};

fn board(points: &[u8]) -> Board {
    Board::from_distances(points).unwrap()
}

#[test]
fn offline_seven_checker_boundary() {
    let table = Oracle::solve(7, Rules::Cubeless).unwrap();
    assert_eq!(table.boards().len(), 1716);
    assert_eq!(table.arc_count(), 149_550);
    let ones = Roll::new(1, 1).unwrap();
    // The dossier records the two selectors' utilities, not move sequences.
    // Check their full legal preimages, including all four ties in case two.
    for (p, q, width_eight, full, multiplicity, change_pp) in [
        (
            board(&[2, 3, 3, 3, 6, 6]),
            board(&[1; 7]),
            0.335389,
            0.433337,
            1,
            9.7948,
        ),
        (
            board(&[1, 2, 2, 3, 4, 4, 5]),
            board(&[1, 1, 1, 1, 2, 2]),
            0.127077,
            0.013146,
            4,
            -11.3931,
        ),
    ] {
        let values: Vec<_> = table
            .legal(p, ones)
            .unwrap()
            .into_iter()
            .map(|child| 1.0 - table.value(q, child).unwrap())
            .collect();
        let matching = |target: f64| {
            values
                .iter()
                .copied()
                .filter(|&v| (v - target).abs() < 0.5e-6)
                .collect::<Vec<_>>()
        };
        let (narrow, wide) = (matching(width_eight), matching(full));
        assert_eq!(narrow.len(), 1);
        assert_eq!(wide.len(), multiplicity);
        assert!(
            wide.iter()
                .all(|v| ((v - narrow[0]) * 100.0 - change_pp).abs() < 0.00005)
        );
        let best = values.iter().copied().reduce(f64::max).unwrap();
        assert_eq!(best, narrow[0].max(wide[0]));
        assert_eq!(
            table.explain(p, q, ones, Board::EMPTY),
            Err(Error::InvalidLimit)
        );
    }
    assert_eq!(table.verified_export(&[]), Err(Error::InvalidLimit));
}

#[test]
fn ordered_last_roll_controls() {
    let table = Oracle::solve(2, Rules::Cubeless).unwrap();
    for (points, wins) in [([1, 5], 23), ([2, 3], 25), ([2, 4], 23), ([2, 5], 19)] {
        let us = board(&points);
        let them = board(&[1]);
        let count: u8 = ROLLS
            .iter()
            .filter(|&&roll| table.legal(us, roll).unwrap().contains(&Board::EMPTY))
            .map(|r| r.weight())
            .sum();
        assert_eq!(count, wins);
        assert!((table.value(us, them).unwrap() - f64::from(wins) / 36.0).abs() < 1e-15);
    }
    // A fixed benchmark position. Cubeless probabilities suffice for this
    // arithmetic check. The general cube and match APIs must still refuse.
    let win = table.value(board(&[2, 4]), board(&[1])).unwrap();
    let no_double = 2.0 * win - 1.0;
    let double_take = 2.0 * no_double;
    assert!((no_double - 10.0 / 36.0).abs() < 1e-15);
    assert!((double_take - 20.0 / 36.0).abs() < 1e-15);
    assert!(no_double < double_take && double_take < 1.0);
}

#[test]
fn invalid_and_terminal_queries_have_no_fallback() {
    assert!(matches!(
        Oracle::solve(4, Rules::Cube),
        Err(Error::UnsupportedCube)
    ));
    assert!(matches!(
        Oracle::solve(4, Rules::Match),
        Err(Error::UnsupportedMatch)
    ));
    for n in [0, 8, 255] {
        assert!(matches!(
            Oracle::solve(n, Rules::Cubeless),
            Err(Error::InvalidLimit)
        ));
    }
    assert_eq!(Board::new([255; 6]), Err(Error::TooManyCheckers));
    assert_eq!(Board::from_distances(&[6; 8]), Err(Error::TooManyCheckers));
    for face in [0, 7, 255] {
        assert_eq!(Board::from_distances(&[face]), Err(Error::InvalidPoint));
        assert_eq!(Roll::new(face, 1), Err(Error::InvalidDie));
        assert_eq!(Roll::new(1, face), Err(Error::InvalidDie));
    }
    let table = Oracle::solve(1, Rules::Cubeless).unwrap();
    let ace = board(&[1]);
    let off = Board::EMPTY;
    assert_eq!(table.value(ace, off), Ok(0.0));
    assert_eq!(table.value(off, ace), Ok(1.0));
    assert_eq!(table.value(off, off), Err(Error::BothEmpty));
    assert_eq!(
        table.value(ace, board(&[1, 2])),
        Err(Error::TooManyCheckers)
    );
    assert_eq!(table.optimal(off, off, ROLLS[0]), Err(Error::BothEmpty));
    assert_eq!(table.optimal(ace, off, ROLLS[0]), Err(Error::GameOver));
    assert_eq!(table.legal(off, ROLLS[0]), Err(Error::GameOver));
    assert_eq!(table.verified_export(&[]), Err(Error::InvalidLimit));
}

#[test]
fn full_turn_order_double_and_overshoot() {
    let table = Oracle::solve(4, Rules::Cubeless).unwrap();
    let p = board(&[1, 2]);
    let legal = table.legal(p, Roll::new(2, 1).unwrap()).unwrap();
    assert_eq!(legal, [Board::EMPTY, board(&[1])]);
    assert_eq!(table.legal(p, Roll::new(1, 2).unwrap()).unwrap(), legal);
    assert_eq!(
        table
            .legal(board(&[1, 2, 3]), Roll::new(5, 6).unwrap())
            .unwrap(),
        [board(&[1])]
    );
    assert_eq!(table.legal(board(&[6]), ROLLS[0]).unwrap(), [board(&[2])]);
    assert_eq!(
        table.legal(board(&[1; 4]), ROLLS[0]).unwrap(),
        [Board::EMPTY]
    );
    assert_eq!(
        table.legal(board(&[1]), Roll::new(6, 3).unwrap()).unwrap(),
        [Board::EMPTY]
    );
    assert_eq!(table.boards().len(), 210);
    assert_eq!(table.arc_count(), 10_504);
    for b in table.boards().iter().skip(1) {
        for r in ROLLS {
            let [a, c] = r.dice();
            let children = table.legal(*b, r).unwrap();
            assert!(!children.is_empty());
            assert_eq!(children, table.legal(*b, Roll::new(c, a).unwrap()).unwrap());
            assert!(children.iter().all(|child| child.pips() < b.pips()));
        }
    }
}
