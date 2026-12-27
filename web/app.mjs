import {
  checkers, choiceButton, count, distances, element, renderBoard,
} from "./board-view.mjs";

const byId = id => document.getElementById(id);
const engine = new Worker(new URL("./engine.mjs", import.meta.url), { type: "module" });
const pending = new Map();
let serial = 0;
let unavailable = false;

function request(task, ...args) {
  return new Promise((resolve, reject) => {
    if (unavailable) throw Error("The solver could not start. Check the installation and reload.");
    const id = ++serial;
    pending.set(id, { resolve, reject });
    engine.postMessage({ id, task, args });
  });
}
engine.onmessage = ({ data }) => {
  const { resolve, reject } = pending.get(data.id);
  pending.delete(data.id);
  if (data.error) reject(Error(data.error));
  else resolve(data.result);
};
engine.onerror = () => {
  unavailable = true;
  for (const { reject } of pending.values()) reject(Error("The solver stopped. Reload to try again."));
  pending.clear();
};

let mode, puzzle, choice, inspected, result, landmarks;
let revision = 0;
let prepared = false;
const modes = ["daily", "landmarks", "sandbox"];
const rules = ["cubeless", "cube", "match"];
const percent = value => {
  const n = 100 * value;
  return (n !== 0 && Math.abs(n) < 0.001 ? n.toExponential(3) : n.toFixed(3)) + "%";
};
const code = board => element("code", "", distances(board));
const signed = number => number > 0 ? "+" + number : String(number);

function report(node, message, failed = false) {
  node.textContent = message;
  node.classList.toggle("error", failed);
}

function press(ids, current) {
  for (const id of ids) byId(id).setAttribute("aria-pressed", String(id === current));
}

function withdrawResult() {
  result = null;
  byId("explorer").hidden = byId("result").hidden = true;
  byId("decision").hidden = byId("decision").inert = false;
  byId("download-witness").disabled = byId("download-pins").disabled = byId("verify").disabled = true;
  for (const id of ["verdict", "comparison", "optimal-heading", "optimal", "lesson", "grid",
    "legend", "swings", "detail", "arithmetic", "proof-label", "verified"]) {
    byId(id).replaceChildren();
  }
}

function invalidate() {
  ++revision;
  prepared = false;
  choice = inspected = null;
  withdrawResult();
  byId("race").hidden = true;
  byId("reset").disabled = byId("lock").disabled = true;
  byId("invalid").textContent = byId("notice").textContent = "";
}

function inspect(side, i, button) {
  const prior = inspected?.button;
  prior?.setAttribute("aria-pressed", "false");
  inspected = prior === button ? null : { side, i, button };
  button.setAttribute("aria-pressed", String(!!inspected));
  updateInspector();
}

function updateInspector() {
  const editable = mode === "sandbox" && !choice;
  byId("edit-point").hidden = !editable || !inspected;
  const note = byId("point-note");
  if (!inspected) {
    note.textContent = choice
      ? (result ? "Board after your play" : "Preview of your play · " + distances(choice))
      : editable ? "Tap a point to add or remove a checker." : "Tap a point to inspect the stack.";
    return;
  }
  const { side, i } = inspected;
  const board = side === "us" ? choice ?? puzzle.us : puzzle.them;
  const n = board[i];
  const who = side === "us" ? "You" : "Opponent";
  note.textContent = [who, "Point " + (i + 1), checkers(n)].join(" · ");
  byId("remove").disabled = n === 0 || count(board) === 1;
  byId("add").disabled = count(board) >= 6;
}

function preview(board = null, button = null) {
  inspected = null;
  choice = board;
  for (const option of byId("choices").children) {
    option.setAttribute("aria-pressed", String(option === button));
  }
  byId("reset").disabled = !choice;
  byId("lock").disabled = !choice || !prepared;
  renderBoard(byId("board"), puzzle, choice, inspect);
  updateInspector();
}

function show(next, subtitle) {
  invalidate();
  const at = revision;
  puzzle = next;
  const plays = puzzle.legal_actions;
  byId("mode").textContent = subtitle;
  byId("title").textContent = puzzle.title.replace(/[.]+$/, "");
  byId("count").textContent = plays.length + (plays.length === 1 ? " legal play" : " legal plays");
  byId("difficulty").textContent = puzzle.difficulty ?? "";
  byId("choices").replaceChildren(...plays.map(board => choiceButton(board, puzzle.us, preview)));
  byId("choices").scrollTop = 0;
  preview();
  byId("game").hidden = byId("race").hidden = false;
  byId("lock").textContent = "Preparing plays…";
  request("value", next.us, next.them).then(value => {
    if (at !== revision) return;
    prepared = true;
    byId("lock").disabled = !choice;
    byId("lock").textContent = "Lock in play";
    if (mode === "sandbox") byId("difficulty").textContent = percent(value) + " pre-roll";
  }).catch(error => {
    if (at !== revision) return;
    byId("lock").textContent = "Solver unavailable";
    report(byId("notice"), error.message, true);
  });
}

