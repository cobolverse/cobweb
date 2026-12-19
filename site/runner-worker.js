// Runs the generated Rust in rivet (WebAssembly). The page terminates this
// worker to stop a program that runs too long, and starts a new one.

import { runRivet } from "./rivet-client.js";

const mod = WebAssembly.compileStreaming
  ? WebAssembly.compileStreaming(fetch("wasm/rivet.wasm"))
  : fetch("wasm/rivet.wasm").then((r) => r.arrayBuffer()).then((b) => WebAssembly.compile(b));

mod.then(() => postMessage({ type: "ready" }), (e) => postMessage({ type: "fatal", msg: String(e.message || e) }));

onmessage = async (ev) => {
  const m = ev.data;
  try {
    const t0 = performance.now();
    const r = await runRivet(await mod, m.rust, { files: m.files, stdin: m.stdin || "", now: Date.now() / 1000 });
    r.ms = performance.now() - t0;
    postMessage({ type: "done", id: m.id, ...r });
  } catch (e) {
    // a trap inside rivet itself
    postMessage({ type: "done", id: m.id, code: 1, stdout: "", stderr: "", files: m.files, steps: 0,
      error: "rivet crashed (" + String(e.message || e) + "). This is a rivet bug: the RUST tab has the program, which rustc can still build." });
  }
};
