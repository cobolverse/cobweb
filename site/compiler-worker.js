// The compiler, off the main thread: cobfront (WebAssembly) reads the COBOL,
// and cobol2rust.py (in Pyodide) turns cobfront's syntax tree into Rust.

import { loadPyodide } from "https://cdn.jsdelivr.net/pyodide/v0.27.7/full/pyodide.mjs";

const PYODIDE = "https://cdn.jsdelivr.net/pyodide/v0.27.7/full/";
let py = null;
let cobfront = null;
let ready = null;

const status = (msg) => postMessage({ type: "status", msg });

async function loadCobfront(url) {
  const imports = { env: { now_us: () => performance.now() * 1000 } };
  const buf = await fetch(url).then((r) => { if (!r.ok) throw new Error(url + ": HTTP " + r.status); return r.arrayBuffer(); });
  const e = (await WebAssembly.instantiate(buf, imports)).instance.exports;
  const enc = new TextEncoder(), dec = new TextDecoder();
  return (req) => {
    const bytes = enc.encode(JSON.stringify(req));
    const p = e.cf_alloc(bytes.length);
    new Uint8Array(e.memory.buffer, p, bytes.length).set(bytes);
    e.cf_run(p, bytes.length);
    return dec.decode(new Uint8Array(e.memory.buffer, e.cf_out_ptr(), e.cf_out_len()));
  };
}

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
      const req = { source: m.source, path: "PROGRAM.cbl", copybooks: m.copybooks || {} };
      const ast = cobfront ? cobfront({ ...req, ext: "cobol2rust" }) : null;
      // several programs (CALL between them) go to cobol2rust's machine backend,
      // which reads cobfront's tree without cobol2rust's own extensions
      let plain = null;
      if (ast) {
        try { if ((JSON.parse(ast).programs || []).length > 1) plain = cobfront(req); } catch { /* let the compiler report it */ }
      }
      py.globals.set("SRC", m.source);
      py.globals.set("COPIES", py.toPy(m.copybooks || {}));
      py.globals.set("AST", ast);
      py.globals.set("AST_PLAIN", plain);
      const r = JSON.parse(py.runPython("import json, glue\njson.dumps(glue.translate(SRC, COPIES, AST, AST_PLAIN))"));
      r.ms = performance.now() - t0;
      postMessage({ type: "compiled", id: m.id, ...r });
    } catch (e) {
      postMessage({ type: "compiled", id: m.id, ok: false, error: "the compiler crashed: " + String(e.message || e) });
    }
  }
};
