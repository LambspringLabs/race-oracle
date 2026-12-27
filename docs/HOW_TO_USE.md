# How to Use Lambspring Race Oracle and Last Roll

Practical guide for building, playing, querying, exporting, and verifying the exact cubeless bearoff solver (`race-oracle-cli`) and the zero-egress WebAssembly browser app (**Last Roll**).

## Quick Start

Prerequisites: Rust toolchain with the `wasm32-unknown-unknown` target installed (verified on Rust 1.97.1), Python 3.13, and Node.js 24. Everything builds and tests offline with zero external crates or npm packages.

### Build and test the CLI

```sh
cargo build --release --locked --offline
target/release/race-oracle-cli --help
target/release/race-oracle-cli value 24 1
target/release/race-oracle-cli explain 6666 1333 11 5555
```

### Build and serve the Last Roll browser app

```sh
node scripts/build-last-roll.mjs
node --test tests/wasm_parity.mjs
python -B -m http.server 8090 --bind 127.0.0.1 --directory dist
```

Open `http://127.0.0.1:8090/` in any modern browser. Web Crypto requires either loopback HTTP (`127.0.0.1` / `localhost`) or HTTPS.

## Playing Last Roll in the Browser

The app (`web/` -> built into `dist/`) runs 100% locally in a Web Worker using `dist/wasm/last_roll_wasm.wasm`. Its Content Security Policy (`default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'`) blocks all outbound network requests.

### Play modes

* **Daily:** Selects one of 36 curated puzzles deterministically from Gregorian UTC days since `1970-01-01` plus `slot` (default `1`), modulo `36`. Every daily puzzle has a unique optimal play at least 1.5 percentage points ahead of the second-best legal afterstate.
* **Landmarks:** Offers 12 named positions, including the 23/36 last roll and the two ranking traps where one-sided finish distributions disagree with exact two-sided optimal play.
* **Sandbox:** Accepts 1 to 6 checkers per side on points 1 through 6. Type checker distances directly (for example `244` puts one checker on 2 and two on 4) or click any board point to add/remove checkers. Choose exact dice or press **Roll dice** (uses `crypto.getRandomValues` rejection sampling). Switching the rule selector to **Cube** or **Match** demonstrates the fail-closed boundary (`UnsupportedCube` / `UnsupportedMatch`); no position is scored until **Cubeless** is selected again.

### Tie-aware grading and Roll Explorer

1. Pick the resulting board after your play and press **Lock in play**.
2. Before showing a verdict, the worker independently replays the raw `WitnessV2` JSON with `reference/replay.mjs`, verifying the selected position, dice, played afterstate, 6x6 grid, win/loss counts, swing ranking, and reconciliation. If verification fails, the UI clears the result and disables downloads.
3. **Tie-aware grading:** Exact arithmetic keeps every maximizing afterstate in `counterfactual.ties`. Playing any member of the exact tie set earns full credit (`total_difference = 0`).
4. **Roll Explorer:** Displays all 36 ordered opponent replies (first die by row, second die by column). Expand **Check the arithmetic** to inspect the 21 unordered roll classes: doubles carry weight `1/36`, and non-doubles carry weight `2/36` (sum each of the 21 rows once).
5. **Witness and detached pins:** Download `WitnessV2` and `WitnessV2PinsV1` separately. Use the **Verify a saved witness** panel at the bottom of the page to verify any previously saved pair locally on your device.

## Static Build and Hosting

`node scripts/build-last-roll.mjs` performs a staged offline build:

1. Builds `race-oracle-cli` and `last-roll-wasm` (`--target wasm32-unknown-unknown --release --locked --offline`).
2. Checks that the WASM module has zero host imports and refuses linear memory growth past 128 MiB.
3. Runs `python -B reference/independent_solver.py --binary` to produce the `LRP2` verification transcript, pipes it into `race-oracle-cli export`, verifies the resulting `bearoff6.lr06` with `verify-lr06`, and asserts exact size (`3,636,328` bytes), `924` boards, `69,022` arcs, and `revision: 1`.
4. Copies the verified WASM, `bearoff6.lr06`, `web/*`, `brand/*`, and `reference/replay.mjs` into a staging folder under `target/`, writes `manifest.json` (`LastRollManifestV1`) with byte counts and SHA-256 digests for every shipped file, and atomically replaces `dist/` only after every check passes.