async function enter(nextMode) {
  invalidate();
  const at = revision;
  mode = nextMode;
  press(modes, mode);
  press(rules, "cubeless");
  byId("selector").hidden = mode !== "landmarks";
  byId("editor").hidden = byId("rules").hidden = mode !== "sandbox";
  if (mode === "sandbox") {
    const seed = puzzle ?? { us: [0, 0, 0, 0, 0, 4], them: [1, 0, 3, 0, 0, 0], dice: [1, 1] };
    return setPosition(seed.us, seed.them, seed.dice);
  }
  byId("game").hidden = true;
  report(byId("notice"), "Loading the race…");
  try {
    if (mode === "daily") {
      const today = new Date();
      const daily = await request("daily", today.getUTCFullYear(), today.getUTCMonth() + 1, today.getUTCDate(), 1);
      if (at !== revision) return;
      const date = today.toLocaleDateString("en-US", {
        month: "short", day: "numeric", year: "numeric", timeZone: "UTC",
      });
      show(daily, "Daily puzzle · " + date + " UTC");
    } else {
      if (!landmarks) {
        const list = await request("landmarks");
        if (at !== revision) return;
        landmarks = list;
        byId("landmark").replaceChildren(...list.map(p => new Option(p.title, p.puzzle_id)));
      }
      selectLandmark();
    }
  } catch (error) {
    if (at === revision) report(byId("notice"), error.message, true);
  }
}

function selectLandmark() {
  show(landmarks.find(p => p.puzzle_id === byId("landmark").value), "Landmark position");
}

async function setPosition(us, them, dice, point) {
  invalidate();
  const at = revision;
  byId("us").value = distances(us);
  byId("them").value = distances(them);
  byId("die1").value = dice[0];
  byId("die2").value = dice[1];
  report(byId("notice"), "Checking legal plays…");
  try {
    const custom = await request("sandbox", us, them, ...dice);
    if (at !== revision) return;
    show(custom, "Exact sandbox");
    if (point) {
      const button = byId("board").querySelector('[data-side="' + point.side + '"][data-index="' + point.i + '"]');
      inspect(point.side, point.i, button);
    }
  } catch (error) {
    if (at === revision) report(byId("notice"), error.message, true);
  }
}

function parseSide(id) {
  const text = byId(id).value;
  if (!/^[1-6]{1,6}$/.test(text)) throw Error("Each side needs 1 to 6 checkers. Use only digits 1 to 6.");
  const counts = Array(6).fill(0);
  for (const d of text) counts[Number(d) - 1]++;
  return counts;
}

function randomDie() {
  const byte = new Uint8Array(1);
  do crypto.getRandomValues(byte); while (byte[0] >= 252);
  return byte[0] % 6 + 1;
}

function applyDraft(randomize) {
  invalidate();
  try {
    const dice = randomize ? [randomDie(), randomDie()] : [+byId("die1").value, +byId("die2").value];
    setPosition(parseSide("us"), parseSide("them"), dice);
  } catch (error) {
    report(byId("invalid"), error.message, true);
  }
}

function changeCount(delta) {
  const { side, i } = inspected;
  const custom = { us: [...puzzle.us], them: [...puzzle.them] };
  custom[side][i] += delta;
  setPosition(custom.us, custom.them, puzzle.dice, { side, i });
}

async function changeRule(id) {
  invalidate();
  const at = revision;
  press(rules, id);
  byId("editor").hidden = true;
  try {
    await request("rules", rules.indexOf(id));
    if (at !== revision) return;
    byId("editor").hidden = false;
    applyDraft(false);
  } catch (error) {
    if (at === revision) {
      report(byId("notice"), error.message + ". Choose Cubeless to resume. No position was scored.", true);
    }
  }
}

function stat(label, value) {
  const line = element("div", "between stat");
  line.append(element("span", "", label), element("strong", "", value));
  return line;
}

