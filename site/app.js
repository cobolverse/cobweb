// COBWEB: the page. Keypunch (editor) -> compiler worker (cobfront +
// cobol2rust in Pyodide) -> runner worker (rivet) -> printer.

import { CardEditor } from "./editor.js";
import { esc, hlRust, span } from "./highlight.js";
import { PunchCard, zoneOf } from "./punchcard.js";

const $ = (s, el = document) => el.querySelector(s);
const fmtInt = (n) => Number(n).toLocaleString("en-US");
const LS_SRC = "cobweb.source", LS_DS = "cobweb.datasets", LS_JOB = "cobweb.job", LS_EX = "cobweb.example";

// ---------- state ----------

const card = new PunchCard($("#card"));
let examples = [];
let datasets = loadDatasets();
let compiler = null, compilerReady = false, compilerVersion = "";
let runner = null, runnerReady = false;
let lastRust = "", lastProgram = "program";
let busy = false, pendingRun = false, runId = 0;
let freshFiles = new Set();

function loadDatasets() {
  try { return JSON.parse(localStorage.getItem(LS_DS)) || {}; } catch { return {}; }
}
function saveDatasets() {
  try { localStorage.setItem(LS_DS, JSON.stringify(datasets)); } catch { /* private mode */ }
}

// ---------- status line ----------

function setState(state, msg, cls) {
  const st = $("#st-state");
  st.textContent = state;
  st.className = "st-state" + (cls ? " " + cls : "");
  if (msg != null) $("#st-msg").textContent = msg;
}

// ---------- editor ----------

const editor = new CardEditor({ textarea: $("#src"), hl: $("#hl"), box: $("#editor"), ruler: $("#ruler"), onCursor: updateCard, onInput: saveSoon });

function updateCard({ text, line, col }) {
  card.show(text, col);
  $("#card-no").textContent = String(line).padStart(4, "0");
  $("#card-col").textContent = String(col).padStart(2, "0");
  $("#card-zone").textContent = zoneOf(col);
}

let saveTimer = null;
function saveSoon() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => { try { localStorage.setItem(LS_SRC, editor.value); } catch { /* ignore */ } }, 400);
}

// ---------- printer ----------

function jobNumber() {
  let n = 0;
  try { n = (parseInt(localStorage.getItem(LS_JOB) || "0", 10) + 1) % 10000; localStorage.setItem(LS_JOB, String(n)); } catch { n = 1; }
  return String(n).padStart(4, "0");
}

function stamp() {
  const d = new Date();
  const mon = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"][d.getMonth()];
  return `${String(d.getDate()).padStart(2, "0")} ${mon} ${d.getFullYear()} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

// output lines, with trailing spaces made visible: COBOL pads its fields
const showLines = (s) => s.split("\n").map((l) => {
  const t = l.replace(/ +$/, "");
  return esc(t) + (l.length > t.length ? `<span class="ws" title="trailing spaces">${" ".repeat(l.length - t.length)}</span>` : "");
}).join("\n");

function printJob(head, body) {
  const rule = "-".repeat(66);
  $("#sysout").innerHTML = `<span class="hdr">${esc(head)}</span>\n<span class="hdr">${rule}</span>\n${body}`;
  $("#pane-sysout").scrollTop = 0;
}

// ---------- tabs ----------

function selectTab(name) {
  for (const t of document.querySelectorAll(".tab")) t.setAttribute("aria-selected", String(t.dataset.tab === name));
  for (const p of ["sysout", "rust", "datasets"]) $("#pane-" + p).hidden = p !== name;
  if (name === "datasets") { freshFiles.clear(); updateDsCount(); }
}

function renderRust() {
  const out = $("#rust");
  if (!lastRust) return;
  const i = lastRust.indexOf("\nstruct __Ctx");
  const own = i < 0 ? lastRust : lastRust.slice(i + 1);
  if ($("#prelude").checked || i < 0) out.innerHTML = hlRust(lastRust);
  else out.innerHTML = span("c", `// ${lastRust.slice(0, i + 1).split("\n").length - 1} lines of runtime helpers hidden: tick "runtime helpers" to see them`) + "\n" + hlRust(own);
  $("#rust-name").textContent = lastProgram + ".rs";
}

// ---------- datasets ----------

function updateDsCount() {
  const n = Object.keys(datasets).length;
  $("#ds-count").textContent = freshFiles.size ? String(freshFiles.size) : "";
  $("#tab-datasets").title = `${n} dataset${n === 1 ? "" : "s"}`;
}

