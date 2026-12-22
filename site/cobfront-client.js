// Talks to cobfront's WebAssembly build: a JSON request in, its JSON syntax
// tree out. Used by the compiler worker and by the lesson checks under node.

// source: the bytes of cobfront.wasm
export async function cobfrontFrom(bytes) {
  const imports = { env: { now_us: () => performance.now() * 1000 } };
  const e = (await WebAssembly.instantiate(bytes, imports)).instance.exports;
  const enc = new TextEncoder(), dec = new TextDecoder();
  return (req) => {
    const b = enc.encode(JSON.stringify(req));
    const p = e.cf_alloc(b.length);
    new Uint8Array(e.memory.buffer, p, b.length).set(b);
    e.cf_run(p, b.length);
    return dec.decode(new Uint8Array(e.memory.buffer, e.cf_out_ptr(), e.cf_out_len()));
  };
}

// The two trees glue.translate() wants. ast has cobol2rust's extensions.
// Several programs (CALL between them) go to cobol2rust's machine backend,
// which reads cobfront's tree without them: that is astPlain.
export function parseForCompiler(cobfront, source, copybooks = {}) {
  const req = { source, path: "PROGRAM.cbl", copybooks };
  const ast = cobfront({ ...req, ext: "cobol2rust" });
  let astPlain = null;
  try { if ((JSON.parse(ast).programs || []).length > 1) astPlain = cobfront(req); } catch { /* let the compiler report it */ }
  return { ast, astPlain };
}