For static hosting:

* Mount the contents of `dist/` at `/play/last-roll/` and redirect `/play/last-roll` to `/play/last-roll/`.
* Serve `.mjs` with a JavaScript MIME type (`text/javascript`) and `.wasm` as `application/wasm`.
* Serve over HTTPS (or loopback HTTP locally) so Web Crypto (`crypto.subtle`) is available for detached pin hashing and file verification.
* Compare `dist/manifest.json` across clean builds on the same toolchain to confirm deterministic asset digests.

## CLI Reference (`race-oracle-cli`)

Run `race-oracle-cli --help` (or `-h` / `help`) to display usage and exit 0. Malformed commands or invalid positions write nothing to stdout and exit non-zero with a short error token.

### Board and dice notation

* **Board (`US`, `THEM`, `PLAYED`):** One digit per checker (`1` through `6`) giving its distance from bearing off (order of digits does not matter; `24` and `42` are the same board). Use `-` for an empty board.
* **Dice (`DICE`):** Two digits `1` through `6` in observed order (for example `21` preserves `[2, 1]` in `observed_prefix.dice`).
* **Checker limits:** 1 to 6 checkers per side for `explain`, `daily`, and `export`. `value` accepts up to 7 checkers per side for offline evaluation.

### Commands and sample outputs

#### `value US THEM`

Prints the exact pre-roll win probability for `US` to move against `THEM`, rounded to `f64` at the output boundary.

```sh
cargo run --quiet --release --locked --offline -p race-oracle-cli -- value 24 1
```

Sample output:

```text
0.6388888888888888
```

#### `explain US THEM DICE PLAYED`

Computes and self-replays an exact `WitnessV2` JSON document explaining `PLAYED` against the optimal counterfactual tie set.

```sh
cargo run --quiet --release --locked --offline -p race-oracle-cli -- explain 6666 1333 11 5555
```

Sample output (abbreviated):

```json
{"schema_version":"WitnessV2","rule_context":"cubeless","reference_revision":1,"units":"win_probability","proof_class":"SOLVER_EXACT","position":{"us":[0,0,0,0,0,4],"them":[1,0,3,0,0,0]},"observed_prefix":{"dice":[1,1],"played_action":[0,0,0,0,4,0]},"counterfactual":{"preferred_action":[0,0,0,2,0,2],"ties":[[0,0,0,2,0,2]]},"hypothetical_suffix":[...21 roll classes...],"total_difference":0.003446918819539704,"verified_motifs":[],"omissions":[]}
```

Note on exact bytes: the CLI terminates stdout with a single LF (`\n`). The WASM function `explainWitnessJson` ends directly at the closing `}`. Strip exactly the CLI's final LF if comparing CLI bytes against WASM bytes or issuing shared raw pins.

#### `daily YYYY-MM-DD [slot]`

Prints the curated daily puzzle JSON for a valid Gregorian ISO date (`YYYY-MM-DD`) and optional `u8` slot (default `1`). Invalid calendar dates such as `2026-02-29` fail with `InvalidDate`.

```sh
cargo run --quiet --release --locked --offline -p race-oracle-cli -- daily 2026-12-26 1
```

Sample output (abbreviated):

```json
{"puzzle_id":"daily-2026-12-26-1","title":"...","us":[...],"them":[...],"dice":[...],"legal_actions":[...],"difficulty":"..."}
```

#### `export` and `verify-lr06 PATH`

`export` reads a binary `LRP2` verification transcript on stdin, checks all 924 six-checker boards and 69,022 arcs, and writes the 3,636,328-byte `LR06` binary tablebase to stdout. Any discrepancy blocks output with `ReferenceMismatch`.

`verify-lr06 PATH` parses and validates an `LR06` file (capped at 4 MiB) and prints stats JSON:

