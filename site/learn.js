// The lessons page: a tray of lesson cards, the lesson text, the keypunch
// and a printer that prints the grade. Grading itself is in grader.js.

import { CardEditor } from "./editor.js";
import { Engine } from "./engine.js";
import { grade, letterFor, outputLines, transcriptData } from "./grader.js";
import { esc, hlCobolLine, span } from "./highlight.js";
import { PunchCard, zoneOf } from "./punchcard.js";

const $ = (s) => document.querySelector(s);
const LS = "cobweb.lessons";
const two = (n) => String(n).padStart(2, "0");
const RULE = span("hdr", "-".repeat(60));

let index = [];
let current = null; // {slug, no, title, lesson, expected, starter}
let ready = false, busy = false, opening = 0;

// ---------- progress, per lesson: {source, hints, sawAnswer, grade} ----------

let progress = {};
try { progress = JSON.parse(localStorage.getItem(LS)) || {}; } catch { /* private mode, or damaged */ }
const mine = (slug) => (progress[slug] ||= {});
const save = () => { try { localStorage.setItem(LS, JSON.stringify(progress)); } catch { /* private mode */ } };

// ---------- pieces of the page ----------

function setState(state, msg, cls = "") {
  $("#st-state").textContent = state;
  $("#st-state").className = "st-state " + cls;
  $("#st-msg").textContent = msg;
}

function print(html) {
  $("#sysout").innerHTML = html;
  $("#sysout").parentElement.scrollTop = 0;
}
const showPrinter = () => $(".printer").scrollIntoView({ block: "nearest" });

function setBusy(on) {
  busy = on;
  for (const id of ["run", "grade", "transcript"]) $("#" + id).disabled = on || !ready;
}

const card = new PunchCard($("#card"));
const editor = new CardEditor({
  textarea: $("#src"), hl: $("#hl"), box: $("#editor"), ruler: $("#ruler"),
  onCursor: ({ text, line, col }) => {
    card.show(text, col);
    $("#position").textContent = `CARD ${two(line)}  COL ${two(col)}  ${zoneOf(col)}`;
  },
  onInput: () => { if (current) { mine(current.slug).source = editor.value; save(); } },
});

function renderTray() {
  const units = [...new Set(index.map((l) => l.unit))];
  $("#tray").innerHTML = units.map((unit) => `<section><h2>${esc(unit)}</h2><ol>` + index.map((l, i) => {
    if (l.unit !== unit) return "";
    const g = progress[l.slug]?.grade;
    const here = current?.slug === l.slug ? ' aria-current="page"' : "";
    return `<li><a href="#${l.slug}" title="${esc(l.title)}: ${esc(l.concept)}"${here}><span class="no">${two(i + 1)}</span> ` +
      `<span class="name">${esc(l.title)}</span>` + (g ? ` <span class="stamp" aria-label="passed, grade ${g}">${g}</span>` : "") + "</a></li>";
  }).join("") + "</ol></section>").join("");
  // on a phone the tray scrolls sideways
  const here = $("#tray [aria-current]");
  if (here) $("#tray").scrollLeft += here.getBoundingClientRect().left - $("#tray").getBoundingClientRect().left - 8;
}

function renderHelp() {
  const p = mine(current.slug), hints = current.lesson.hints, shown = p.hints || 0;
  $("#hints").innerHTML = hints.slice(0, shown).map((h) => `<li>${esc(h)}</li>`).join("");
  $("#hint").hidden = shown >= hints.length;
  $("#hint").textContent = `HINT ${shown + 1} OF ${hints.length}`;
  if (!p.sawAnswer) $("#answer").hidden = true;
  $("#show-answer").hidden = !$("#answer").hidden;
}

// ---------- opening a lesson ----------

async function get(path, kind = "text") {
  const r = await fetch("lessons/" + path);
  if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
  return r[kind]();
}

