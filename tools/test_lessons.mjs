// Check every lesson the way the page grades it:
//   node tools/test_lessons.mjs COBOL2RUST_CHECKOUT [--bless] [--no-cobc]
//
// - GnuCOBOL (cobc) runs each solution on each case: that output is the
//   lesson's expected.json. --bless writes it; without, it must match.
// - each solution passes, with an A's worth of rules and cases
// - each starter fails, and so does each wrong answer in tests/lessons/,
//   whose first card says what catches it: "rule" or "output"
// - the transcript program prints the same under cobc and in the page
// --no-cobc skips GnuCOBOL and trusts the committed expected.json.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { cobfrontFrom, parseForCompiler } from "../site/cobfront-client.js";
import { firstDifference, grade, letterFor, punchValues, transcriptData } from "../site/grader.js";
import { runRivet } from "../site/rivet-client.js";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const args = process.argv.slice(2);
const bless = args.includes("--bless"), useCobc = !args.includes("--no-cobc");
const c2r = resolve(args.find((a) => !a.startsWith("--")) || join(root, "build/cobol2rust"));
const lessonsDir = join(root, "site/lessons"), wrongDir = join(root, "tests/lessons");
const text = (...p) => readFileSync(join(...p), "utf8");
const json = (...p) => JSON.parse(text(...p));

if (useCobc && spawnSync("cobc", ["--version"]).error) {
  console.error("GnuCOBOL (cobc) is not installed: apt install gnucobol3, or pass --no-cobc");
  process.exit(2);
}

// ---------- the page's pipeline ----------

const wasm = "target/wasm32-unknown-unknown/release";
const cobfront = await cobfrontFrom(readFileSync(join(c2r, "build/cobfront/web/wasm", wasm, "cobfront_web.wasm")));
const rivet = await WebAssembly.compile(readFileSync(join(root, "rivet", wasm, "rivet.wasm")));
const server = spawn("python3", [join(root, "tools/translate_server.py"), c2r], { stdio: ["pipe", "pipe", "inherit"] });
const replies = createInterface({ input: server.stdout })[Symbol.asyncIterator]();

async function run(source, files) {
  const { ast, astPlain } = parseForCompiler(cobfront, source);
  server.stdin.write(JSON.stringify({ src: source, ast, ast_plain: astPlain }) + "\n");
  const reply = await replies.next();
  if (reply.done) throw new Error("translate_server.py stopped");
  const t = JSON.parse(reply.value);
  return t.ok ? runRivet(rivet, t.rust, { files }) : { compileError: t.error, line: t.line };
}

// ---------- the reference ----------

