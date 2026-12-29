# Lambspring Race Oracle

Exact solver for backgammon bearoff races, written in Rust with zero external dependencies, paired with the offline WebAssembly browser app (**Last Roll**). Given two home boards and a dice roll, it computes exact cubeless win probabilities over rational arithmetic, identifies every optimal afterstate without floating-point tie breaks, and emits independently replayable `WitnessV2` proofs explaining what each play costs.

**Live Demo:** [Try Last Roll in your browser](https://lambspringlabs.github.io/race-oracle/) (runs locally in WebAssembly with zero network requests after load).

## Why Exact Two-Sided Play Matters

Ranking bearoff moves by a player's own finish-roll distribution can pick the wrong move. Take `6666` vs `1333` with roll `1-1`:

* Leaving `4466` beats leaving `5555` by exactly `11579/3359232` in win probability (`~0.345` percentage points).
* Across all 4-checker cubeless bearoff decisions (`545,699` non-forced positions), one-sided finish distributions pick a strictly inferior play `157` times, and minimum-roll heuristics disagree `11,074` times.

The Rust core uses only `std`. The CLI depends only on the local library. Builds, proofs, and tests run offline with no network access, external crates, npm packages, or prebuilt tables.

See [docs/HOW_TO_USE.md](docs/HOW_TO_USE.md) for the complete guide covering the browser app, CLI commands and sample outputs, `LR06` tablebase build and verification, daily puzzle math, tie-aware grading, independent `reference/replay.mjs` verification, and non-goals.

## Quick Start

Verified with Rust and Cargo 1.97.1 (`wasm32-unknown-unknown` stdlib installed for WASM), Python 3.13, and Node.js 24.

### Build and run the CLI

```sh
cargo build --release --locked --offline
cargo run --release --locked --offline -p race-oracle-cli -- --help
cargo run --release --locked --offline -p race-oracle-cli -- value 24 1
cargo run --release --locked --offline -p race-oracle-cli -- explain 6666 1333 11 5555
cargo run --release --locked --offline -p race-oracle-cli -- daily 2026-12-26 1
```

Each board digit is a checker's distance from bearing off (`1` through `6`), or `-` for an empty board. Dice are in observed order. The last argument to `explain` is the board left after the play.

In the first example (`24` vs `1`), the mover wins on 23 of 36 ordered rolls (`0.6388888888888888`). In the second (`6666` vs `1333` on `11`), leaving `4466` beats `5555` by exactly `11579/3359232` in win probability, a counterexample to ranking plays by one-sided finish distributions.

### Build and play Last Roll locally

```sh
node scripts/build-last-roll.mjs
node --test tests/wasm_parity.mjs
target/release/race-oracle-cli verify-lr06 dist/data/bearoff6.lr06
python -B -m http.server 8090 --bind 127.0.0.1 --directory dist
```

Open `http://127.0.0.1:8090/` in a browser. The bundle has strict zero-egress CSP, loads only local assets, and pins every file's byte length and SHA-256 in `dist/manifest.json`.

## Workspace Layout

| Path | Responsibility |
| --- | --- |
| `crates/race-oracle` | Exact cubeless bearoff solver (`Oracle`, `ExactQuery`, `Tablebase`, `WitnessV2`, `ExplainCard`, daily and landmark catalogs) |
| `crates/race-oracle-cli` | Command-line interface (`value`, `explain`, `daily`, `export`, `verify-lr06`, `--help`) |
| `crates/last-roll-wasm` | Synchronous single-instance `wasm32-unknown-unknown` C ABI capped at 128 MiB linear memory, zero host imports |
| `web/` | Zero-egress browser UI (`index.html`, `app.mjs`, `engine.mjs`, `wasm-bridge.mjs`, `board-view.mjs`, `styles.css`) |
| `reference/` | Independent Python exact solver (`independent_solver.py`), browser/Node BigInt verifier (`replay.mjs`), detached pin helper (`pin.mjs`) |
| `scripts/build-last-roll.mjs` | Offline reproducible builder for `dist/` (CLI, WASM, `LR06` export, `manifest.json`) |
| `tests/` | Rust parity/boundary/witness/tablebase tests and Node WASM/UI/replay tests |
| `docs/HOW_TO_USE.md` | Full player, operator, CLI, `LR06`, and verification guide |

## Exact Solver and WASM Runtime

Rust stores occupancies at distances 1 through 6 and solves all nonempty board pairs in increasing total pip order using exact rational arithmetic over `1/36^33` (three big-endian radix-`36^11` `u64` limbs). Conversion to `f64` happens only at the output boundary, after exact subtraction for differences. Exact equality preserves all optimal ties with no epsilon or float32 ranking.

* `Oracle::solve(limit, Rules::Cubeless)` supports 1 to 6 checkers per side (7 for offline evaluation only).
* `ExactQuery::new()` lazily fills only the reachable subgraph for native callers.
* `initLastRollWasm` calls `lr_prepare` once in the Web Worker to build the immutable 6-checker exact table (~20 MiB) and runs a startup self-check on the four-sixes landmark (`6666` vs `1333`, `1-1`, decoy `5555`). Every play verdict is independently replayed in the worker before display.
* `loadLr06(bytes)` or `loadLocalLr06()` loads the optional `bearoff6.lr06` float32 scalar lookup table (3,636,328 bytes, 924 boards, 69,022 arcs, max scalar error `< 2.981e-8`). Decisions and proofs always use the exact solver.

## Independent Replay and Detached Pins

`WitnessV2` binds the position, observed dice, played afterstate, optimal counterfactual tie set, and all 21 opposing roll classes to a rule context (`cubeless`) and `reference_revision: 1`.

```sh
cargo run --quiet --release --locked --offline -p race-oracle-cli -- explain 12 1 21 - > witness.json
node reference/pin.mjs < witness.json > witness.pins.json
```

`reference/replay.mjs` verifies raw JSON text (`replayJSON`) with its own move generator and BigInt solver, rejecting duplicate keys, nonfinite values, lossy precision mutations, illegal replies, and reconciliation drift. `verifyPinnedJSON(candidateText, trustedPins)` enforces both `raw_sha256` and `canonical_sha256` from a detached `WitnessV2PinsV1` record.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
python -B reference/independent_solver.py
cargo test --locked --release --workspace -- --nocapture
node scripts/build-last-roll.mjs
node --test tests/wasm_parity.mjs
```

| Maximum checkers per side | Non-forced decisions | Minimum-roll disagreements | Distribution errors |
| ---: | ---: | ---: | ---: |
| 3 | 73,289 | 371 | 0 |
| 4 | 545,699 | 11,074 | 157 |

| On roll | Opponent | Width eight | Full one-ply | Change in percentage points |
| --- | --- | ---: | ---: | ---: |
| 233366 | 1111111 | 0.335389 | 0.433337 | +9.7948 |
| 1223445 | 111122 | 0.127077 | 0.013146 | -11.3931 |

## Non-Goals

Cube decisions, match equity, contact positions, gammon or backgammon scoring, and individual checker identities are explicitly out of scope. Cube and match requests fail closed with distinct errors (`UnsupportedCube`, `UnsupportedMatch`).

## License

Code is licensed under the [MIT License](LICENSE). The bundled `Source Sans 3` variable font (`brand/SourceSans3VF-Upright.woff2`) is Copyright 2023 Adobe and licensed under the SIL Open Font License 1.1 (`brand/SourceSans3-OFL.txt`).