function renderDatasets() {
  const list = $("#ds-list");
  list.replaceChildren();
  const names = Object.keys(datasets).sort();
  if (!names.length) {
    const p = document.createElement("p");
    p.className = "ds-empty";
    p.textContent = "No datasets yet. Run the DATASET example, or add one here.";
    list.appendChild(p);
  }
  for (const name of names) {
    const box = document.createElement("div");
    box.className = "ds" + (freshFiles.has(name) ? " fresh" : "");
    const head = document.createElement("div");
    head.className = "ds-head";
    const nameIn = document.createElement("input");
    nameIn.value = name;
    nameIn.setAttribute("aria-label", "Dataset name");
    nameIn.addEventListener("change", () => {
      const nn = nameIn.value.trim();
      if (!nn || nn === name || datasets[nn] != null) { nameIn.value = name; return; }
      datasets[nn] = datasets[name];
      delete datasets[name];
      saveDatasets();
      renderDatasets();
    });
    const size = document.createElement("span");
    size.className = "size";
    const lines = datasets[name] === "" ? 0 : datasets[name].replace(/\n$/, "").split("\n").length;
    size.textContent = `${lines} record${lines === 1 ? "" : "s"}`;
    const del = document.createElement("button");
    del.className = "mini del";
    del.textContent = "SCRATCH";
    del.addEventListener("click", () => { delete datasets[name]; saveDatasets(); renderDatasets(); updateDsCount(); });
    head.append(nameIn, size, del);
    const ta = document.createElement("textarea");
    ta.value = datasets[name];
    ta.spellcheck = false;
    ta.setAttribute("aria-label", `Contents of ${name}`);
    ta.addEventListener("input", () => { datasets[name] = ta.value; saveDatasets(); });
    box.append(head, ta);
    list.appendChild(box);
  }
  updateDsCount();
}

// COPY NAME finds the dataset NAME.cpy (or .cbl/.cob)
function copybooks() {
  const out = {};
  for (const [name, text] of Object.entries(datasets)) {
    const m = name.match(/^(.+)\.(cpy|cbl|cob)$/i);
    if (m) out[m[1]] = text;
  }
  return out;
}

// ---------- workers ----------

function startCompiler() {
  compiler = new Worker(new URL("./compiler-worker.js", import.meta.url), { type: "module" });
  compiler.onmessage = (ev) => {
    const m = ev.data;
    if (m.type === "status") { if (!busy) setState("LOADING", m.msg, "busy"); }
    else if (m.type === "ready") {
      compilerReady = true;
      compilerVersion = m.version;
      $("#run").disabled = false;
      setState("READY", `cobol2rust ${m.version}${m.cobfront ? " with cobfront" : ""} loaded. Press RUN or Ctrl+Enter.`);
      if (pendingRun) { pendingRun = false; run(); }
    } else if (m.type === "fatal") {
      setState("ERROR", "The compiler could not load: " + m.msg + ". Reload the page to try again.", "bad");
    } else if (m.type === "compiled") onCompiled(m);
  };
  compiler.postMessage({ type: "init" });
}

function startRunner() {
  if (runner) runner.terminate();
  runnerReady = false;
  runner = new Worker(new URL("./runner-worker.js", import.meta.url), { type: "module" });
  runner.onmessage = (ev) => {
    const m = ev.data;
    if (m.type === "ready") runnerReady = true;
    else if (m.type === "fatal") setState("ERROR", "rivet could not load: " + m.msg, "bad");
    else if (m.type === "done") onRan(m);
  };
}

// ---------- run ----------

let job = null;

function run() {
  if (!compilerReady) {
    pendingRun = true;
    setState("LOADING", "Waiting for the compiler to load, then this program runs.", "busy");
    return;
  }
  if (busy) return;
  busy = true;
  editor.setError(null);
  $("#run").disabled = true;
  const id = ++runId;
  job = { id, no: jobNumber(), t0: performance.now(), compileMs: 0, name: "PROGRAM" };
  setState("COMPILING", "cobfront is reading the deck; cobol2rust is writing Rust.", "busy");
  printJob(`COBWEB  JOB ${job.no}                                  ${stamp()}`, span("note", "COMPILING…"));
  compiler.postMessage({ type: "compile", id, source: editor.value, copybooks: copybooks() });
}

