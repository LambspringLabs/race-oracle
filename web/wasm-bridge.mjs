const decoder = new TextDecoder("utf-8", { fatal: true });

function integer(n, max, error) {
  if (!Number.isInteger(n) || n < 0 || n > max) throw Error(error);
  return n;
}

function board(counts) {
  if (!(Array.isArray(counts) || counts instanceof Uint8Array) || counts.length !== 6) {
    throw Error("InvalidPoint");
  }
  return Uint8Array.from(counts, n => integer(n, 255, "InvalidPoint"));
}

const die = n => integer(n, 6, "InvalidDie");

async function localFile(path) {
  const response = await fetch(new URL(path, import.meta.url), {
    credentials: "omit", mode: "same-origin", redirect: "error",
  });
  if (!response.ok) throw Error("Missing local asset " + path);
  return response.arrayBuffer();
}

export async function initLastRollWasm(wasmBytes) {
  const bytes = wasmBytes ?? await localFile("./wasm/last_roll_wasm.wasm");
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const w = instance.exports;

  function read(ptr, len) {
    return decoder.decode(new Uint8Array(w.memory.buffer, ptr, len));
  }

  function run(fn, args, kind = "json") {
    const inputs = [];
    try {
      const values = args.map(arg => {
        if (!(arg instanceof Uint8Array)) return arg;
        const ptr = w.lr_alloc(arg.byteLength);
        if (!ptr) throw Error("Allocation failed");
        inputs.push([ptr, arg.byteLength]);
        new Uint8Array(w.memory.buffer, ptr, arg.byteLength).set(arg);
        return ptr;
      });
      const result = fn(...values);
      if (kind === "number" ? !Number.isFinite(result) : result !== 0) {
        throw Error(read(w.lr_error_ptr(), w.lr_error_len()) || "Invalid result");
      }
      if (kind === "number") return result;
      const text = read(w.lr_result_ptr(), w.lr_result_len());
      return kind === "raw" ? text : JSON.parse(text);
    } finally {
      for (const [ptr, len] of inputs) w.lr_free(ptr, len);
    }
  }

  run(w.lr_prepare, []);

  const pair = (us, them) => [board(us), board(them)];
  const decision = (us, them, a, b, played) => [...pair(us, them), die(a), die(b), board(played)];
  let replacement = 0;
  function beginReplacement() {
    w.lr_clear_lr06();
    return ++replacement;
  }

  function installLr06(data) {
    const input = data instanceof ArrayBuffer ? new Uint8Array(data) : data;
    if (!(input instanceof Uint8Array) || !input.length || input.length > 4 * 1024 * 1024) {
      return run(w.lr_load_lr06, [0, 0]);
    }
    return run(w.lr_load_lr06, [input, input.byteLength]);
  }

  const api = Object.freeze({
    version: () => run(w.lr_version, []),
    checkRules: code => run(w.lr_check_rules, [integer(code, 2, "InvalidLimit")]),
    value: (us, them) => run(w.lr_value, pair(us, them), "number"),
    legal: (us, a, b) => run(w.lr_legal_json, [board(us), die(a), die(b)]),
    optimal: (us, them, a, b) => run(w.lr_optimal_json, [...pair(us, them), die(a), die(b)]),
    explainWitnessJson: (...args) => run(w.lr_explain_witness_json, decision(...args), "raw"),
    explainCard: (...args) => run(w.lr_explain_card_json, decision(...args)),
    dailyPuzzle: (year, month, day, slot = 1) => run(w.lr_daily_puzzle_json, [
      integer(year, 65535, "InvalidDate"), ...[month, day, slot].map(n => integer(n, 255, "InvalidDate")),
    ]),
    curatedPuzzles: () => run(w.lr_curated_puzzles_json, []),
    loadLr06(data) {
      beginReplacement();
      return installLr06(data);
    },
    async loadLocalLr06() {
      const ticket = beginReplacement();
      const data = await localFile("./data/bearoff6.lr06");
      if (ticket !== replacement) throw Error("Superseded LR06 load");
      return installLr06(data);
    },
    lr06Value: (us, them) => run(w.lr_lr06_value, pair(us, them), "number"),
  });

  /* Exercise lazy WASM compilation and the JSON codecs during startup.
     The four-sixes landmark also detects a mismatched decision engine. */
  const roll = [[0, 0, 0, 0, 0, 4], [1, 0, 3, 0, 0, 0], 1, 1];
  const decoy = [0, 0, 0, 0, 4, 0];
  const best = api.optimal(...roll);
  const proof = JSON.parse(api.explainWitnessJson(...roll, decoy));
  const { card, witness } = api.explainCard(...roll, decoy);
  if (best.length !== 1 || best[0].join("") !== "000202" ||
      !(Math.abs(proof.total_difference - 11579 / 3359232) <= 1e-15) ||
      witness.total_difference !== proof.total_difference || card.proof_class !== "SOLVER_EXACT") {
    throw Error("Exact engine startup check failed");
  }
  return api;
}