function verdict() {
  const { witness } = result;
  const { preferred_action: preferred, ties } = witness.counterfactual;
  const chance = witness.independent_expected;
  const best = ties.some(board => distances(board) === distances(choice));
  const verdict = byId("verdict");
  verdict.textContent = best ? (ties.length > 1 ? "Tied Optimal" : "Optimal")
    : "Costs " + percent(witness.total_difference) + " win probability";
  verdict.className = best ? "positive" : "cost";
  byId("comparison").replaceChildren(
    stat("Your play · " + distances(choice), percent(chance.played)),
    stat("Preferred · " + distances(preferred), percent(chance.preferred)));
  byId("optimal-heading").textContent = ties.length === 1 ? "Optimal afterstate" : "All " + ties.length + " tied optima";
  byId("optimal").replaceChildren(...ties.map(code));
  byId("lesson").textContent = puzzle.curated_note ?? (best
    ? "Your play is its own comparison. Every roll has the same outcome on both sides."
    : "Explore how different replies change the gap between these two plays.");
  byId("decision").hidden = true;
  byId("result").hidden = byId("explorer").hidden = false;
  updateInspector();
  verdict.focus();
}

function replyView(title, branch) {
  const block = element("div", "reply");
  const heading = element("div", "between");
  heading.append(element("strong", "", title), element("span", "badge " + branch.terminal, branch.terminal));
  block.append(heading);
  if (branch.chosen_reply) {
    block.append(stat("Best reply", distances(branch.chosen_reply)));
    if (branch.ties.length > 1) {
      const more = element("details");
      more.append(element("summary", "", "All " + branch.ties.length + " best replies"), ...branch.ties.map(code));
      block.append(more);
    }
  } else {
    block.append(element("p", "", "You win before the reply."));
  }
  const { us, them } = branch.afterstate;
  block.append(stat("You left", distances(us)), stat("Opponent left", distances(them)),
    stat("Your win chance", percent(branch.utility)));
  return block;
}

function inspectRoll(i, j) {
  const { witness, card } = result;
  const row = witness.hypothetical_suffix.find(({ dice }) =>
    dice[0] === Math.min(i, j) && dice[1] === Math.max(i, j));
  for (const button of byId("grid").children) {
    button.setAttribute("aria-pressed", String(button.dataset.roll === String(i) + j));
  }
  const header = element("div", "between");
  header.append(element("h3", "", "Opponent rolls " + i + "-" + j),
    element("b", "", "Weight " + row.weight + "/36"));
  const branches = element("div", "branches");
  branches.append(replyView("Your play", row.played), replyView("Preferred", row.preferred));
  byId("detail").replaceChildren(header, branches,
    stat("Win probability delta", signed(card.grid[i - 1][j - 1])),
    stat("Weighted contribution", signed(row.contribution)));
}

function explorer() {
  const { card, witness, sum } = result;
  const grid = byId("grid");
  grid.replaceChildren();
  for (let i = 1; i <= 6; ++i) {
    for (let j = 1; j <= 6; ++j) {
      const delta = card.grid[i - 1][j - 1];
      const tone = delta > 0 ? "positive" : delta < 0 ? "negative" : "even";
      const mark = delta > 0 ? "+" : delta < 0 ? "−" : "=";
      const cell = element("button", tone, i + "·" + j);
      cell.append(element("b", "", mark));
      cell.dataset.roll = String(i) + j;
      cell.title = "Roll " + i + "-" + j + ", delta " + signed(delta);
      cell.setAttribute("aria-label", cell.title);
      cell.onclick = () => inspectRoll(i, j);
      grid.append(cell);
    }
  }
  byId("legend").replaceChildren(
    element("span", "positive", "+ Preferred " + card.rolls_better_for_preferred),
    element("span", "negative", "− Your play " + card.rolls_better_for_played),
    element("span", "even", "= Tied " + card.rolls_tied));
  const swings = byId("swings");
  swings.replaceChildren();
  if (card.top_swings.length) {
    swings.append(element("span", "", "Largest swings"));
    for (const { dice } of card.top_swings) {
      const jump = element("button", "", dice.join("-"));
      jump.onclick = () => inspectRoll(...dice);
      swings.append(jump);
    }
  }
  inspectRoll(...(card.top_swings[0]?.dice ?? [1, 1]));
  byId("arithmetic").replaceChildren(
    stat("Immediate wins · yours / preferred", card.immediate_wins_played + " / " + card.immediate_wins_preferred),
    stat("Immediate losses · yours / preferred", card.opponent_immediate_wins_played + " / " + card.opponent_immediate_wins_preferred),
    stat("Sum of weighted contributions", sum),
    stat("Total difference", witness.total_difference),
    stat("Residual (limit 0.000001)", Math.abs(sum - witness.total_difference)));
  byId("proof-label").textContent = card.proof_class + " · Revision " + witness.reference_revision;
}