async function open(slug) {
  const at = Math.max(0, index.findIndex((l) => l.slug === slug));
  const l = index[at], ticket = ++opening;
  const [text, lesson, expected, starter] = await Promise.all([
    get(l.slug + "/lesson.html"), get(l.slug + "/lesson.json", "json"), get(l.slug + "/expected.json", "json"), get(l.slug + "/starter.cbl")]);
  if (ticket !== opening) return; // another lesson was picked meanwhile
  current = { slug: l.slug, no: at + 1, title: l.title, lesson, expected, starter };
  document.title = `${l.title} · Learn COBOL · COBWEB`;
  $("#number").textContent = `LESSON ${two(at + 1)} OF ${index.length} · ${l.concept}`;
  $("#title").textContent = l.title;
  $("#text").innerHTML = text;
  $("#answer").hidden = true;
  $("#card-box").hidden = !lesson.card;
  $("#files").innerHTML = Object.entries(lesson.cases[0].files || {})
    .map(([name, data]) => `<h3>DATASET ${esc(name)}</h3><pre>${esc(data)}</pre>`).join("");
  $("#next").hidden = !progress[l.slug]?.grade || at + 1 === index.length;
  renderTray();
  renderHelp();
  editor.setSource(progress[l.slug]?.source ?? starter);
  print(span("note", "Write your program, then press GRADE.\nRUN prints without grading."));
}

const fromHash = () => location.hash.slice(1);
// the first lesson not passed yet
const upNext = () => (index.find((l) => !progress[l.slug]?.grade) || index[0]).slug;

function openFromHash() {
  open(fromHash() || upNext()).catch((e) => setState("ERROR", `The lesson could not load (${e.message}). Reload the page to try again.`, "bad"));
}

// ---------- running and grading ----------

const engine = new Engine({ onStatus: (msg) => { if (!busy) setState("LOADING", msg, "busy"); } });
const run = (source, files) => engine.run(source, files);
const printout = (text) => esc(outputLines(text).join("\n")) || span("note", "(nothing printed)");

async function work(message, job) {
  if (busy || !ready || !current) return;
  setBusy(true);
  editor.setError(null);
  setState("RUNNING", message, "busy");
  try {
    await job(current);
  } catch (e) {
    setState("ERROR", "Something broke: " + (e.message || e), "bad");
  } finally {
    setBusy(false);
  }
}

function showCompileError(message, line) {
  if (line) { editor.setError(line); editor.jumpTo(line); }
  setState("ABEND", "The program did not compile. " + message, "bad");
}

const runOnly = () => work("Running your program.", async (at) => {
  const r = await run(editor.value, at.lesson.cases[0].files);
  if (current !== at) return;
  if (r.compileError) {
    print(span("err", "COMPILE ERROR\n" + r.compileError));
    showCompileError(r.compileError, r.line);
    return;
  }
  const trouble = [r.error, r.stderr].filter(Boolean).join("\n").trim();
  print(printout(r.stdout) + (trouble ? "\n" + span("err", trouble) : ""));
  setState("READY", "That was a run without a grade. Press GRADE when it looks right.");
});

const describe = (c) => Object.entries(c.set).map(([k, v]) => `${k} = ${v}`).join(", ");

function report(at, result, letter) {
  const mark = (ok) => (ok ? span("rc-ok", "PASS ") : span("err", "FAIL "));
  const out = [span("hdr", `LESSON ${two(at.no)}  ${at.title.toUpperCase()}`), RULE];
  for (const r of result.rules) out.push(mark(r.ok) + esc(r.message) + (r.detail ? "\n     " + span("err", r.detail) : ""));
  for (const c of result.cases) {
    const data = describe(c);
    out.push(mark(c.ok) + esc("Run: " + c.name) + (data ? span("note", `  (${data})`) : ""));
    if (c.ok) continue;
    out.push("     " + span("err", c.reason));
    if (c.diff) {
      out.push("     EXPECTED " + (c.diff.want === null ? span("note", "(no more lines)") : `<mark>${esc(c.diff.want) || " "}</mark>`));
      out.push("     PRINTED  " + (c.diff.got === null ? span("note", "(no more lines)") : `<mark>${esc(c.diff.got) || " "}</mark>`));
    }
  }
  const skipped = at.lesson.cases.length - result.cases.length;
  if (skipped) out.push(span("note", `     ${skipped} more ${skipped === 1 ? "run" : "runs"} not tried yet`));
  out.push(RULE, result.passed ? span("rc-ok", `GRADE ${letter}`) : span("rc-bad", "NOT YET"));
  const last = result.cases.find((c) => !c.ok) || result.cases[0];
  if (last && !last.compileError) {
    out.push("", span("hdr", `YOUR PRINTOUT: ${last.name}`), printout(last.stdout));
    for (const [name, data] of Object.entries(last.files)) out.push("", span("hdr", `ITS INPUT: ${name}`), data ? esc(data.trimEnd()) : span("note", "(empty)"));
  }
  print(out.join("\n"));
}

