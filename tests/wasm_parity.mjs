import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { initLastRollWasm } from "../web/wasm-bridge.mjs";
import { replayJSON, verifyPinnedJSON, witnessPins } from "../reference/replay.mjs";
import "./ui_replay.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const file = path => readFileSync(join(root, path));
const hash = bytes => createHash("sha256").update(bytes).digest("hex");
const binary = file("dist/wasm/last_roll_wasm.wasm");
const api = await initLastRollWasm(binary);
const cliPath = join(root, "target/release/race-oracle-cli" + (process.platform === "win32" ? ".exe" : ""));
const cli = (...args) => execFileSync(cliPath, args, { encoding: "utf8" });
const counts = text => Array.from({ length: 6 }, (_, i) => [...text].filter(d => +d === i + 1).length);
const distances = board => board.map((n, i) => String(i + 1).repeat(n)).join("") || "-";
const ace = counts("1"), off = counts("-");

test("six-checker first call and warm p95 each stay below 1 ms", t => {
  const side = counts("666666"), played = counts("446666");
  const rolls = [side, side, 1, 1];
  const benchmark = join(root, "tests/wasm_latency.mjs");
  for (const name of ["optimal", "explainWitnessJson", "explainCard"]) {
    const args = name === "optimal" ? rolls : [...rolls, played];
    const output = execFileSync(process.execPath, [benchmark, name, JSON.stringify(args)]);
    const { init, first, p95, max, result } = JSON.parse(output);
    assert.deepEqual(result, api[name](...args));
    t.diagnostic(name + " ms, init " + init.toFixed(3) + ", first " + first.toFixed(3) +
      ", warm p95 " + p95.toFixed(3) + ", max " + max.toFixed(3));
    assert.ok(first < 1, name + " first call took " + first + " ms");
    assert.ok(p95 < 1, name + " warm p95 took " + p95 + " ms");
  }
});

test("changing six-checker positions across all rolls stays below 1 ms at p95", t => {
  const positions = [];
  for (const [p, q] of [
    ["123456", "234566"], ["345666", "123456"], ["122236", "111223"],
    ["556666", "455666"], ["222555", "333444"],
  ]) {
    const us = counts(p), them = counts(q);
    for (let a = 1; a <= 6; ++a) {
      for (let b = a; b <= 6; ++b) {
        positions.push([us, them, a, b, api.legal(us, a, b).at(-1)]);
      }
    }
  }
  for (const name of ["optimal", "explainWitnessJson", "explainCard"]) {
    const samples = positions.map(position => {
      const args = name === "optimal" ? position.slice(0, 4) : position;
      const before = performance.now();
      api[name](...args);
      return performance.now() - before;
    }).sort((a, b) => a - b);
    const p95 = samples[Math.ceil(samples.length * 0.95) - 1];
    t.diagnostic(name + " p95 over " + samples.length + " distinct decisions " + p95.toFixed(3) + " ms");
    assert.ok(p95 < 1, name + " varied p95 took " + p95 + " ms");
  }
});

test("the last explanation is isolated and keyed by the complete observed play", () => {
  const us = counts("56"), played = counts("35");
  const original = [us, ace, 1, 2, played];
  const raw = api.explainWitnessJson(...original);
  const first = api.explainCard(...original);
  first.card.grid[0][0] = 1;
  first.witness.counterfactual.ties.length = 0;
  const again = api.explainCard(...original);
  assert.equal(again.card.grid[0][0], 0);
  assert.deepEqual(again.witness, JSON.parse(raw));
  assert.throws(() => api.explainCard(us, ace, 1, 2, off), /IllegalPlay/);
  assert.throws(() => api.explainWitnessJson(us, ace, 0, 2, played), /InvalidDie/);
  for (const args of [
    [us, ace, 2, 1, played], [us, ace, 1, 2, counts("44")],
    [us, counts("6"), 1, 2, played], [counts("155"), ace, 1, 2, played],
  ]) {
    assert.equal(api.explainWitnessJson(...original), raw);
    const { witness } = api.explainCard(...args);
    assert.deepEqual(witness.position, { us: args[0], them: args[1] });
    assert.deepEqual(witness.observed_prefix, { dice: args.slice(2, 4), played_action: args[4] });
    const changed = api.explainWitnessJson(...args);
    assert.notEqual(changed, raw);
    assert.deepEqual(JSON.parse(changed), witness);
    replayJSON(changed);
  }
});