const decision = () => [puzzle.us, puzzle.them, ...puzzle.dice, choice];

async function lock() {
  const at = revision;
  byId("decision").inert = true;
  byId("lock").textContent = "Solving…";
  report(byId("notice"), "");
  try {
    const proof = await request("play", ...decision());
    if (at !== revision) return;
    await verify(proof);
  } catch (error) {
    if (at === revision) report(byId("notice"), error.message, true);
  } finally {
    if (at === revision) {
      byId("decision").inert = false;
      byId("lock").textContent = "Lock in play";
    }
  }
}

async function verify(proof) {
  const at = revision;
  const initial = !result;
  byId("download-witness").disabled = byId("download-pins").disabled = byId("verify").disabled = true;
  report(byId(initial ? "notice" : "verified"), "Replaying all 36 rolls independently…");
  try {
    const checkingPins = Boolean(proof.pins);
    const { pins, witness, sum } = await request("verify", proof.raw, proof.card, proof.pins, decision());
    if (at !== revision) return;
    result = { raw: proof.raw, card: proof.card, pins, witness, sum };
    if (initial) {
      report(byId("notice"), "");
      explorer();
      verdict();
    }
    byId("verify").disabled = false;
    byId("download-witness").disabled = false;
    byId("download-pins").disabled = !pins;
    const message = checkingPins
      ? "Verified · All 36 rolls and both SHA-256 digests match."
      : "Verified · All 36 rolls match. Both SHA-256 pins are ready to save.";
    report(byId("verified"), pins ? message : "All 36 rolls match. Pin checks require Web Crypto on localhost or HTTPS.");
  } catch (error) {
    if (at !== revision) return;
    withdrawResult();
    updateInspector();
    report(byId("notice"), "Verification failed. " + error.message, true);
  }
}

function download(text, filename) {
  const link = element("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}

async function readFile(file) {
  if (!file) throw Error("Choose both files.");
  if (file.size > 1024 * 1024) throw Error("Each file must be 1 MiB or smaller.");
  const bytes = await file.arrayBuffer();
  return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
}

async function verifyFiles() {
  const fields = [byId("witness-file"), byId("pins-file")];
  const status = byId("file-result");
  for (const field of [...fields, byId("verify-files")]) field.disabled = true;
  try {
    report(status, "Checking the witness and detached pins…");
    const texts = await Promise.all(fields.map(input => readFile(input.files[0])));
    await request("verifyFiles", ...texts);
    report(status, "Verified · Independent replay and both detached pins match.");
  } catch (error) {
    report(status, "Verification failed. " + error.message, true);
  } finally {
    for (const field of [...fields, byId("verify-files")]) field.disabled = false;
  }
}

for (const id of modes) byId(id).onclick = () => enter(id);
for (const id of rules) byId(id).onclick = () => changeRule(id);
for (const id of ["die1", "die2"]) {
  for (let i = 1; i <= 6; ++i) byId(id).append(new Option(i, i));
}
for (const id of ["us", "them", "die1", "die2"]) {
  byId(id).oninput = () => {
    invalidate();
    report(byId("invalid"), "Choose Set position to use these values.");
  };
  byId(id).onkeydown = event => {
    if (event.key === "Enter") applyDraft(false);
  };
}
for (const id of ["witness-file", "pins-file"]) byId(id).onchange = () => report(byId("file-result"), "");
byId("help").onclick = () => byId("guide").showModal();
byId("close").onclick = () => byId("guide").close();
byId("landmark").onchange = selectLandmark;
byId("apply").onclick = () => applyDraft(false);
byId("roll").onclick = () => applyDraft(true);
byId("remove").onclick = () => changeCount(-1);
byId("add").onclick = () => changeCount(1);
byId("lock").onclick = lock;
byId("reset").onclick = () => preview();
byId("retry").onclick = () => {
  show(puzzle, byId("mode").textContent);
  byId("choices").firstElementChild.focus();
};
byId("verify").onclick = () => verify(result);
byId("download-witness").onclick = () => download(result.raw, "last-roll.witness.json");
byId("download-pins").onclick = () => download(JSON.stringify(result.pins), "last-roll.pins.json");
byId("verify-files").onclick = verifyFiles;
enter("daily");
