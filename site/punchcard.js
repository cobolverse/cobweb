// An 80-column card, punched in the IBM 029 keypunch code, for the line
// the cursor is on.

const NS = "http://www.w3.org/2000/svg";
const ROWS = [12, 11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

// IBM 029 (EBCDIC) card code: the rows punched for each character.
const CODE = (() => {
  const t = { " ": [] };
  for (let d = 0; d <= 9; d++) t[String(d)] = [d];
  "ABCDEFGHI".split("").forEach((c, i) => { t[c] = [12, i + 1]; });
  "JKLMNOPQR".split("").forEach((c, i) => { t[c] = [11, i + 1]; });
  "STUVWXYZ".split("").forEach((c, i) => { t[c] = [0, i + 2]; });
  Object.assign(t, {
    "&": [12], "-": [11], "/": [0, 1],
    "¢": [12, 8, 2], ".": [12, 8, 3], "<": [12, 8, 4], "(": [12, 8, 5], "+": [12, 8, 6], "|": [12, 8, 7],
    "!": [11, 8, 2], "$": [11, 8, 3], "*": [11, 8, 4], ")": [11, 8, 5], ";": [11, 8, 6], "¬": [11, 8, 7],
    ",": [0, 8, 3], "%": [0, 8, 4], "_": [0, 8, 5], ">": [0, 8, 6], "?": [0, 8, 7],
    ":": [8, 2], "#": [8, 3], "@": [8, 4], "'": [8, 5], "=": [8, 6], '"': [8, 7],
  });
  return t;
})();

export function punches(ch) {
  return CODE[ch] || CODE[ch.toUpperCase()] || null;
}

// geometry (viewBox 740 x 326, about 7 3/8 by 3 1/4 inches)
const X0 = 22, CW = 8.7, Y12 = 34, RH = 21.6;
const colX = (c) => X0 + c * CW + CW / 2;          // c: 0-based column
const rowY = (r) => Y12 + ROWS.indexOf(r) * RH;

export const ZONES = [
  { from: 1, to: 6, name: "SEQUENCE", long: "SEQUENCE AREA" },
  { from: 7, to: 7, name: "", long: "INDICATOR AREA" },
  { from: 8, to: 11, name: "A", long: "AREA A" },
  { from: 12, to: 72, name: "B", long: "AREA B" },
  { from: 73, to: 80, name: "IDENT", long: "IDENTIFICATION AREA" },
];
export const zoneOf = (col) => (ZONES.find((z) => col >= z.from && col <= z.to) || { long: "PAST COLUMN 80" }).long;

function el(name, attrs, text) {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
  if (text != null) e.textContent = text;
  return e;
}

export class PunchCard {
  constructor(svg) {
    this.svg = svg;
    this.prev = "";
    const stock = el("path", { class: "stock", d: "M24 0 H740 V326 H0 V24 Z" });
    svg.appendChild(stock);
    // zone bands and their names along the bottom edge
    for (const z of ZONES) {
      const x = X0 + (z.from - 1) * CW, w = (z.to - z.from + 1) * CW;
      if (z.name === "A" || z.name === "SEQUENCE" || z.name === "IDENT") svg.appendChild(el("rect", { class: "zoneband", x, y: 24, width: w, height: 274 }));
      if (z.from > 1) svg.appendChild(el("line", { class: "divider", x1: x, y1: 26, x2: x, y2: 300 }));
      if (z.name) svg.appendChild(el("text", { class: "zonetext", x: x + w / 2, y: 312 }, z.name));
    }
    // the printed grid: a digit in every row-0..9 position, column numbers
    const grid = el("g", {});
    for (let c = 0; c < 80; c++) {
      for (let d = 0; d <= 9; d++) grid.appendChild(el("text", { class: "grid", x: colX(c), y: rowY(d) + 2.6 }, String(d)));
      if (c % 10 === 9 || c === 0) {
        grid.appendChild(el("text", { class: "label", x: colX(c) - 3, y: rowY(0) + 10.5 }, String(c + 1)));
        grid.appendChild(el("text", { class: "label", x: colX(c) - 3, y: rowY(9) + 11 }, String(c + 1)));
      }
    }
    svg.appendChild(grid);
    svg.appendChild(el("text", { class: "label", x: 640, y: 321 }, "COBWEB  5081-80"));
    this.cursor = el("rect", { class: "cursor", x: 0, y: 24, width: CW, height: 274 });
    svg.appendChild(this.cursor);
    this.printed = el("g", {});
    this.holes = el("g", {});
    svg.appendChild(this.printed);
    svg.appendChild(this.holes);
  }

  show(line, col) {
    const text = line.replace(/\t/g, "        ").slice(0, 80);
    const prev = this.prev;
    this.printed.replaceChildren();
    this.holes.replaceChildren();
    for (let c = 0; c < text.length; c++) {
      const ch = text[c];
      if (ch === " ") continue;
      const rows = punches(ch);
      this.printed.appendChild(el("text", { class: "print", x: colX(c), y: 17 }, rows ? ch.toUpperCase() : ch));
      const fresh = prev[c] !== ch;
      for (const r of rows || [12, 11, 0, 7, 8]) {
        const h = el("rect", { class: fresh ? "hole new" : "hole", x: colX(c) - 2.4, y: rowY(r) - 5.6, width: 4.8, height: 11.2, rx: 0.6 });
        this.holes.appendChild(h);
      }
    }
    this.prev = text;
    const cc = Math.max(0, Math.min(79, col - 1));
    this.cursor.setAttribute("x", X0 + cc * CW);
  }
}
