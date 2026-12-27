// Pipe the trusted producer's exact UTF-8 output here before sharing a proof.
import { readFileSync } from "node:fs";
import { witnessPins } from "./replay.mjs";

const pins = await witnessPins(readFileSync(0, "utf8"));
console.log(JSON.stringify(pins));