test("sealed WASM ABI, bounded memory, checked input pointers and exact errors", async () => {
  const { module, instance: { exports: w } } = await WebAssembly.instantiate(binary, {});
  assert.deepEqual(WebAssembly.Module.imports(module), []);
  assert.throws(() => w.memory.grow(2049 - w.memory.buffer.byteLength / 65536), RangeError);
  assert.equal(w.lr_alloc(0), 0);
  assert.equal(w.lr_alloc(4 * 1024 * 1024 + 1), 0);
  assert.equal(w.lr_prepare(), 0);
  const preparedBytes = w.memory.buffer.byteLength;
  assert.equal(w.lr_prepare(), 0);
  assert.equal(w.memory.buffer.byteLength, preparedBytes);
  const ptr = w.lr_alloc(6);
  assert.ok(ptr);
  new Uint8Array(w.memory.buffer, ptr, 6).set(ace);
  assert.equal(w.lr_legal_json(ptr, 1, 1), 0);
  assert.ok(w.lr_result_len());
  w.lr_free(ptr, 6);
  assert.notEqual(w.lr_legal_json(ptr, 1, 1), 0);
  assert.equal(w.lr_result_len(), 0);
  const error = () => new TextDecoder().decode(new Uint8Array(w.memory.buffer, w.lr_error_ptr(), w.lr_error_len()));
  assert.equal(error(), "InvalidPoint");
  assert.ok(Number.isNaN(w.lr_value(-1, 0)));
  assert.equal(error(), "InvalidPoint");
  assert.equal(w.lr_version(), 0);
  assert.equal(error(), "");
  assert.deepEqual(api.version(), { schema: "WitnessV2", reference_revision: 1, max_checkers: 6, rules: "cubeless" });
  assert.equal(api.checkRules(0).rules, "cubeless");
  assert.throws(() => api.checkRules(1), /UnsupportedCube/);
  assert.throws(() => api.checkRules(2), /UnsupportedMatch/);
  assert.throws(() => api.value(off, off), /BothEmpty/);
  assert.throws(() => api.legal(off, 1, 2), /GameOver/);
  assert.throws(() => api.value(counts("1111111"), ace), /TooManyCheckers/);
  assert.throws(() => api.legal([-1, 0, 0, 0, 0, 0], 1, 2), /InvalidPoint/);
  assert.throws(() => api.value([0, 0], ace), /InvalidPoint/);
  assert.throws(() => api.legal(ace, 0, 1), /InvalidDie/);
  assert.throws(() => api.legal(ace, 257, 1), /InvalidDie/);
  assert.throws(() => api.explainWitnessJson(ace, ace, 2, 1, ace), /IllegalPlay/);
  assert.throws(() => api.dailyPuzzle(2026, 2, 29), /InvalidDate/);
  assert.throws(() => api.dailyPuzzle(2026, 1, 1, 256), /InvalidDate/);
  assert.equal(api.value(off, ace), 1);
  assert.equal(api.value(ace, off), 0);
});

test("LR06 agrees with native values and clears stale tables after failed replacement", () => {
  const path = join(root, "dist/data/bearoff6.lr06");
  const table = readFileSync(path);
  assert.equal(table.length, 3_636_328);
  assert.ok(table.length <= 4_194_304);
  const stats = api.loadLr06(table);
  assert.deepEqual(stats, JSON.parse(cli("verify-lr06", path)));
  assert.deepEqual(stats, { bytes: table.length, boards: 924, arcs: 69022, revision: 1, sha256: hash(table) });
  for (const [p, q] of [["24", "1"], ["6666", "1333"], ["122236", "111223"], ["-", "1"]]) {
    const native = Number(cli("value", p, q));
    assert.equal(api.value(counts(p), counts(q)), native);
    assert.ok(Math.abs(api.lr06Value(counts(p), counts(q)) - native) <= 1e-6);
  }
  const plane = 16 + 924 * 6;
  for (const offset of [0, plane, plane + 4 * (924 + 2), table.length - 1]) {
    const bad = Buffer.from(table);
    bad[offset] ^= 1;
    assert.throws(() => api.loadLr06(bad), /ReferenceMismatch|InvalidProbability|InvalidDependency/);
    assert.throws(() => api.lr06Value(ace, ace), /ReferenceMismatch/);
  }
  assert.throws(() => api.loadLr06(table.subarray(1)), /ReferenceMismatch/);
  assert.throws(() => api.loadLr06(Buffer.concat([table, Buffer.of(0)])), /ReferenceMismatch/);
  assert.deepEqual(api.loadLr06(table), stats);
  const opponent = counts("111223");
  assert.equal(api.lr06Value(opponent, counts("12222")), api.lr06Value(opponent, counts("12223")));
  assert.deepEqual(api.optimal(counts("122236"), opponent, 3, 4), [counts("12222")]);
});

