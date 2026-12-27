// Exercise the browser implementation in an offline JavaScript runtime.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { solve, replay, replayJSON, witnessPins, verifyPinnedJSON } from "../reference/replay.mjs";

function rejects_lossy_witness_numbers(raw) {
  const grid = replayJSON(raw);
  assert.deepEqual(replayJSON(raw.replace('"weight":1', '"weight":10e-1')), grid);
  for (const [source, mutation] of [
    ['"dice":[2, 1]', '"dice":[2,1.00000000000000001]'],
    ['"played_action":[0', '"played_action":[-1e-400'],
    ['"weight":1', '"weight":1.00000000000000001'],
    ['"total_difference":0', '"total_difference":1e-400'],
    ['"dice":[2, 1]', '"dice":[2,0.99999999999999999]'],
    ['"weight":1', '"weight":1.0000000000000001'],
    ['"reference_revision":1', '"reference_revision":1.000000000000000001'],
  ]) {
    const changed = raw.replace(source, mutation);
    assert.notEqual(changed, raw);
    assert.throws(() => replayJSON(changed), /precision/, mutation);
  }
  for (const [source, mutation, reason] of [
    ['"total_difference":0', '"total_difference":1e-12', /total_difference/],
    ['"total_difference":0', '"total_difference":1e400', /Nonfinite/],
    ['"dice":[2, 1]', '"dice":[2,1.01]', /Illegal observed play/],
    ['"weight":1', '"weight":2', /weight/],
    ['"total_difference":0', '"total_difference":1,"total_difference":0', /Duplicate/],
    ['"cubeless"', '"match"', /cubeless/],
  ]) {
    const changed = raw.replace(source, mutation);
    assert.notEqual(changed, raw);
    assert.throws(() => replayJSON(changed), reason, mutation);
  }
}

async function checks_detached_witness_pins(raw) {
  const grid = replayJSON(raw);
  const compact = JSON.stringify(JSON.parse(raw));
  const reversed = raw.replace('"dice":[2, 1]', '"dice":[1, 2]');
  assert.notEqual(compact, raw);
  assert.notEqual(reversed, raw);
  // Both documents are still mathematically valid.
  assert.deepEqual(replayJSON(compact), grid);
  assert.deepEqual(replayJSON(reversed), grid);

  // Compute the expected pins independently from the original CLI bytes.
  const sha256 = text => createHash("sha256").update(text).digest("hex");
  const keys = new Set();
  const original = JSON.parse(raw, (key, value) => { keys.add(key); return value; });
  const expected = {
    schema_version: "WitnessV2PinsV1",
    raw_sha256: sha256(raw),
    canonical_sha256: sha256(JSON.stringify(original, [...keys].sort())),
  };
  const pin = fileURLToPath(new URL("../reference/pin.mjs", import.meta.url));
  const issued = JSON.parse(execFileSync(process.execPath, [pin], { input: raw, encoding: "utf8" }));
  assert.deepEqual(issued, expected);
  assert.deepEqual(await verifyPinnedJSON(raw, expected), grid);
  await assert.rejects(verifyPinnedJSON(raw));
  await assert.rejects(verifyPinnedJSON(raw, { raw_sha256: expected.raw_sha256 }));
  await assert.rejects(verifyPinnedJSON(raw, { canonical_sha256: expected.canonical_sha256 }));
  await assert.rejects(verifyPinnedJSON(raw, { ...expected, schema_version: "unknown" }));
  await assert.rejects(verifyPinnedJSON(raw.trimEnd(), expected), /raw_sha256/);
  await assert.rejects(witnessPins(raw.replace('"total_difference":0', '"total_difference":1e-400')),
                       /precision/);
  const normalized = await witnessPins(compact);
  assert.notEqual(normalized.raw_sha256, expected.raw_sha256);
  assert.equal(normalized.canonical_sha256, expected.canonical_sha256);
  await assert.rejects(verifyPinnedJSON(compact, expected), /raw_sha256/);
  const reordered = JSON.stringify(Object.fromEntries(Object.entries(original).reverse()));
  assert.equal((await witnessPins(reordered)).canonical_sha256, expected.canonical_sha256);
  const changed = await witnessPins(reversed);
  assert.notEqual(changed.raw_sha256, expected.raw_sha256);
  assert.notEqual(changed.canonical_sha256, expected.canonical_sha256);
  await assert.rejects(verifyPinnedJSON(reversed, expected), /raw_sha256/);
  // Supply a matching raw digest to isolate the canonical check.
  await assert.rejects(verifyPinnedJSON(reversed, { ...expected, raw_sha256: sha256(reversed) }),
                       /canonical_sha256/);
}

