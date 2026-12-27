//! Distance strings on input, one scalar, WitnessV2 or LR06 on stdout.
#![forbid(unsafe_code)]

use race_oracle::{Board, Error, Oracle, Roll, Rules, Tablebase, daily_puzzle};
use std::fs::File;
use std::io::{self, Read, Write};

const USAGE: &str = "usage: race-oracle-cli value US THEM | explain US THEM DICE PLAYED | export
       race-oracle-cli daily YYYY-MM-DD [slot] | verify-lr06 PATH
Boards are checker distances (e.g. 1333), or - for empty. Export reads binary LRP2 on stdin.";

const HELP: &str = "race-oracle-cli - exact cubeless bearoff oracle for Last Roll

Usage:
  race-oracle-cli value US THEM
  race-oracle-cli explain US THEM DICE PLAYED
  race-oracle-cli daily YYYY-MM-DD [slot]
  race-oracle-cli export < reference.lrp2 > bearoff6.lr06
  race-oracle-cli verify-lr06 PATH
  race-oracle-cli --help | -h | help

Commands:
  value US THEM              Print exact pre-roll win probability (f64)
  explain US THEM DICE PLAY  Print exact WitnessV2 JSON for the chosen play
  daily YYYY-MM-DD [slot]    Print deterministic UTC daily puzzle JSON (default slot: 1)
  export                     Verify binary LRP2 stdin and write qualified LR06 tablebase bytes
  verify-lr06 PATH           Validate an LR06 file and print stats JSON

Notation:
  US, THEM, PLAY  Checker distances 1-6 (for example 6666 or 1333), or - for empty
  DICE            Two dice digits 1-6 in observed order (for example 21 or 11)

Limits and errors:
  Cubeless bearoff only (1-6 checkers per side for explain/daily/export, up to 7 for value).
  Cube and match subcommands fail with UnsupportedCube and UnsupportedMatch.

Examples:
  race-oracle-cli value 24 1
  race-oracle-cli explain 6666 1333 11 5555
  race-oracle-cli daily 2026-12-26 1
  race-oracle-cli verify-lr06 dist/data/bearoff6.lr06";

fn parse_board(text: &str) -> Result<Board, Error> {
    if text == "-" {
        return Ok(Board::EMPTY);
    }
    if text.is_empty() || !text.bytes().all(|b| (b'1'..=b'6').contains(&b)) {
        return Err(Error::InvalidPoint);
    }
    let points: Vec<_> = text.bytes().map(|b| b - b'0').collect();
    Board::from_distances(&points)
}

fn parse_roll(text: &str) -> Result<Roll, Error> {
    match text.as_bytes() {
        [a @ b'1'..=b'6', b @ b'1'..=b'6'] => Roll::new(a - b'0', b - b'0'),
        _ => Err(Error::InvalidDie),
    }
}

fn parse_date(text: &str) -> Result<(u16, u8, u8), Error> {
    if text.len() != 10
        || !text.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 4 | 7) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(Error::InvalidDate);
    }
    Ok((
        text[..4].parse().map_err(|_| Error::InvalidDate)?,
        text[5..7].parse().map_err(|_| Error::InvalidDate)?,
        text[8..].parse().map_err(|_| Error::InvalidDate)?,
    ))
}

