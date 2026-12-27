// Run one operation per process so other instances cannot prime its compiler
// or trigger collection of old WASM heaps during its first public call.
import { readFileSync } from "node:fs";
import { initLastRollWasm } from "../dist/wasm-bridge.mjs";

const binary = readFileSync(new URL("../dist/wasm/last_roll_wasm.wasm", import.meta.url));
const name = process.argv[2];
const args = JSON.parse(process.argv[3]);
const start = performance.now();
const api = await initLastRollWasm(binary);
const init = performance.now() - start;

const before = performance.now();
const result = api[name](...args);
const first = performance.now() - before;
const samples = Array.from({ length: 100 }, () => {
  const begin = performance.now();
  api[name](...args);
  return performance.now() - begin;
}).sort((a, b) => a - b);

console.log(JSON.stringify({ init, first, p95: samples[94], max: samples[99], result }));