function onCompiled(m) {
  if (!job || m.id !== job.id) return;
  job.compileMs = m.ms || 0;
  if (!m.ok) {
    busy = false;
    $("#run").disabled = false;
    editor.setError(m.line || null);
    if (m.line) editor.jumpTo(m.line);
    printJob(`COBWEB  JOB ${job.no}  COMPILE                       ${stamp()}`,
      span("err", "COMPILE ERROR\n" + m.error) + "\n\n" +
      span("note", "cobol2rust refuses what it does not support, by name. The \"How it works\" section links the supported subset.") +
      "\n\n" + span("rc-bad", "RETURN CODE 0012"));
    setState("ABEND", "The program did not compile: " + m.error, "bad");
    $("#st-rc").textContent = "RC 0012";
    $("#st-rc").className = "rc bad";
    $("#st-times").textContent = `COMPILE ${Math.round(job.compileMs)} MS`;
    return;
  }
  lastRust = m.rust;
  lastProgram = (m.program || "program").toLowerCase().replace(/[^a-z0-9_-]/g, "") || "program";
  job.name = (m.program || "PROGRAM").toUpperCase();
  renderRust();
  setState("RUNNING", `rivet is running ${job.name}.`, "busy");
  $("#stop").hidden = false;
  if (!runner) startRunner();
  const files = {};
  for (const [k, v] of Object.entries(datasets)) files[k] = v;
  runner.postMessage({ id: job.id, rust: m.rust, files });
}

function onRan(m) {
  if (!job || m.id !== job.id) return;
  busy = false;
  $("#run").disabled = false;
  $("#stop").hidden = true;
  const runMs = m.ms || 0;
  // datasets the program wrote
  const before = datasets;
  freshFiles = new Set();
  for (const [k, v] of Object.entries(m.files || {})) if (before[k] !== v) freshFiles.add(k);
  datasets = m.files || datasets;
  saveDatasets();
  renderDatasets();
  let body = showLines(m.stdout.replace(/\n$/, ""));
  if (!m.stdout) body = span("note", "(no DISPLAY output)");
  if (m.stderr) body += "\n" + span("err", m.stderr.replace(/\n$/, ""));
  if (m.error) {
    body += "\n" + span("err", m.error) + "\n" + span("note",
      "The COBOL compiled, but the Rust uses something rivet does not implement yet. The RUST tab has the program; rustc builds it as is.");
  }
  const rc = m.error ? 16 : m.code;
  const rcText = "RETURN CODE " + String(rc).padStart(4, "0");
  body += "\n" + span("hdr", "-".repeat(66)) + "\n" + span(rc === 0 ? "rc-ok" : "rc-bad", rcText) +
    span("note", `   ${fmtInt(m.steps || 0)} STEPS` + (freshFiles.size ? `   ${freshFiles.size} DATASET${freshFiles.size > 1 ? "S" : ""} WRITTEN` : ""));
  printJob(`COBWEB  JOB ${job.no}  ${job.name.padEnd(8)}                     ${stamp()}`, body);
  $("#st-rc").textContent = "RC " + String(rc).padStart(4, "0");
  $("#st-rc").className = "rc " + (rc === 0 ? "ok" : "bad");
  $("#st-times").textContent = `COMPILE ${Math.round(job.compileMs)} MS · RUN ${Math.round(runMs)} MS`;
  if (m.error) setState("ABEND", "rivet stopped: " + m.error, "bad");
  else if (m.code === 101) setState("ABEND", `${job.name} panicked; the message is on the printout.`, "bad");
  else setState("READY", `${job.name} ended with return code ${m.code}.` + (freshFiles.size ? " It wrote datasets: see the DATASETS tab." : ""));
}

function stop() {
  if (!busy) return;
  startRunner();
  busy = false;
  $("#run").disabled = false;
  $("#stop").hidden = true;
  printJob(`COBWEB  JOB ${job.no}  ${job.name.padEnd(8)}                     ${stamp()}`,
    span("err", "JOB CANCELLED BY THE OPERATOR") + "\n" + span("rc-bad", "SYSTEM COMPLETION CODE 222"));
  setState("CANCELLED", "The program was stopped. Datasets are as they were before the run.", "bad");
  $("#st-rc").textContent = "S222";
  $("#st-rc").className = "rc bad";
  job = null;
}

// ---------- sharing ----------

const b64url = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const unb64url = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