fn run(
    args: &[String],
    input: impl Read,
    mut output: impl Write,
) -> Result<(), Box<dyn std::error::Error>> {
    match args {
        [cmd] if matches!(cmd.as_str(), "-h" | "--help" | "help") => {
            writeln!(output, "{HELP}")?;
        }
        [cmd, us, them] if cmd == "value" => {
            let (us, them) = (parse_board(us)?, parse_board(them)?);
            let table = Oracle::solve(us.checkers().max(them.checkers()).max(1), Rules::Cubeless)?;
            writeln!(output, "{}", table.value(us, them)?)?;
        }
        [cmd, us, them, dice, played] if cmd == "explain" => {
            let (us, them) = (parse_board(us)?, parse_board(them)?);
            let (dice, played) = (parse_roll(dice)?, parse_board(played)?);
            let limit = us.checkers().max(them.checkers()).max(1);
            if limit > 6 {
                return Err(Error::InvalidLimit.into());
            }
            let table = Oracle::solve(limit, Rules::Cubeless)?;
            let proof = table.explain(us, them, dice, played)?;
            writeln!(output, "{}", table.witness_json(&proof)?)?;
        }
        [cmd] if cmd == "export" => {
            let mut reference = Vec::new();
            input.take(8 * 1024 * 1024).read_to_end(&mut reference)?;
            let bytes = Oracle::solve(6, Rules::Cubeless)?.verified_export(&reference)?;
            output.write_all(&bytes)?;
        }
        [cmd, path] if cmd == "verify-lr06" => {
            let mut bytes = Vec::new();
            File::open(path)?
                .take(4 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            let table = Tablebase::from_lr06_bytes(&bytes)?;
            writeln!(output, "{}", table.stats_json())?;
        }
        [cmd, date, rest @ ..] if cmd == "daily" && rest.len() <= 1 => {
            let (year, month, day) = parse_date(date)?;
            let slot = rest
                .first()
                .map(|s| s.parse::<u8>())
                .transpose()?
                .unwrap_or(1);
            writeln!(
                output,
                "{}",
                daily_puzzle(year, month, day, slot)?.to_json()
            )?;
        }
        [cmd, ..] if cmd == "cube" => return Err(Error::UnsupportedCube.into()),
        [cmd, ..] if cmd == "match" => return Err(Error::UnsupportedMatch.into()),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    run(&args, io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(s: &str) -> Result<String, String> {
        let args: Vec<_> = s.split_whitespace().map(str::to_owned).collect();
        let mut out = vec![];
        if let Err(e) = run(&args, io::empty(), &mut out) {
            assert!(out.is_empty());
            return Err(e.to_string());
        }
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn value_and_witness_from_distances() {
        let p: f64 = command("value 24 1").unwrap().trim().parse().unwrap();
        assert!((p - 23.0 / 36.0).abs() < 1e-15);
        let proof = command("explain 12 1 21 -").unwrap();
        assert!(proof.contains(r#""schema_version":"WitnessV2""#));
        assert!(proof.contains(r#""dice":[2, 1]"#));
        assert_eq!(command("value - 1").unwrap(), "1\n");
    }

    #[test]
    fn daily_requires_a_valid_iso_date() {
        assert_eq!(command("daily 2026-12-26"), command("daily 2026-12-26 1"));
        assert!(
            command("daily 2024-02-29 2")
                .unwrap()
                .contains("daily-2024-02-29-2")
        );
        for args in [
            "daily 2026-02-29",
            "daily 2026-2-19",
            "daily 2026-00-10",
            "daily 2026-12-26 256",
        ] {
            assert!(command(args).is_err());
        }
    }

    #[test]
    fn malformed_and_unsupported_inputs_produce_no_payload() {
        for (args, error) in [
            ("value - -", "BothEmpty"),
            ("value 77 1", "InvalidPoint"),
            ("value 11111111 1", "TooManyCheckers"),
            ("explain 12 1 20 -", "InvalidDie"),
            ("explain 12 1 21 12", "IllegalPlay"),
            ("export", "ReferenceMismatch"),
            ("cube 24 1", "UnsupportedCube"),
            ("match 24 1", "UnsupportedMatch"),
            ("value 24 1 cube", USAGE),
        ] {
            assert_eq!(command(args).unwrap_err(), error);
        }
        assert_eq!(parse_board(""), Err(Error::InvalidPoint));
    }

    #[test]
    fn help_flag_prints_usage_and_succeeds() {
        for flag in ["-h", "--help", "help"] {
            let out = command(flag).unwrap();
            assert!(out.contains("race-oracle-cli value US THEM"));
            assert!(out.contains("race-oracle-cli verify-lr06 PATH"));
        }
    }
}