test("LR06 replacement clears before fetch, HTTP status or body failure", async t => {
  const table = file("dist/data/bearoff6.lr06");
  const value = () => api.lr06Value(counts("24"), ace);
  const unavailable = () => assert.throws(value, /ReferenceMismatch/);
  let respond;
  t.mock.method(globalThis, "fetch", async () => {
    unavailable();
    return respond();
  });
  for (const [response, error] of [
    [() => new Response(null, { status: 404 }), /Missing local asset/],
    [() => Promise.reject(Error("fetch failed")), /fetch failed/],
    [() => ({ ok: true, arrayBuffer: async () => { throw Error("body failed"); } }), /body failed/],
  ]) {
    api.loadLr06(table);
    assert.equal(value(), Math.fround(23 / 36));
    respond = response;
    const pending = api.loadLocalLr06();
    unavailable();
    await assert.rejects(pending, error);
    unavailable();
    assert.equal(api.value(counts("24"), ace), 23 / 36);
  }
  respond = () => new Response(table);
  await api.loadLocalLr06();
  assert.equal(value(), Math.fround(23 / 36));
  const detached = new ArrayBuffer(8);
  detached.transfer();
  assert.throws(() => api.loadLr06(detached), TypeError);
  unavailable();
});

test("superseded transfers cannot resurrect or clear another LR06 replacement", async t => {
  const table = file("dist/data/bearoff6.lr06");
  const value = () => api.lr06Value(counts("24"), ace);
  let body;
  t.mock.method(globalThis, "fetch", async () => ({ ok: true, arrayBuffer: () => body.promise }));
  for (const newerValid of [false, true]) {
    api.loadLr06(table);
    body = Promise.withResolvers();
    const older = api.loadLocalLr06();
    assert.throws(value, /ReferenceMismatch/);
    if (newerValid) api.loadLr06(table);
    else assert.throws(() => api.loadLr06(table.subarray(1)), /ReferenceMismatch/);
    body.resolve(newerValid ? new ArrayBuffer(1) : table);
    await assert.rejects(older, /Superseded LR06/);
    if (newerValid) assert.equal(value(), Math.fround(23 / 36));
    else assert.throws(value, /ReferenceMismatch/);
  }
});

function cases() {
  const result = new Map();
  function add(us, them, dice, played) {
    const legal = api.legal(us, ...dice);
    result.set([distances(us), distances(them), dice.join("")].join("/"),
      [us, them, dice, played ?? legal.at(-1)]);
  }
  for (const [p, q, dice, played] of [
    ["6666", "1333", [1, 1], "5555"], ["122236", "111223", [3, 4], "12223"],
    ["12", "1", [2, 1], "-"], ["56", "1", [1, 2], "35"],
    ["1", "1", [6, 5], "-"], ["666666", "666666", [1, 1], "446666"],
  ]) add(counts(p), counts(q), dice, counts(played));
  for (const [p, wins] of [["15", 23], ["23", 25], ["24", 23], ["25", 19]]) {
    const us = counts(p);
    assert.ok(Math.abs(api.value(us, ace) - wins / 36) < 1e-15);
    add(us, ace, [...p].map(Number));
  }
  for (let day = 1; day <= 30; ++day) {
    const p = api.dailyPuzzle(2026, 12, day);
    assert.equal(p.puzzle_id, "daily-2026-12-" + String(day).padStart(2, "0") + "-1");
    assert.deepEqual(p.legal_actions, api.legal(p.us, ...p.dice));
    assert.ok(p.legal_actions.length > 1);
    add(p.us, p.them, p.dice);
  }
  assert.equal(result.size, 40);
  // Enumerate distinct positions. Include all checker counts and both dice orders.
  for (let i = 0; result.size < 112 && i < 200; ++i) {
    const n = i % 6 + 1;
    const side = (seed, length) => counts(Array.from({ length }, (_, j) =>
      String((Math.floor(seed / 6 ** j) % 6) + 1)).join(""));
    add(side(i * 71 + 9, n), side(i * 23 + 1, 1 + (i % 5)), [1 + Math.floor(i / 6) % 6, n]);
  }
  assert.equal(result.size, 112);
  return [...result.values()];
}

