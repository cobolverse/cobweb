// Run a .rs file through rivet's WebAssembly build, the way the page does:
//   node tools/run_wasm.mjs path/to/rivet.wasm prog.rs
// Prints the program's stdout and stderr and exits with its exit code.
import { readFileSync } from "node:fs";
import { runRivet } from "../site/rivet-client.js";

const [wasmPath, rsPath] = process.argv.slice(2);
const mod = await WebAssembly.compile(readFileSync(wasmPath));
const r = await runRivet(mod, readFileSync(rsPath, "utf8"), { files: {}, stdin: "", now: Date.now() / 1000 });
process.stdout.write(r.stdout);
process.stderr.write(r.stderr);
if (r.error) process.stderr.write(r.error + "\n");
process.exit(r.code);
