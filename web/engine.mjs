import { initLastRollWasm } from "./wasm-bridge.mjs";
import { replayJSON, verifyPinnedJSON, witnessPins } from "./reference/replay.mjs";

let engine;

function requireCrypto() {
  if (!globalThis.crypto?.subtle) {
    throw Error("Web Crypto is unavailable. Open Last Roll on localhost or HTTPS to check file identity.");
  }
}

function checkCard(card, witness, grid) {
  if (!Array.isArray(card.grid) || card.grid.length !== 6 || !grid.every((row, i) =>
    Array.isArray(card.grid[i]) && card.grid[i].length === 6 && row.every((delta, j) => {
      const cell = card.grid[i][j];
      return Number.isFinite(cell) && Math.abs(cell - delta) <= 8 * Number.EPSILON * Math.abs(delta);
    }))) {
    throw Error("The ordered roll grid failed independent replay.");
  }
  const rows = witness.hypothetical_suffix;
  const sum = rows.reduce((total, row) => total + row.contribution, 0);
  const cells = grid.flat();
  const count = (side, outcome) => rows.reduce((n, row) =>
    n + (row[side].terminal === outcome ? row.weight : 0), 0);
  const expected = {
    proof_class: witness.reference_kind,
    reconciliation_residual: Math.abs(sum - witness.total_difference),
    rolls_better_for_preferred: cells.filter(delta => delta > 0).length,
    rolls_better_for_played: cells.filter(delta => delta < 0).length,
    rolls_tied: cells.filter(delta => delta === 0).length,
    immediate_wins_played: count("played", "win"),
    immediate_wins_preferred: count("preferred", "win"),
    opponent_immediate_wins_played: count("played", "loss"),
    opponent_immediate_wins_preferred: count("preferred", "loss"),
  };
  const swings = rows.map(({ dice, contribution }, index) => ({ index, dice, contribution }))
    .filter(row => row.contribution !== 0)
    .sort((a, b) => Math.abs(b.contribution) - Math.abs(a.contribution))
    .slice(0, 3);
  if (expected.reconciliation_residual > 1e-6 ||
      Object.entries(expected).some(([key, value]) => card[key] !== value) ||
      Object.keys(card).length !== Object.keys(expected).length + 2 ||
      JSON.stringify(card.top_swings) !== JSON.stringify(swings)) {
    throw Error("The roll summary failed independent replay.");
  }
  return sum;
}

async function execute({ task, args }) {
  if (task === "verifyFiles") {
    requireCrypto();
    const [raw, pinText] = args;
    const pins = JSON.parse(pinText);
    if (pinText.split(":").length !== 4) throw Error("Expected one detached record with three fields.");
    await verifyPinnedJSON(raw, pins);
    return true;
  }
  if (task === "verify") {
    const [raw, card, originalPins, decision] = args;
    if (originalPins) requireCrypto();
    const pins = originalPins ?? (globalThis.crypto?.subtle ? await witnessPins(raw) : null);
    const grid = pins ? await verifyPinnedJSON(raw, pins) : replayJSON(raw);
    const witness = JSON.parse(raw);
    const { position: { us, them }, observed_prefix: { dice, played_action } } = witness;
    if (JSON.stringify([us, them, ...dice, played_action]) !== JSON.stringify(decision)) {
      throw Error("The witness belongs to another play.");
    }
    return { pins, witness, sum: checkCard(card, witness, grid) };
  }

  const api = await (engine ??= initLastRollWasm());
  switch (task) {
    case "daily":
      return api.dailyPuzzle(...args);
    case "landmarks":
      return api.curatedPuzzles();
    case "sandbox": {
      const [us, them, d1, d2] = args;
      api.checkRules(0);
      return {
        us, them, dice: [d1, d2], title: "Set up a race",
        legal_actions: api.legal(us, d1, d2),
      };
    }
    case "value":
      return api.value(...args);
    case "rules":
      api.checkRules(...args);
      if (args[0] !== 0) throw Error("Only cubeless play is supported.");
      return true;
    case "play": {
      const { card, witness } = api.explainCard(...args);
      const raw = api.explainWitnessJson(...args);
      if (JSON.stringify(JSON.parse(raw)) !== JSON.stringify(witness)) {
        throw Error("The explanation does not match the original witness.");
      }
      return { raw, card };
    }
    default:
      throw Error("Unknown solver request.");
  }
}

self.onmessage = async ({ data }) => {
  try {
    self.postMessage({ id: data.id, result: await execute(data) });
  } catch (error) {
    self.postMessage({ id: data.id, error: error.message });
  }
};
