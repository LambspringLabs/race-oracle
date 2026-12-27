// Standalone cubeless solver. The memo tables are bounded by the 924 home boards.
// Each nonfinal turn removes at least three pips plus checkers combined.
// With at most 42 per side, the common 33-ply denominator has room to spare.
const ONE = 36n ** 33n;
const sides = new Map();
const rolls = [];
for (let a = 1; a <= 6; ++a) {
  for (let b = a; b <= 6; ++b) {
    rolls.push({ dice: [a, b], weight: a === b ? 1 : 2, id: rolls.length });
  }
}

function intern(counts) {
  const key = counts.join("");
  if (!sides.has(key)) {
    const pips = counts.reduce((s, n, i) => s + n * (i + 1), 0);
    sides.set(key, { counts, key, pips, id: sides.size, turns: [], values: [] });
  }
  return sides.get(key);
}

function board(raw, allowEmpty = false) {
  if (!Array.isArray(raw) || raw.length !== 6) throw new Error("Expected six points");
  const counts = [...raw];
  if (counts.some(n => !Number.isInteger(n) || n < 0 || n > 6) ||
      counts.reduce((a, b) => a + b) > 6 || (!allowEmpty && !counts.some(Boolean))) {
    throw new Error("Invalid checker count");
  }
  return intern(counts);
}

// Each nonempty home board can use any die. Drop early finishes whenever
// another path can use more dice. With only one die usable, prefer the higher.
function play(side, dice) {
  let frontier = new Set([side]);
  for (const [used, die] of dice.entries()) {
    const next = new Set();
    for (const { counts } of frontier) {
      let far = 5;
      while (far >= 0 && !counts[far]) --far;
      for (let i = far; i >= 0 && (i === far || i + 1 >= die); --i) {
        if (!counts[i]) continue;
        const moved = counts.slice();
        --moved[i];
        if (i >= die) ++moved[i - die];
        next.add(intern(moved));
      }
    }
    if (!next.size) return { frontier, used };
    frontier = next;
  }
  return { frontier, used: dice.length };
}

function legal(side, { dice: [a, b], id }) {
  if (side.turns[id]) return side.turns[id];
  let best = play(side, a === b ? [a, a, a, a] : [b, a]);
  if (a !== b) {
    const other = play(side, [a, b]);
    if (other.used > best.used) best = other;
    else if (other.used === 2) {
      for (const s of other.frontier) best.frontier.add(s);
    }
  }
  // Keys are six single digits. Compare counts in descending order at equal pips.
  const actions = [...best.frontier].sort((x, y) => x.pips - y.pips || y.key - x.key);
  side.turns[id] = actions;
  return actions;
}

function divide36(n) {
  if (n % 36n !== 0n) throw new Error("Insufficient precision");
  return n / 36n;
}

// Every legal turn strictly decreases total pips. Minimize the opponent's
// continuation, keeping the arithmetic integral through the last comparison.
function value(us, them) {
  if (!us.pips) return ONE;
  if (!them.pips) return 0n;
  if (us.values[them.id] !== undefined) return us.values[them.id];
  let sum = 0n;
  for (const roll of rolls) {
    let minimum = ONE;
    for (const action of legal(us, roll)) {
      const v = value(them, action);
      if (v < minimum) minimum = v;
    }
    sum += minimum * BigInt(roll.weight);
  }
  const result = ONE - divide36(sum);
  us.values[them.id] = result;
  return result;
}

function optimal(actions, opponent) {
  const scores = actions.map(a => value(opponent, a));
  const best = scores.reduce((x, y) => x < y ? x : y);
  return actions.filter((_, i) => scores[i] === best);
}

const counts = side => side.counts;

function reply(us, them, roll) {
  const actions = us.pips ? legal(them, roll) : [];
  const ties = actions.length ? optimal(actions, us) : [];
  const after = ties[0] ?? them;
  return {
    legal_actions: actions.map(counts),
    ties: ties.map(counts),
    chosen_reply: ties[0]?.counts ?? null,
    afterstate: { us: us.counts, them: after.counts },
    terminal: !us.pips ? "win" : !after.pips ? "loss" : "ongoing",
    utility: value(us, after),
  };
}

const probability = n => Number(n) / Number(ONE);

// Only scaled utilities and differences allow rounding. All other values,
// object keys and array ordering must match the reconstructed proof exactly.
function verify(actual, expected, path = "proof") {
  if (typeof expected === "bigint") {
    const lower = path.endsWith(".contribution") ? -1 : 0;
    const value = probability(expected);
    // Allow only conversion noise. Exact zero cannot become a small gain.
    const tolerance = expected === ONE ? 0 : 8 * Number.EPSILON * Math.abs(value);
    if (Number.isFinite(actual) && actual >= lower && actual <= 1 &&
        Math.abs(actual - value) <= tolerance) return;
  } else if (actual === expected) {
    return;
  } else if (expected && actual && typeof expected === "object" && typeof actual === "object" &&
             Array.isArray(expected) === Array.isArray(actual)) {
    const keys = Object.keys(expected);
    if (keys.length === Object.keys(actual).length && expected.length === actual.length &&
        keys.every(k => Object.hasOwn(actual, k))) {
      for (const k of keys) verify(actual[k], expected[k], path + "." + k);
      return;
    }
  }
  throw new Error("Invalid WitnessV2 at " + path);
}