async function deflate(text) {
  const cs = new CompressionStream("deflate-raw");
  const buf = await new Response(new Blob([text]).stream().pipeThrough(cs)).arrayBuffer();
  return new Uint8Array(buf);
}
async function inflate(bytes) {
  const ds = new DecompressionStream("deflate-raw");
  return await new Response(new Blob([bytes]).stream().pipeThrough(ds)).text();
}

async function share() {
  let hash;
  try {
    hash = "#z=" + b64url(await deflate(editor.value));
  } catch {
    hash = "#t=" + b64url(new TextEncoder().encode(editor.value));
  }
  const url = location.href.split("#")[0] + hash;
  history.replaceState(null, "", hash);
  try {
    await navigator.clipboard.writeText(url);
    setState("READY", "A link to this program is on your clipboard.");
  } catch {
    setState("READY", "The address bar now holds a link to this program.");
  }
}

async function sourceFromHash() {
  const h = location.hash;
  try {
    if (h.startsWith("#z=")) return await inflate(unb64url(h.slice(3)));
    if (h.startsWith("#t=")) return new TextDecoder().decode(unb64url(h.slice(3)));
  } catch { /* a broken link: fall through */ }
  return null;
}

// ---------- examples ----------

async function loadExamples() {
  examples = await fetch("examples/index.json").then((r) => r.json());
  const pick = $("#examples");
  const blank = document.createElement("option");
  blank.value = "";
  blank.textContent = "EXAMPLES…";
  pick.appendChild(blank);
  for (const e of examples) {
    const o = document.createElement("option");
    o.value = e.file;
    o.textContent = e.title;
    pick.appendChild(o);
  }
}

async function loadExample(file) {
  const text = await fetch("examples/" + file).then((r) => r.text());
  editor.setSource(text);
  try { localStorage.setItem(LS_SRC, text); localStorage.setItem(LS_EX, file); } catch { /* ignore */ }
  if (location.hash) history.replaceState(null, "", location.pathname + location.search);
}

// ---------- wiring ----------

async function main() {
  await loadExamples();
  const shared = await sourceFromHash();
  let saved = null;
  try { saved = localStorage.getItem(LS_SRC); } catch { /* ignore */ }
  if (shared != null) editor.setSource(shared);
  else if (saved) editor.setSource(saved);
  else await loadExample(examples[0].file);
  try { $("#examples").value = shared == null ? (localStorage.getItem(LS_EX) || "") : ""; } catch { /* ignore */ }
  renderDatasets();

  $("#src").addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") { e.preventDefault(); run(); }
  });
  $("#run").addEventListener("click", run);
  $("#stop").addEventListener("click", stop);
  $("#share").addEventListener("click", share);
  $("#examples").addEventListener("change", async (e) => { if (e.target.value) { await loadExample(e.target.value); run(); } });
  for (const t of document.querySelectorAll(".tab")) t.addEventListener("click", () => selectTab(t.dataset.tab));
  $("#prelude").addEventListener("change", renderRust);
  $("#copy-rust").addEventListener("click", async () => {
    if (!lastRust) return;
    try { await navigator.clipboard.writeText(lastRust); setState("READY", "The Rust is on your clipboard."); } catch { /* ignore */ }
  });
  $("#dl-rust").addEventListener("click", () => {
    if (!lastRust) return;
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([lastRust], { type: "text/plain" }));
    a.download = lastProgram + ".rs";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  });
  $("#ds-new").addEventListener("click", () => {
    let n = 1;
    while (datasets[`NEW${n}.DAT`] != null) n++;
    datasets[`NEW${n}.DAT`] = "";
    saveDatasets();
    renderDatasets();
  });
  $("#ds-clear").addEventListener("click", () => {
    if (!Object.keys(datasets).length) return;
    datasets = {};
    freshFiles.clear();
    saveDatasets();
    renderDatasets();
  });

  fetch("build.json").then((r) => (r.ok ? r.json() : null)).then((b) => {
    if (!b) return;
    const link = (repo, sha) => `<a href="https://github.com/cobolverse/${repo}/commit/${sha}">${sha.slice(0, 7)}</a>`;
    $("#build-info").innerHTML = `Built ${esc(b.built)} from cobweb ${link("cobweb", b.cobweb)}, cobol2rust ${link("cobol2rust", b.cobol2rust)}, cobfront ${link("cobfront", b.cobfront)}. ` +
      `Golden check at build time: ${esc(b.goldens)}.`;
  }).catch(() => {});

  startRunner();
  startCompiler();
  pendingRun = true; // run whatever is loaded as soon as the compiler is ready
}

main();
