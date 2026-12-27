import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const asset = path => new URL("../dist/" + path, import.meta.url);

// Only the DOM operations used when choosing, grading and replaying a move.
class Element {
  children = [];
  dataset = {};
  classList = { toggle() {} };
  text = "";
  set textContent(value) { this.text = String(value); this.children = []; }
  get textContent() { return this.text + this.children.map(el => el.textContent).join(""); }
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.textContent = ""; this.append(...children); }
  setAttribute() {}
  focus() {}
}

test("shipped app withholds and withdraws rejected WASM explanations", { timeout: 30000 }, async t => {
  const html = readFileSync(asset("index.html"), "utf8");
  const ui = Object.fromEntries([...html.matchAll(/<[^>]*\bid="([^"]+)"[^>]*>/g)]
    .map(([tag, id]) => [id, Object.assign(new Element(), {
      hidden: tag.includes(" hidden"), disabled: tag.includes(" disabled"),
    })]));

  // Keep both ends of the actual module worker. Intercept only cloned messages
  // at the transport boundary, never a solver or verifier function.
  const pending = [];
  let worker, mutatePlay, mutateCheck;
  class Worker {
    constructor(url) {
      assert.equal(url.href, asset("engine.mjs").href);
      worker = this;
      this.ready = import(url);
    }
    postMessage(message) {
      const data = structuredClone(message);
      if (data.task === "verify") mutateCheck?.(data.args);
      pending.push(this.ready.then(() => self.onmessage({ data })));
    }
  }
  const self = {
    postMessage(message) {
      const data = structuredClone(message);
      if (data.result?.card) mutatePlay?.(data.result.card);
      worker.onmessage({ data });
    },
  };
  const document = { getElementById: id => ui[id], createElement: () => new Element() };
  const globals = { self, document, Worker, Option: Element };
  for (const [key, value] of Object.entries(globals)) {
    const original = Object.getOwnPropertyDescriptor(globalThis, key);
    t.after(() => {
      if (original) Object.defineProperty(globalThis, key, original);
      else delete globalThis[key];
    });
    globalThis[key] = value;
  }
  t.mock.method(globalThis, "fetch", async url => {
    assert.equal(url.href, asset("wasm/last_roll_wasm.wasm").href);
    return new Response(readFileSync(url));
  });
  async function settle() {
    while (pending.length) await pending.shift();
  }
  async function select(us, them, dice, play) {
    ui.us.value = us;
    ui.them.value = them;
    [ui.die1.value, ui.die2.value] = dice;
    ui.apply.onclick();
    await settle();
    const option = ui.choices.children.find(el => el.dataset.play === play);
    assert.ok(option, ui.notice.textContent || "Missing play " + play);
    option.onclick();
    assert.equal(ui.lock.disabled, false);
  }
  function withheld() {
    assert.ok(ui.result.hidden && ui.explorer.hidden && !ui.decision.hidden);
    assert.ok(ui["download-witness"].disabled && ui["download-pins"].disabled && ui.verify.disabled);
    for (const id of ["verdict", "proof-label", "grid", "arithmetic", "detail", "swings", "verified"]) {
      assert.equal(ui[id].textContent, "", id);
    }
  }
  async function reject(mutate, reason) {
    mutatePlay = mutate;
    await ui.lock.onclick();
    mutatePlay = null;
    assert.match(ui.notice.textContent, reason);
    withheld();
    assert.equal(ui.decision.inert, false);
  }

  await import(asset("app.mjs"));
  await settle();
  await ui.sandbox.onclick();
  await settle();
  await select("56", "1", "12", "35");
  mutateCheck = withheld;
  await reject(card => { card.grid[0][0] = 1; }, /grid failed independent replay/);
  const badSummary = /summary failed independent replay/;
  await reject(card => { card.immediate_wins_preferred = 35; }, badSummary);
  await reject(card => { card.proof_class = "GUESS"; }, badSummary);
  await reject(card => { card.reconciliation_residual = 1e-9; }, badSummary);
  for (const key of ["immediate_wins_played", "opponent_immediate_wins_preferred",
    "opponent_immediate_wins_played", "rolls_tied", "rolls_better_for_played",
    "rolls_better_for_preferred"]) {
    await reject(card => { card[key] += 1; }, badSummary);
  }
  await ui.lock.onclick();
  assert.ok(!ui.result.hidden && !ui.explorer.hidden);
  assert.equal(ui.verdict.textContent, "Tied Optimal");
  assert.equal(ui.grid.children.length, 36);
  assert.ok(ui.grid.children.every(el => el.className === "even"));
  assert.match(ui.arithmetic.textContent, /0 \/ 0.*36 \/ 36/);
  assert.match(ui["proof-label"].textContent, /SOLVER_EXACT/);
  assert.match(ui.verified.textContent, /Verified/);
  assert.ok(!ui["download-witness"].disabled && !ui["download-pins"].disabled);
  mutateCheck = null;
  await ui.verify.onclick();
  assert.match(ui.verified.textContent, /both SHA-256 digests match/);
  mutateCheck = ([, card]) => { card.immediate_wins_preferred = 35; };
  await ui.verify.onclick();
  assert.match(ui.notice.textContent, badSummary);
  withheld();

  mutateCheck = withheld;
  for (const play of ["26", "44"]) {
    await select("56", "1", "12", play);
    await ui.lock.onclick();
    assert.equal(ui.verdict.textContent, "Tied Optimal");
  }
  await select("12", "1", "21", "1");
  await ui.lock.onclick();
  assert.match(ui.arithmetic.textContent, /0 \/ 36.*36 \/ 0/);
  await select("6666", "1333", "11", "5555");
  await reject(card => { card.top_swings.reverse(); }, badSummary);
  await reject(card => { card.top_swings[0].index++; }, badSummary);
  await reject(card => { card.top_swings[0].dice = [6, 6]; }, badSummary);
  await reject(card => { card.top_swings[0].contribution *= -1; }, badSummary);
  await ui.lock.onclick();
  assert.match(ui.verdict.textContent, /Costs 0.345%/);
  assert.match(ui.legend.textContent, /Preferred 20.*Your play 12.*Tied 4/);
  assert.deepEqual(ui.swings.children.slice(1).map(el => el.textContent), ["1-2", "2-3", "2-4"]);
  await settle();
});
