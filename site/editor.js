// The keypunch: a textarea laid over a highlighted copy of its text, with a
// column ruler. Used by the playground and by the lessons.

import { hlCobolLine } from "./highlight.js";

// Tab stops: column 8 (Area A), 12 (Area B), then every 4
const STOPS = [8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72];

export class CardEditor {
  // textarea, hl (the <pre> under it), box (the scrolling element around
  // both) and ruler are elements. onCursor({text, line, col}) runs whenever
  // the cursor may have moved, onInput() after an edit.
  constructor({ textarea, hl, box, ruler, onCursor = () => {}, onInput = () => {} }) {
    Object.assign(this, { textarea, hl, box, ruler, onCursor, onInput, errLine: null });
    this.measureColumn();
    this.buildRuler();
    textarea.addEventListener("input", () => { this.errLine = null; this.refresh(); this.onInput(); });
    for (const ev of ["keyup", "click", "focus", "blur", "select"]) textarea.addEventListener(ev, () => this.refresh());
    textarea.addEventListener("keydown", (e) => {
      if (e.key !== "Tab" || e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return;
      e.preventDefault();
      const { col } = this.cursor();
      const next = STOPS.find((s) => s > col) || col + 1;
      document.execCommand("insertText", false, " ".repeat(next - col));
    });
    box.addEventListener("scroll", () => { ruler.parentElement.scrollLeft = box.scrollLeft; });
    window.addEventListener("resize", () => this.render());
  }

  get value() { return this.textarea.value; }

  setSource(text) {
    this.textarea.value = text;
    this.textarea.selectionStart = this.textarea.selectionEnd = 0;
    this.errLine = null;
    this.refresh();
  }

  // marks a line as the one with the error (null: none)
  setError(line) {
    this.errLine = line;
    this.render();
  }

  cursor() {
    const v = this.textarea.value, p = this.textarea.selectionStart;
    const before = v.slice(0, p);
    const line = before.split("\n").length;
    return { line, col: p - before.lastIndexOf("\n"), text: v.split("\n")[line - 1] || "" };
  }

  jumpTo(n) {
    const lines = this.value.split("\n");
    let p = 0;
    for (let i = 0; i < n - 1 && i < lines.length; i++) p += lines[i].length + 1;
    this.textarea.focus();
    this.textarea.selectionStart = this.textarea.selectionEnd = p;
    this.refresh();
    const lh = parseFloat(getComputedStyle(this.textarea).lineHeight) || 20;
    this.box.scrollTop = Math.max(0, (n - 4) * lh);
  }

  refresh() {
    this.onCursor(this.cursor());
    this.render();
  }

  render() {
    const ta = this.textarea;
    const { line } = this.cursor();
    this.hl.innerHTML = ta.value.split("\n").map((l, i) => {
      const h = hlCobolLine(l) || " ";
      if (this.errLine === i + 1) return `<span class="errline">${h}</span>`;
      if (line === i + 1 && document.activeElement === ta) return `<span class="curline">${h}</span>`;
      return h;
    }).join("\n") + "\n";
    ta.style.height = "auto";
    ta.style.height = ta.scrollHeight + "px";
    ta.style.width = "auto";
    ta.style.width = Math.max(ta.parentElement.clientWidth, ta.scrollWidth) + "px";
  }

  measureColumn() {
    const probe = document.createElement("span");
    probe.textContent = "M".repeat(100);
    probe.style.cssText = "position:absolute;visibility:hidden;white-space:pre;font-family:var(--mono);font-size:13.5px";
    this.box.appendChild(probe);
    const w = probe.getBoundingClientRect().width / 100;
    probe.remove();
    document.documentElement.style.setProperty("--cw", w + "px");
  }

  buildRuler() {
    let r = "";
    for (let c = 1; c <= 80; c++) r += c % 10 === 0 ? String((c / 10) % 10) : c % 5 === 0 ? "+" : c === 7 ? "*" : c === 8 ? "A" : c === 12 ? "B" : "-";
    this.ruler.textContent = r;
  }
}
