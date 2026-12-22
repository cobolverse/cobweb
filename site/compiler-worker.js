// The compiler, off the main thread: cobfront (WebAssembly) reads the COBOL,
// and cobol2rust.py (in Pyodide) turns cobfront's syntax tree into Rust.

import { loadPyodide } from "https://cdn.jsdelivr.net/pyodide/v0.27.7/full/pyodide.mjs";
import { cobfrontFrom, parseForCompiler } from "./cobfront-client.js";

const PYODIDE = "https://cdn.jsdelivr.net/pyodide/v0.27.7/full/";
let py = null;
let cobfront = null;
let ready = null;

const status = (msg) => postMessage({ type: "status", msg });

const loadCobfront = (url) =>
  fetch(url).then((r) => { if (!r.ok) throw new Error(url + ": HTTP " + r.status); return r.arrayBuffer(); }).then(cobfrontFrom);

async function init() {
  status("LOADING PYTHON FOR THE COMPILER (ABOUT 10 MB, ONCE)");
  const [p, c2r, glue, cf] = await Promise.all([
    loadPyodide({ indexURL: PYODIDE }),
    fetch("py/cobol2rust.py").then((r) => { if (!r.ok) throw new Error("py/cobol2rust.py: HTTP " + r.status); return r.text(); }),
    fetch("py/glue.py").then((r) => { if (!r.ok) throw new Error("py/glue.py: HTTP " + r.status); return r.text(); }),
    loadCobfront("wasm/cobfront.wasm").catch(() => null),
  ]);
  p.FS.mkdirTree("/c2r");
  p.FS.writeFile("/c2r/cobol2rust.py", c2r);
  p.FS.writeFile("/c2r/glue.py", glue);
  p.runPython("import sys\nsys.path.insert(0, '/c2r')\nimport glue");
  py = p;
  cobfront = cf;
  postMessage({ type: "ready", cobfront: !!cf, version: p.runPython("import cobol2rust\ngetattr(cobol2rust, '__version__', '')") });
}

onmessage = async (ev) => {
  const m = ev.data;
  if (m.type === "init") {
    ready = ready || init().catch((e) => { ready = null; postMessage({ type: "fatal", msg: String(e.message || e) }); });
    return;
  }
  if (m.type === "compile") {
    try {
      await ready;
      const t0 = performance.now();
      const { ast, astPlain } = cobfront ? parseForCompiler(cobfront, m.source, m.copybooks) : { ast: null, astPlain: null };
      py.globals.set("SRC", m.source);
      py.globals.set("COPIES", py.toPy(m.copybooks || {}));
      py.globals.set("AST", ast);
      py.globals.set("AST_PLAIN", astPlain);
      const r = JSON.parse(py.runPython("import json, glue\njson.dumps(glue.translate(SRC, COPIES, AST, AST_PLAIN))"));
      r.ms = performance.now() - t0;
      postMessage({ type: "compiled", id: m.id, ...r });
    } catch (e) {
      postMessage({ type: "compiled", id: m.id, ok: false, error: "the compiler crashed: " + String(e.message || e) });
    }
  }
};
