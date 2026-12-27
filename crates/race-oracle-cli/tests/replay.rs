use std::process::Command;

fn check_cli_witness(case: &str) {
    let status = Command::new("node")
        .args(["../../tests/replay.mjs", case])
        .arg(env!("CARGO_BIN_EXE_race-oracle-cli"))
        .status()
        .expect("Node.js is required to test the browser module");
    assert!(status.success());
}

#[test]
fn rejects_lossy_witness_numbers() {
    check_cli_witness("precision");
}

#[test]
fn checks_detached_witness_pins() {
    check_cli_witness("identity");
}