function runCobc(source, files) {
  const dir = mkdtempSync(join(tmpdir(), "lesson-"));
  try {
    writeFileSync(join(dir, "prog.cbl"), source);
    for (const [name, data] of Object.entries(files)) writeFileSync(join(dir, name), data);
    const c = spawnSync("cobc", ["-x", "-o", "prog", "prog.cbl"], { cwd: dir, encoding: "utf8" });
    if (c.status !== 0) return { compileError: c.stderr };
    const r = spawnSync(join(dir, "prog"), { cwd: dir, encoding: "utf8", timeout: 10000 });
    return { stdout: r.stdout, stderr: r.stderr, code: r.status };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

// ---------- checks ----------

let bad = 0, checks = 0;
function check(ok, what, detail = "") {
  checks++;
  if (ok) return;
  bad++;
  console.log(`[FAIL] ${what}${detail ? ": " + detail : ""}`);
}
const failure = (g) => [...g.rules.filter((r) => !r.ok).map((r) => "rule: " + r.message),
  ...g.cases.filter((c) => !c.ok).map((c) => `case "${c.name}": ${c.reason} ${JSON.stringify(c.diff)}`)].join("; ");

const index = json(lessonsDir, "index.json");
const wrong = readdirSync(wrongDir).filter((f) => f.endsWith(".cbl")).sort();
for (const f of wrong) check(index.some((l) => f.startsWith(l.slug + ".")), `tests/lessons/${f}`, "no such lesson");

for (const { slug } of index) {
  const before = bad;
  const dir = join(lessonsDir, slug);
  const lesson = json(dir, "lesson.json"), solution = text(dir, "solution.cbl"), starter = text(dir, "starter.cbl");
  const blessed = join(dir, "expected.json");
  let expected = existsSync(blessed) ? json(blessed) : [];
  if (useCobc) {
    const reference = lesson.cases.map((c) => {
      const deck = punchValues(solution, c.set);
      const r = runCobc(deck.source, c.files || {});
      check(!deck.missing.length && r.code === 0, `${slug}: cobc runs "${c.name}"`, deck.missing.join() || r.compileError || r.stderr);
      return r.stdout || "";
    });
    if (bless) {
      expected = reference;
      writeFileSync(blessed, JSON.stringify(reference, null, 2) + "\n");
    }
    check(JSON.stringify(expected) === JSON.stringify(reference), `${slug}: expected.json is GnuCOBOL's output`, "run with --bless and read the diff");
  }
  check(expected.length === lesson.cases.length, `${slug}: one expected output per case`);

  const s = await grade(lesson, expected, solution, run);
  check(s.passed, `${slug}: the solution passes`, failure(s));
  const st = await grade(lesson, expected, starter, run);
  check(!st.passed, `${slug}: the starter fails`);
  check(slug === "columns" || !st.cases.some((c) => c.compileError), `${slug}: the starter compiles`, failure(st));
  // the printout in the lesson text is the first case's (or its start)
  const shown = text(dir, "lesson.html").match(/<div class="task">.*?<pre>(.*?)<\/pre>/s);
  if (shown) {
    const want = shown[1].replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&").split("\n");
    const got = expected[0].split("\n").slice(0, want.length).join("\n");
    check(!firstDifference(want.join("\n"), got), `${slug}: the text shows the real output`, JSON.stringify(got));
  }
  const mine = wrong.filter((f) => f.startsWith(slug + "."));
  for (const f of mine) {
    const src = text(wrongDir, f);
    const why = (src.match(/^ {6}\*> fails: (rule|output)$/m) || [])[1];
    const g = await grade(lesson, expected, src, run);
    const caught = why === "rule" ? g.rules.some((r) => !r.ok) && g.cases.every((c) => c.ok)
      : why === "output" && g.rules.every((r) => r.ok) && g.cases.some((c) => c.diff);
    check(caught, `tests/lessons/${f}: caught by "${why}"`, failure(g) || "it passed");
  }
  check(mine.length > 0, `${slug}: has a wrong answer in tests/lessons/`);
  if (bad === before) console.log(`[ OK ] ${slug}: ${lesson.cases.length} cases, ${mine.length} wrong answers caught`);
}

// ---------- the transcript, and the grader's own corners ----------

const transcript = text(lessonsDir, "transcript.cbl");
for (const [name, gradeOf] of [["empty", () => ""], ["some", (s) => ({ hello: "A", if: "B", call: "C" })[s]], ["all", () => "A"]]) {
  const files = { "grade-file.dat": transcriptData(index, gradeOf) };
  const page = await run(transcript, files);
  check(!page.compileError && !page.error && page.code === 0 && page.stdout.includes("LESSONS PASSED"), `transcript (${name}) runs`, page.compileError || page.error);
  if (useCobc) {
    const ref = runCobc(transcript, files);
    check(ref.code === 0 && !firstDifference(ref.stdout, page.stdout || ""), `transcript (${name}) matches GnuCOBOL`, ref.compileError);
  }
}
check(letterFor({}) === "A" && letterFor({ hints: 1 }) === "B" && letterFor({ hints: 1, sawAnswer: true }) === "C", "letter grades");
{
  const p = punchValues("       01 A PIC 9 VALUE 1.\n      *01 B PIC 9 VALUE 2.\n       01 AB PIC X VALUE IS 'x'.", { A: "7", B: "8", AB: '"y"' });
  check(p.source.includes("01 A PIC 9 VALUE 7.\n") && p.source.includes('01 AB PIC X VALUE IS "y".') && p.missing.join() === "B", "punchValues", JSON.stringify(p));
}

server.stdin.end();
console.log(`\n${checks - bad}/${checks} lesson checks passed (${index.length} lessons${useCobc ? ", against GnuCOBOL" : ", without GnuCOBOL"})`);
process.exit(bad ? 1 : 0);