if (process.argv[2]) {
  const raw = execFileSync(process.argv[3], ["explain", "12", "1", "21", "-"], { encoding: "utf8" });
  const cases = { precision: rejects_lossy_witness_numbers, identity: checks_detached_witness_pins };
  await cases[process.argv[2]](raw);
} else {
  await verifyStream();
}

async function verifyStream() {
  const ace = [1, 0, 0, 0, 0, 0];
  const root = { us: [0, 0, 0, 0, 0, 4], them: [1, 0, 3, 0, 0, 0] };
  const prefix = { dice: [1, 1], played_action: [0, 0, 0, 0, 4, 0] };
  const example = solve(root, prefix);
  assert.deepEqual(example.counterfactual.preferred_action, [0, 0, 0, 2, 0, 2]);
  assert.ok(Math.abs(example.total_difference - 11579 / 3359232) < 1e-15);
  replay(example);
  const json = JSON.stringify(example);
  assert.deepEqual(replayJSON(json), replay(example));
  const extraDigit = json.replace(String(example.total_difference), example.total_difference + "1");
  assert.equal(JSON.parse(extraDigit).total_difference, example.total_difference);
  assert.throws(() => replayJSON(extraDigit), /precision/);
  assert.throws(() => replayJSON(json.replace('{"us":', '{"us":[],"us":')));
  assert.throws(() => replayJSON(""));
  const tied = solve(root, { ...prefix, played_action: example.counterfactual.preferred_action });
  assert.equal(tied.total_difference, 0);
  assert.throws(() => replay({ ...tied, total_difference: 5e-13 }));
  tied.hypothetical_suffix[0].contribution = -5e-13;
  assert.throws(() => replay(tied));
  const win = solve({ us: [1, 1, 0, 0, 0, 0], them: ace }, { dice: [2, 1], played_action: ace });
  assert.ok(replay(win).flat().every(delta => delta === 1));
  assert.throws(() => solve({ us: [], them: ace }, prefix));
  assert.throws(() => solve(root, { ...prefix, dice: [0, 1] }));
  assert.throws(() => solve(root, { ...prefix, played_action: ace }));
  for (const mutate of [
    p => { delete p.observed_prefix; },
    p => { p.rule_context = "cube"; },
    p => { p.reference_revision++; },
    p => { p.hypothetical_suffix.pop(); },
    p => { p.hypothetical_suffix[1].weight = 1; },
    p => { p.hypothetical_suffix[0].played.chosen_reply = null; },
    p => { p.hypothetical_suffix[0].preferred.utility = NaN; },
    p => { p.counterfactual.ties = []; },
    p => { p.verified_motifs.push("forced_hit"); },
    p => { p.omissions.push("lost row"); },
    p => { p.total_difference = 0; },
    p => { p.unverified = true; },
  ]) {
    const bad = structuredClone(example);
    mutate(bad);
    assert.throws(() => replay(bad));
  }

  const positions = new Set();
  let maxResidual = 0;
  for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
    const ordered = replayJSON(line).flat();
    const proof = JSON.parse(line);
    const key = JSON.stringify(proof.position);
    assert.ok(!positions.has(key));
    positions.add(key);
    assert.equal(ordered.length, 36);
    const total = ordered.reduce((s, x) => s + x, 0) / 36;
    maxResidual = Math.max(maxResidual, Math.abs(total - proof.total_difference));
  }
  assert.equal(positions.size, 10000);
  assert.ok(maxResidual <= 1e-6);
  console.log("Offline BigInt verifier checked 360000 ordered roll outcomes, max residual", maxResidual);
}
