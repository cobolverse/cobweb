// Talks to rivet's WebAssembly build: one request in, one reply out, over
// linear memory. Each message is a list of byte strings, each a u32
// little-endian length and then its UTF-8 bytes (see rivet/src/lib.rs).

const enc = new TextEncoder();
const dec = new TextDecoder();

function pack(parts) {
  const bytes = parts.map((p) => enc.encode(p));
  const total = bytes.reduce((n, b) => n + 4 + b.length, 0);
  const out = new Uint8Array(total);
  const view = new DataView(out.buffer);
  let i = 0;
  for (const b of bytes) {
    view.setUint32(i, b.length, true);
    out.set(b, i + 4);
    i += 4 + b.length;
  }
  return out;
}

function unpack(buf) {
  const view = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  const out = [];
  let i = 0;
  while (i + 4 <= buf.length) {
    const n = view.getUint32(i, true);
    out.push(dec.decode(buf.subarray(i + 4, i + 4 + n)));
    i += 4 + n;
  }
  return out;
}

// module: a compiled WebAssembly.Module. A fresh instance per run, so a
// run never sees what an earlier one left in memory.
export async function runRivet(module, source, { files = {}, stdin = "", now = Date.now() / 1000 } = {}) {
  const inst = await WebAssembly.instantiate(module, {});
  const e = inst.exports;
  const parts = [source, stdin, String(now)];
  for (const [name, text] of Object.entries(files)) parts.push(name, text);
  const req = pack(parts);
  const p = e.rv_alloc(req.length);
  new Uint8Array(e.memory.buffer, p, req.length).set(req);
  e.rv_run(p, req.length);
  const reply = unpack(new Uint8Array(e.memory.buffer, e.rv_out_ptr(), e.rv_out_len()).slice());
  const outFiles = {};
  for (let k = 5; k + 1 < reply.length; k += 2) outFiles[reply[k]] = reply[k + 1];
  return {
    code: parseInt(reply[0], 10),
    stdout: reply[1] || "",
    stderr: reply[2] || "",
    error: reply[3] || "",
    steps: parseInt(reply[4] || "0", 10),
    files: outFiles,
  };
}
