// Grades a lesson. No DOM here: the page and tools/test_lessons.mjs both use
// this file, so what CI checks is what the student gets.
//
// A lesson has rules (about the source) and cases (runs of the program). A
// case can re-punch data cards, `set: {HOURS: "40"}` replaces the VALUE of
// 01 HOURS, and can supply files. Its expected output came from GnuCOBOL.

const splitCards = (source) => source.replace(/\r/g, "").split("\n");
const isComment = (card) => /^.{6}[*/]/.test(card) || /^\s*\*>/.test(card);
// a string literal, or a *> comment to the end of the card
const TOKEN = /"(?:[^"]|"")*"?|'(?:[^']|'')*'?|\*>.*$/g;

// The statements alone: uppercase, no comments, every literal emptied, and
// one space between words so a rule can match across cards.
export function codeOf(source) {
  return splitCards(source)
    .filter((card) => !isComment(card))
    .map((card) => card.replace(TOKEN, (t) => (t.startsWith("*>") ? "" : '""')))
    .join(" ").replace(/\s+/g, " ").toUpperCase();
}

export function checkRules(rules, source) {
  const code = codeOf(source);
  return rules.map((r) => {
    if (r.columns) {
      const at = splitCards(source).findIndex((card) => !isComment(card) && card.trimEnd().length > 72);
      return { ok: at < 0, message: r.message, detail: at < 0 ? "" : `Card ${at + 1} goes past column 72.` };
    }
    const ok = r.need ? new RegExp(r.need).test(code) : !new RegExp(r.avoid).test(code);
    return { ok, message: r.message, detail: "" };
  });
}

// Replaces the VALUE of each named field. Returns the new source and the
// names that no longer have a card with a VALUE.
export function punchValues(source, set = {}) {
  const cards = splitCards(source), missing = [];
  for (const [name, value] of Object.entries(set)) {
    const re = new RegExp(`^(.{0,7}\\s*(?:01|77)\\s+${name}\\s.*?\\bVALUE\\s+(?:IS\\s+)?)("[^"]*"|'[^']*'|[+-]?[0-9.]*[0-9])`, "i");
    const at = cards.findIndex((card) => !isComment(card) && re.test(card));
    if (at < 0) missing.push(name);
    else cards[at] = cards[at].replace(re, (_, before) => before + value);
  }
  return { source: cards.join("\n"), missing };
}

// COBOL pads its fields, so spaces at the end of a line don't count, nor do
// blank lines at the end of the printout.
export function outputLines(text) {
  const lines = splitCards(text).map((l) => l.trimEnd());
  while (lines.length && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

// null when they match, else the first line that differs (from 0); want or
// got is null when that printout ended first.
export function firstDifference(expected, printed) {
  const want = outputLines(expected), got = outputLines(printed);
  for (let i = 0; i < Math.max(want.length, got.length); i++) {
    if (want[i] !== got[i]) return { line: i, want: want[i] ?? null, got: got[i] ?? null };
  }
  return null;
}

// run(source, files) compiles and runs a program: it resolves to
// {compileError, line} or {stdout, stderr, code, error}. Grading stops at the
// first case that fails. Result: {passed, rules, cases}, where a case is
// {name, ok, set, files, stdout, reason, diff}.
export async function grade(lesson, expected, source, run) {
  const rules = checkRules(lesson.rules, source);
  const cases = [];
  for (const [i, c] of lesson.cases.entries()) {
    const r = { name: c.name, ok: false, set: c.set || {}, files: c.files || {}, stdout: "", reason: "", diff: null };
    cases.push(r);
    const deck = punchValues(source, r.set);
    if (deck.missing.length) {
      r.reason = `The grader changes the VALUE of ${deck.missing.join(" and ")} to try other data, and can't find that card. ` +
        `Keep the 01 ${deck.missing[0]} line with its VALUE, on one card.`;
      break;
    }
    const out = await run(deck.source, r.files);
    r.stdout = out.stdout || "";
    if (out.compileError) {
      r.reason = "The program did not compile: " + out.compileError;
      r.compileError = out.compileError;
      r.line = out.line;
    } else if (out.error) r.reason = out.error;
    else if (out.code !== 0) r.reason = `The program ended with return code ${out.code}. ${out.stderr || ""}`.trim();
    else {
      r.diff = firstDifference(expected[i], r.stdout);
      if (r.diff) r.reason = `Line ${r.diff.line + 1} of the printout is not what it should be.`;
    }
    r.ok = !r.reason;
    if (!r.ok) break;
  }
  const passed = rules.every((r) => r.ok) && cases.length === lesson.cases.length && cases.every((c) => c.ok);
  return { passed, rules, cases };
}

// A with no help, B after a hint, C after seeing the answer.
export const letterFor = ({ hints = 0, sawAnswer = false } = {}) => (sawAnswer ? "C" : hints > 0 ? "B" : "A");

// grade-file.dat for lessons/transcript.cbl: number, title, grade.
export const transcriptData = (lessons, gradeOf) => lessons.map((l, i) =>
  String(i + 1).padStart(2, "0") + l.title.toUpperCase().slice(0, 30).padEnd(30) + (gradeOf(l.slug) || "-") + "\n").join("");