const gradeIt = () => work("Grading: running your program on each set of data.", async (at) => {
  const result = await grade(at.lesson, at.expected, editor.value, run);
  const p = mine(at.slug);
  if (result.passed) {
    p.grade = [p.grade, letterFor(p)].filter(Boolean).sort()[0]; // the best one counts
    save();
    renderTray();
  }
  if (current !== at) return;
  report(at, result, p.grade);
  showPrinter();
  const failed = result.cases.find((c) => !c.ok);
  if (failed?.compileError) return showCompileError(failed.compileError, failed.line);
  if (!result.passed) return setState("NOT YET", "The printer shows what to fix.", "bad");
  const last = at.no === index.length;
  $("#next").hidden = last;
  setState("PASSED", last ? "That was the last lesson. Print your transcript below." : "On to the next lesson.");
});

const printTranscript = () => work("A COBOL program is printing your transcript.", async (at) => {
  const files = { "grade-file.dat": transcriptData(index, (slug) => progress[slug]?.grade) };
  const r = await run(await get("transcript.cbl"), files);
  if (r.compileError || r.error) throw new Error(r.compileError || r.error);
  if (current !== at) return;
  print(printout(r.stdout));
  showPrinter();
  setState("READY", "Printed by lessons/transcript.cbl, a COBOL program you can now read.");
});

// ---------- wiring ----------

$("#run").addEventListener("click", runOnly);
$("#grade").addEventListener("click", gradeIt);
$("#transcript").addEventListener("click", printTranscript);
$("#src").addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.key !== "Enter") return;
  e.preventDefault();
  if (e.shiftKey) gradeIt(); else runOnly();
});
$("#next").addEventListener("click", () => { if (current) location.hash = index[current.no].slug; });
$("#reset").addEventListener("click", () => {
  if (!current) return;
  delete mine(current.slug).source;
  save();
  editor.setSource(current.starter);
  setState("READY", "The program is back to how the lesson started.");
});
$("#hint").addEventListener("click", () => {
  if (!current) return;
  const p = mine(current.slug);
  p.hints = (p.hints || 0) + 1;
  save();
  renderHelp();
});
$("#show-answer").addEventListener("click", async () => {
  const at = current;
  if (!at) return;
  const code = await get(at.slug + "/solution.cbl").catch(() => null);
  if (code === null) return setState("ERROR", "The answer could not load. Try again.", "bad");
  if (current !== at) return;
  mine(at.slug).sawAnswer = true;
  save();
  $("#answer-code").innerHTML = code.trimEnd().split("\n").map(hlCobolLine).join("\n");
  $("#answer").hidden = false;
  renderHelp();
});
// two presses, so that one slip doesn't erase everything
$("#forget").addEventListener("click", (e) => {
  const b = e.currentTarget;
  if (b.dataset.sure) {
    progress = {};
    save();
    openFromHash();
    setState("READY", "Your programs and grades are erased.");
  }
  b.dataset.sure = b.dataset.sure ? "" : "yes";
  b.textContent = b.dataset.sure ? "PRESS AGAIN TO ERASE" : "ERASE MY GRADES";
});
window.addEventListener("hashchange", () => { openFromHash(); $("#title").focus(); });

engine.ready.then(() => {
  ready = true;
  setBusy(false);
  setState("READY", "The compiler is loaded.");
}, (e) => setState("ERROR", `The compiler could not load: ${e.message}. Reload the page to try again.`, "bad"));

get("index.json", "json").then((lessons) => { index = lessons; openFromHash(); },
  (e) => setState("ERROR", `The lessons could not load (${e.message}). Reload the page to try again.`, "bad"));
