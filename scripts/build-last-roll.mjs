import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, realpathSync,
         renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = realpathSync(fileURLToPath(new URL("../", import.meta.url)));
process.chdir(root);
const target = join(root, "target");
const dist = join(root, "dist");
const cli = join(target, "release", "race-oracle-cli" + (process.platform === "win32" ? ".exe" : ""));
const python = process.platform === "win32" ? "python" : "python3";
const hash = bytes => createHash("sha256").update(bytes).digest("hex");

function run(command, args, input) {
  return execFileSync(command, args, {
    input, stdio: ["pipe", "pipe", "inherit"], maxBuffer: 8 * 1024 * 1024,
    env: { ...process.env, CARGO_TARGET_DIR: target },
  });
}

function build(name, ...args) {
  run("cargo", ["build", "--release", "--locked", "--offline", "-p", name, ...args]);
}

build("race-oracle-cli");
build("last-roll-wasm", "--target", "wasm32-unknown-unknown");
const wasm = readFileSync(join(target, "wasm32-unknown-unknown/release/last_roll_wasm.wasm"));
const module = new WebAssembly.Module(wasm);
assert.deepEqual(WebAssembly.Module.imports(module), [], "WASM must have no host imports");
const { memory } = new WebAssembly.Instance(module).exports;
assert.throws(() => memory.grow(2049 - memory.buffer.byteLength / 65536), RangeError,
  "WASM memory must be limited to 128 MiB");

const transcript = run(python, ["-B", "reference/independent_solver.py", "--binary"]);
assert.equal(transcript.toString("ascii", 0, 4), "LRP2");
const table = run(cli, ["export"], transcript);
assert.equal(table.length, 3_636_328);
assert.ok(table.length <= 4 * 1024 * 1024);

const stage = mkdtempSync(join(target, "last-roll-"));
try {
  const files = {};
  function ship(name, data) {
    const output = join(stage, name);
    mkdirSync(dirname(output), { recursive: true });
    writeFileSync(output, data);
    const copy = readFileSync(output);
    assert.equal(hash(copy), hash(data));
    files[name] = { bytes: copy.length, sha256: hash(copy) };
    return output;
  }

  const path = ship("data/bearoff6.lr06", table);
  const stats = JSON.parse(run(cli, ["verify-lr06", path]));
  assert.deepEqual(stats, {
    bytes: table.length, boards: 924, arcs: 69_022, revision: 1, sha256: hash(table),
  });
  console.log("Verified LR06", stats);

  ship("wasm/last_roll_wasm.wasm", wasm);
  console.log("WASM", wasm.length, "bytes", hash(wasm));
  for (const name of ["app.mjs", "board-view.mjs", "engine.mjs", "index.html", "styles.css", "wasm-bridge.mjs"]) {
    ship(name, readFileSync(join("web", name)));
  }
  for (const name of ["SourceSans3VF-Upright.woff2", "SourceSans3-OFL.txt", "flask-favicon-v1.png"]) {
    ship(name, readFileSync(join("brand", name)));
  }
  ship("reference/replay.mjs", readFileSync("reference/replay.mjs"));
  const manifest = { schema: "LastRollManifestV1", reference_revision: 1, files };
  writeFileSync(join(stage, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");

  // Replace only the generated dist directory, after all inputs pass.
  if (existsSync(dist)) {
    assert.ok(lstatSync(dist).isDirectory() && realpathSync(dist) === resolve(root, "dist"));
    rmSync(dist, { recursive: true });
  }
  renameSync(stage, dist);
  console.log("Built dist with", Object.keys(files).length, "pinned assets");
} finally {
  if (existsSync(stage) && dirname(realpathSync(stage)) === target) rmSync(stage, { recursive: true });
}