test("112 native CLI and WASM witnesses match byte for byte, replay and pass both pins", async t => {
  const positions = cases();
  let tied = 0, maxResidual = 0;
  for (const [us, them, dice, played] of positions) {
    const args = [us, them, ...dice, played];
    const raw = api.explainWitnessJson(...args);
    const native = cli("explain", distances(us), distances(them), dice.join(""), distances(played));
    assert.equal(native.at(-1), "\n");
    const original = native.slice(0, -1);
    assert.equal(raw, original);
    const grid = replayJSON(raw);
    const pins = await witnessPins(raw);
    assert.equal(pins.schema_version, "WitnessV2PinsV1");
    assert.equal(pins.raw_sha256, hash(original));
    assert.deepEqual(pins, await witnessPins(original));
    assert.deepEqual(grid, await verifyPinnedJSON(raw, pins));
    const { card, witness } = api.explainCard(...args);
    assert.deepEqual(witness, JSON.parse(raw));
    assert.equal(card.proof_class, "SOLVER_EXACT");
    assert.ok(card.reconciliation_residual <= 1e-6);
    maxResidual = Math.max(maxResidual, card.reconciliation_residual);
    for (const [i, delta] of grid.flat().entries()) {
      assert.ok(Math.abs(card.grid.flat()[i] - delta) <= 8 * Number.EPSILON * Math.abs(delta));
    }
    const best = api.optimal(us, them, ...dice);
    assert.deepEqual(best, witness.counterfactual.ties);
    if (best.length > 1 && best.some(b => distances(b) === distances(played))) {
      ++tied;
      assert.equal(witness.total_difference, 0);
      assert.deepEqual(witness.counterfactual.preferred_action, played);
    }
  }
  assert.ok(tied > 0);
  t.diagnostic(positions.length + " witnesses, " + tied + " tied optimal plays, max residual " + maxResidual);
});

test("landmarks and CLI daily selection agree, detached pins preserve the LF boundary", async () => {
  const puzzles = api.curatedPuzzles();
  assert.ok(puzzles.length >= 10);
  assert.deepEqual(puzzles.slice(0, 3).map(p => p.puzzle_id), ["four-sixes-11", "f32-tie-34", "last-roll-24-vs-1"]);
  for (const p of puzzles) assert.deepEqual(p.legal_actions, api.legal(p.us, ...p.dice));
  assert.deepEqual(api.dailyPuzzle(2026, 12, 26, 1), JSON.parse(cli("daily", "2026-12-26")));
  const golden = api.explainWitnessJson(counts("12"), ace, 2, 1, off);
  assert.equal(hash(golden), "6b34a4c26b877b8eb9bd5f58b98c85ae7edba2462ac82fb5126ca553293a7d03");
  const pins = await witnessPins(golden);
  const withLF = golden + "\n";
  assert.equal((await witnessPins(withLF)).canonical_sha256, pins.canonical_sha256);
  await assert.rejects(verifyPinnedJSON(withLF, pins), /raw_sha256/);
});

test("strict CSP, zero egress and copy audit, all distribution bytes pinned", () => {
  const csp = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:; connect-src 'self'; font-src 'self'; object-src 'none'; form-action 'none'; base-uri 'none'";
  const index = file("web/index.html").toString();
  assert.ok(index.includes('<meta http-equiv="Content-Security-Policy" content="' + csp + '">'));
  assert.doesNotMatch(index, /\.\s*<\/h[123]>/i);
  for (const puzzle of api.curatedPuzzles()) assert.doesNotMatch(puzzle.title, /[.]\s*$/);
  const entries = dir => readdirSync(join(root, dir), { recursive: true, withFileTypes: true })
    .filter(item => item.isFile()).map(item => join(item.parentPath, item.name)
      .slice(join(root, dir).length + 1).replaceAll("\\", "/")).sort();
  for (const name of entries("web")) {
    const data = file("web/" + name);
    assert.doesNotMatch(data.toString(), /https?:|\/\/|\u2014|\b(?:XMLHttpRequest|WebSocket|sendBeacon|EventSource|solve)\b/i, name);
    assert.deepEqual(file("dist/" + name), data);
  }
  const manifest = JSON.parse(file("dist/manifest.json"));
  assert.deepEqual(entries("dist"), [...Object.keys(manifest.files), "manifest.json"].sort());
  for (const [name, stats] of Object.entries(manifest.files)) {
    const data = file("dist/" + name);
    assert.deepEqual(stats, { bytes: data.length, sha256: hash(data) });
  }
  assert.deepEqual(file("dist/reference/replay.mjs"), file("reference/replay.mjs"));
});