function build(position, observed) {
  const us = board(position.us);
  const them = board(position.them);
  const played = board(observed.played_action, true);
  const [a, b] = observed.dice;
  const root = { us: us.counts, them: them.counts };
  const prefix = { dice: [a, b], played_action: played.counts };
  verify(position, root, "position");
  verify(observed, prefix, "observed_prefix");
  const roll = rolls.find(({ dice: [x, y] }) => (a === x && b === y) || (b === x && a === y));
  if (!roll || !legal(us, roll).includes(played)) throw new Error("Illegal observed play");
  const ties = optimal(legal(us, roll), them);
  const preferred = ties.includes(played) ? played : ties[0];
  const grid = Array.from({ length: 6 }, () => Array(6));
  const suffix = rolls.map(r => {
    const p = reply(played, them, r);
    const q = reply(preferred, them, r);
    const delta = q.utility - p.utility;
    const [i, j] = r.dice.map(d => d - 1);
    grid[i][j] = grid[j][i] = probability(delta);
    return { dice: r.dice, weight: r.weight, played: p, preferred: q,
             contribution: divide36(delta * BigInt(r.weight)) };
  });
  const p = ONE - value(them, played);
  const q = ONE - value(them, preferred);
  if (suffix.reduce((s, r) => s + r.contribution, 0n) !== q - p) {
    throw new Error("Unreconciled utilities");
  }
  const proof = {
    schema_version: "WitnessV2", reference_kind: "SOLVER_EXACT", reference_revision: 1,
    rule_context: "cubeless", decision_kind: "checker_play", outcome_units: "win_probability",
    position: root, observed_prefix: prefix,
    counterfactual: { preferred_action: preferred.counts, ties: ties.map(counts) },
    independent_expected: { played: p, preferred: q },
    total_difference: q - p, hypothetical_suffix: suffix,
    verified_motifs: [], rejected_motifs: [], counterexamples: [], omissions: [],
    template_id: "roll_delta_v1",
  };
  return { proof, grid };
}

/** Solve a cubeless checker play offline and return a detached JSON proof. */
export function solve(position, observed_prefix) {
  const { proof } = build(position, observed_prefix);
  return JSON.parse(JSON.stringify(proof, (_, v) => typeof v === "bigint" ? probability(v) : v));
}

/** Check a parsed WitnessV2 and return unweighted utility deltas by ordered dice. */
export function replay(proof) {
  if (proof.rule_context !== "cubeless") throw new Error("Only cubeless play is supported");
  const { proof: expected, grid } = build(proof.position, proof.observed_prefix);
  verify(proof, expected);
  return grid;
}

// Compare decimal significands before JSON.parse discards the source tokens.
// For the same finite nonzero Number, equal significands imply equal scale.
// Zero has no significant digits, so a nonzero underflow can never match.
function significand(token) {
  const digits = token.split(/[eE]/, 1)[0].replace(/[-.]/g, "");
  // Anchor each run so long zero-padded decimals take linear time.
  return digits.replace(/^0+|([1-9])0+$/g, "$1");
}

function checkNumbers(text) {
  // Consume strings as whole tokens, including escaped quotes and digits.
  const tokens = /"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g;
  for (const token of text.match(tokens) ?? []) {
    if (token[0] === '"' || token.length === 1) continue;
    const value = Number(token);
    if (!Number.isFinite(value)) throw new Error("Nonfinite JSON number");
    const shortest = String(value);
    if (token === shortest) continue;
    const digits = significand(token);
    const expected = significand(shortest);
    if (digits === expected) continue;
    // Rust Display breaks decimal halfway ties away from zero, JS to even.
    // Allow that spelling only at the same shortest precision, never on integers.
    if (!Number.isInteger(value) && digits.length === expected.length &&
        digits === significand(value.toPrecision(expected.length))) continue;
    throw new Error("Unsupported JSON number precision");
  }
}

function checkJSON(text) {
  if (typeof text !== "string") throw new TypeError("Expected JSON text");
  checkNumbers(text);
  const proof = JSON.parse(text);
  const grid = replay(proof);
  // Every validated string is a fixed token without a colon. Each raw member
  // adds at least one colon, including members discarded by JSON.parse.
  const separators = s => s.split(":").length;
  if (separators(text) !== separators(JSON.stringify(proof))) {
    throw new Error("Duplicate JSON field");
  }
  return { proof, grid };
}

/** Validate a raw document, including numeric precision and duplicate fields. */
export function replayJSON(text) {
  return checkJSON(text).grid;
}

async function sha256(text) {
  const bytes = new TextEncoder().encode(text);
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2, "0")).join("");
}

async function pinsFor(text, proof) {
  // Hash the checked input, including its actual displayed utilities. Only
  // object keys sort. Every array, especially the observed dice, stays ordered.
  const canonical = JSON.stringify(proof, (_, value) => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return value;
    return Object.fromEntries(Object.keys(value).sort().map(k => [k, value[k]]));
  });
  return {
    schema_version: "WitnessV2PinsV1",
    raw_sha256: await sha256(text),
    canonical_sha256: await sha256(canonical),
  };
}

/** Issue a detached record from a trusted original, including any final LF. */
export async function witnessPins(text) {
  return pinsFor(text, checkJSON(text).proof);
}

/** Require both independently retained pins in addition to mathematical replay. */
export async function verifyPinnedJSON(text, expected) {
  const { proof, grid } = checkJSON(text);
  verify(expected, await pinsFor(text, proof), "pins");
  return grid;
}