```sh
target/release/race-oracle-cli verify-lr06 dist/data/bearoff6.lr06
```

Sample output:

```json
{"bytes":3636328,"boards":924,"arcs":69022,"revision":1,"sha256":"..."}
```

#### Explicit boundary errors

| Invocation | Error |
| --- | --- |
| `race-oracle-cli cube 24 1` | `UnsupportedCube` |
| `race-oracle-cli match 24 1` | `UnsupportedMatch` |
| `race-oracle-cli value - -` | `BothEmpty` |
| `race-oracle-cli value 77 1` | `InvalidPoint` |
| `race-oracle-cli value 11111111 1` | `TooManyCheckers` |
| `race-oracle-cli explain 12 1 20 -` | `InvalidDie` |
| `race-oracle-cli explain 12 1 21 12` | `IllegalPlay` |

## `LR06` Tablebase Builder and Verification

To build and verify `bearoff6.lr06` manually without running the full `dist/` script, pipe the Python reference solver's binary `LRP2` transcript into `race-oracle-cli export` over a binary-safe pipe (avoid shell text-encoding pipelines on Windows):

```python
import pathlib, subprocess, sys

ref = subprocess.check_output([sys.executable, "-B", "reference/independent_solver.py", "--binary"])
assert ref[:4] == b"LRP2"
lr06 = subprocess.check_output(["target/release/race-oracle-cli", "export"], input=ref)
assert lr06[:4] == b"LR06" and len(lr06) == 3_636_328
pathlib.Path("bearoff6.lr06").write_bytes(lr06)
print(subprocess.check_output(["target/release/race-oracle-cli", "verify-lr06", "bearoff6.lr06"], text=True))
```

Binary layout (all numeric fields little-endian):

| Section | Encoding | Bytes |
| --- | --- | ---: |
| Header | ASCII `LR06`, `u32` revision `1`, `u32` boards `924`, `u32` arcs `69,022` | 16 |
| Boards | Six `u8` counts per board (ace-to-six order) | 5,544 |
| Scalars | `924 * 924` IEEE `float32` win probabilities (`[0]` is `0xffffffff` sentinel) | 3,415,104 |
| Row offsets | `924 * 21 + 1` `u32` offsets into child IDs | 77,620 |
| Child IDs | `69,022` sorted unique `u16` board IDs | 138,044 |
| Total | Fits under 4 MiB cap | 3,636,328 |

Maximum scalar error is below `2.981e-8`. Optional scalar lookups in WASM use `api.loadLr06(bytes)` or `await api.loadLocalLr06()` followed by `api.lr06Value(us, them)`. Every replacement clears the prior table first and rejects stale concurrent loads so a failed load never leaves an old table installed.

## Programmatic WASM Bridge (`web/wasm-bridge.mjs`)

Works in both the browser (fetching `./wasm/last_roll_wasm.wasm`) and Node.js (passing bytes directly):

```js
import { readFile } from "node:fs/promises";
import { initLastRollWasm } from "./web/wasm-bridge.mjs";

const api = await initLastRollWasm(await readFile("dist/wasm/last_roll_wasm.wasm"));
const p = api.dailyPuzzle(2026, 12, 26, 1);
const args = [p.us, p.them, ...p.dice, p.legal_actions[0]];
const raw = api.explainWitnessJson(...args);
const { card, witness } = api.explainCard(...args);
```

Boards are 6-element arrays of occupancy counts in ace-to-six order (for example `6666` is `[0, 0, 0, 0, 0, 4]`). Exported bridge methods: `version()`, `checkRules(0|1|2)`, `value(us, them)`, `legal(us, d1, d2)`, `optimal(us, them, d1, d2)`, `explainWitnessJson(us, them, d1, d2, played)`, `explainCard(us, them, d1, d2, played)`, `dailyPuzzle(year, month, day, slot=1)`, `curatedPuzzles()`, `loadLr06(bytes)`, `loadLocalLr06()`, and `lr06Value(us, them)`.

## Independent Replay and Detached Pins (`reference/replay.mjs`)

