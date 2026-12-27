use race_oracle::{Board, Error, Oracle, REFERENCE_REVISION, ROLLS, Rules};
use std::process::Command;

fn check_binary(table: &Oracle, bytes: &[u8]) {
    let n = table.boards().len();
    let read_u32 = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!(&bytes[..4], b"LR06");
    assert_eq!(read_u32(4), REFERENCE_REVISION);
    assert_eq!(read_u32(8), n as u32);
    assert_eq!(read_u32(12), 69_022);
    let plane = 16 + 6 * n;
    let directory = plane + n * n * 4;
    let edges = directory + (n * 21 + 1) * 4;
    assert_eq!(bytes.len(), edges + 2 * 69_022);
    assert!(bytes.len() <= 4 * 1024 * 1024);
    assert_eq!(read_u32(plane), u32::MAX);
    let mut max_error = 0.0_f64;
    let mut cursor = 0;
    for (p, &us) in table.boards().iter().enumerate() {
        assert_eq!(&bytes[16 + 6 * p..22 + 6 * p], &us.counts());
        for (q, &them) in table.boards().iter().enumerate() {
            let i = p * n + q;
            if i == 0 {
                continue;
            }
            let scalar = f64::from(f32::from_bits(read_u32(plane + i * 4)));
            assert!((0.0..=1.0).contains(&scalar));
            max_error = max_error.max((scalar - table.value(us, them).unwrap()).abs());
        }
        for (r, roll) in ROLLS.into_iter().enumerate() {
            assert_eq!(read_u32(directory + 4 * (p * 21 + r)) as usize, cursor);
            if us == Board::EMPTY {
                continue;
            }
            for child in table.legal(us, roll).unwrap() {
                let pos = edges + cursor * 2;
                let id = u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap());
                assert_eq!(table.boards()[id as usize], child);
                cursor += 1;
            }
        }
    }
    assert_eq!(read_u32(edges - 4), 69_022);
    assert_eq!(cursor, 69_022);
    assert!(max_error <= 1e-6);
    println!(
        "LR06 {} bytes, {cursor} arcs, 853775 valid scalars, max error {max_error:e}",
        bytes.len()
    );
}

#[test]
fn exhaustive_python_rationals_and_qualified_export() {
    let python = if cfg!(windows) { "python" } else { "python3" };
    let result = Command::new(python)
        .args(["-B", "../../reference/independent_solver.py", "--binary"])
        .output()
        .expect("Python 3 is required for exact parity");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut reference = result.stdout;
    let table = Oracle::solve(6, Rules::Cubeless).unwrap();
    assert_eq!(table.boards().len(), 924);
    assert_eq!(table.arc_count(), 69_022);
    for (limit, expected) in [(3, 73_289), (4, 545_699)] {
        let live: Vec<_> = table
            .boards()
            .iter()
            .copied()
            .filter(|b| (1..=limit).contains(&b.checkers()))
            .collect();
        let choices: usize = live
            .iter()
            .map(|&b| {
                ROLLS
                    .into_iter()
                    .filter(|&r| table.legal(b, r).unwrap().len() > 1)
                    .count()
            })
            .sum();
        assert_eq!(choices * live.len(), expected);
    }
    let bytes = table.verified_export(&reference).unwrap();
    check_binary(&table, &bytes);
    println!("LRP2 checked 43681 live pairs, 917301 roll decisions including ties");

    // Fail closed on an absent reference, a bad control count, a changed
    // legal edge, a NaN, a one-unit numerator error, a false optimum,
    // a short row or trailing data.
    let rejected = |r: &[u8]| {
        assert_eq!(
            table.verified_export(r).unwrap_err(),
            Error::ReferenceMismatch
        )
    };
    rejected(&[]);
    const HEADER: usize = 4 + 6 * 4;
    const FIRST_EDGE: usize = HEADER + 6 + 2 * 21 + 6 + 2;
    const FIRST_PAIR: usize = HEADER + 924 * (6 + 2 * 21) + 69_022 * 2 + 210 * 6;
    for i in [4, FIRST_EDGE, FIRST_PAIR + 24, FIRST_PAIR + 32 + 2] {
        reference[i] ^= 1;
        rejected(&reference);
        reference[i] ^= 1;
    }
    let original = reference[FIRST_PAIR..FIRST_PAIR + 8].to_owned();
    reference[FIRST_PAIR..FIRST_PAIR + 8].copy_from_slice(&f64::NAN.to_le_bytes());
    rejected(&reference);
    reference[FIRST_PAIR..FIRST_PAIR + 8].copy_from_slice(&original);

    // A legal but losing substitution. For (1,2) against (1) on 1-2,
    // bearing off both is the unique optimum. Leaving one ace is legal.
    let small: Vec<_> = table
        .boards()
        .iter()
        .copied()
        .filter(|b| b.checkers() <= 4)
        .collect();
    let us = Board::from_distances(&[1, 2]).unwrap();
    let rank = small.iter().position(|&b| b == us).unwrap();
    assert_eq!(table.legal(us, ROLLS[1]).unwrap(), [Board::EMPTY, small[1]]);
    let next_row = |row: usize| {
        let count = u16::from_le_bytes(reference[row..row + 2].try_into().unwrap());
        row + 2 + 2 * usize::from(count)
    };
    let mut offset = FIRST_PAIR;
    for _ in 0..(rank - 1) * (small.len() - 1) {
        offset += 32;
        for _ in ROLLS {
            offset = next_row(offset);
        }
    }
    offset = next_row(offset + 32);
    assert_eq!(&reference[offset..offset + 4], &[1, 0, 0, 0]);
    reference[offset + 2] = 1;
    rejected(&reference);
    reference[offset + 2] = 0;

    rejected(&reference[..reference.len() - 1]);
    reference.push(0);
    rejected(&reference);
}