`reference/replay.mjs` is a standalone zero-dependency ES module with its own move generator and exact `BigInt` solver. Always pass raw JSON text to `replayJSON(text)` rather than a pre-parsed object so the parser can reject duplicate object keys, nonfinite literals, nonzero underflow (`1e-400`), and lossy precision mutations (`1.00000000000000001`).

```js
import { solve, replay, replayJSON, witnessPins, verifyPinnedJSON } from "./reference/replay.mjs";

const proof = solve(
  { us: [0, 0, 0, 0, 0, 4], them: [1, 0, 3, 0, 0, 0] },
  { dice: [1, 1], played_action: [0, 0, 0, 0, 4, 0] },
);
const grid = replay(proof); // 6x6 grid of unweighted differences in ordered-dice order
```

### Issuing and verifying detached `WitnessV2PinsV1`

Mathematical replay accepts either die order for a legal play. To bind the exact observed occurrence (including whitespace and die order), issue detached pins at the trusted producer and keep the pins separate from the candidate document:

```sh
cargo run --quiet --release --locked --offline -p race-oracle-cli -- explain 12 1 21 - > witness.json
node reference/pin.mjs < witness.json > witness.pins.json
```

* `raw_sha256`: lowercase hex SHA-256 of the exact UTF-8 witness text (including any trailing LF).
* `canonical_sha256`: lowercase hex SHA-256 of compact UTF-8 JSON with recursively sorted object keys and ECMAScript number formatting (array order preserved, so reversing `[2, 1]` to `[1, 2]` changes both digests).

Verify a candidate text against trusted pins:

```js
const grid = await verifyPinnedJSON(candidateText, trustedPins);
```

## Verification Suite

Run the complete verification suite:

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
node scripts/build-last-roll.mjs
node --test tests/wasm_parity.mjs
```

What each test suite covers:

* `tests/solver_parity.rs`: runs `reference/independent_solver.py` and compares exact numerators, `f64` outputs, and optimal action sets across 43,681 live pairs and 917,301 roll decisions through 4 checkers, checks all 69,022 six-checker arcs, and decodes the full export.
* `tests/evaluation_boundary.rs`: validates unsupported inputs, terminal cases, ordered-roll controls, and the two double-ace width controls (including 7-checker verification over 1,716 boards and 149,550 transitions).
* `tests/witness_explanations.rs` + `tests/replay.mjs`: streams 10,000 distinct deterministic non-forced positions (360,000 ordered outcomes) through `replayJSON` plus fabricated-claim, false-tie, illegal-reply, altered-weight, omitted-row, and direct-win negative controls.
* `tests/tablebase_and_puzzles.rs`: checks 520 lazy `ExactQuery` lookups against the full oracle, exercises all `LR06` pairs and rows, rejects corrupt exports, and walks 365 daily puzzles.
* `crates/race-oracle-cli/tests/replay.rs`: runs CLI `explain` output through precision-mutation rejection and detached `WitnessV2PinsV1` checks.
* `tests/wasm_parity.mjs` + `tests/ui_replay.mjs` + `tests/wasm_latency.mjs`: compares 112 WASM proofs against native CLI output, verifies both pins, enforces `< 1 ms` first-call and warm p95 latency on `optimal`/`explainWitnessJson`/`explainCard` (both repeated single-case and 105 varied 6-checker decisions), tests failed/overlapping `LR06` loads, audits `dist/manifest.json`, and injects corrupted cards between worker and UI in a headless DOM.

## Explicit Non-Goals

* **No doubling cube or match equity:** Cubeless money win probability only. Cube and match inputs return `UnsupportedCube` and `UnsupportedMatch`.
* **No contact positions, gammons, or backgammons:** Home-board bearoff races only (`1` to `6` checkers per side interactively; `7` offline evaluation only).
* **No checker identity tracking:** Move sequences that reach the same occupancy board collapse into one legal afterstate.
* **No remote calls or telemetry:** Zero runtime network traffic, analytics, or external fonts/scripts.
* **Separate downstream gates:** Target-device profiling, external game integration, static site deployment, and human learning studies are outside this repository's build gate.
