// Syntax colours for COBOL cards and for the Rust listing.

export const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
export const span = (cls, s) => `<span class="${cls}">${esc(s)}</span>`;

const COBOL_KW = new Set(("IDENTIFICATION ENVIRONMENT DATA PROCEDURE DIVISION SECTION PROGRAM-ID WORKING-STORAGE " +
  "LOCAL-STORAGE FILE FD SD SELECT ASSIGN CONFIGURATION INPUT-OUTPUT FILE-CONTROL PIC PICTURE VALUE VALUES " +
  "OCCURS TIMES DEPENDING ON INDEXED BY REDEFINES USAGE COMP COMP-3 COMPUTATIONAL-3 DISPLAY ACCEPT FROM MOVE TO " +
  "ADD SUBTRACT MULTIPLY DIVIDE COMPUTE GIVING REMAINDER ROUNDED SIZE ERROR NOT IF ELSE END-IF EVALUATE WHEN OTHER " +
  "END-EVALUATE ALSO THRU THROUGH TRUE FALSE PERFORM UNTIL VARYING AFTER BEFORE TEST WITH END-PERFORM GO STOP RUN " +
  "GOBACK EXIT PARAGRAPH CONTINUE STRING UNSTRING DELIMITED INTO POINTER COUNT IN INSPECT TALLYING REPLACING ALL " +
  "LEADING TRAILING FIRST CHARACTERS SEARCH AT END END-SEARCH SET UP DOWN SORT ASCENDING DESCENDING KEY OPEN CLOSE " +
  "READ WRITE REWRITE INPUT OUTPUT EXTEND I-O END-READ END-WRITE OF IS ARE AND OR GREATER LESS THAN EQUAL " +
  "INITIALIZE COPY ZERO ZEROS ZEROES SPACE SPACES HIGH-VALUE HIGH-VALUES LOW-VALUE LOW-VALUES QUOTE QUOTES " +
  "FILLER DATE RECORD RECORDING MODE FILE-ID END-STRING END-UNSTRING END-COMPUTE END-ADD END-SUBTRACT " +
  "END-MULTIPLY END-DIVIDE NUMERIC ALPHABETIC POSITIVE NEGATIVE ORGANIZATION LINE SEQUENTIAL").split(" "));

export function hlCobolLine(line) {
  if (line.length > 6 && (line[6] === "*" || line[6] === "/")) return span("seq", line.slice(0, 6)) + span("c", line.slice(6));
  let out = "", rest = line;
  if (/^\d{6}/.test(line)) { out = span("seq", line.slice(0, 6)); rest = line.slice(6); }
  const re = /("(?:[^"]|"")*"?|'(?:[^']|'')*'?)|(\*>.*$)|(\b(?:PIC|PICTURE)\s+(?:IS\s+)?)(\S+?)(?=\.?(?:\s|$))|(\b\d+(?:\.\d+)?\b)|([A-Za-z][A-Za-z0-9-]*)/g;
  let i = 0, m, first = true;
  while ((m = re.exec(rest))) {
    out += esc(rest.slice(i, m.index));
    if (m[1]) out += span("s", m[1]);
    else if (m[2]) out += span("c", m[2]);
    else if (m[3]) out += span("k", m[3].trimEnd()) + esc(m[3].slice(m[3].trimEnd().length)) + span("p", m[4]);
    else if (m[5]) out += span(first && /^\s*$/.test(rest.slice(0, m.index)) ? "m" : "n", m[5]);
    else if (m[6]) out += COBOL_KW.has(m[6].toUpperCase()) ? span("k", m[6]) : esc(m[6]);
    first = false;
    i = re.lastIndex;
  }
  return out + esc(rest.slice(i));
}

const RUST_KW = new Set(("fn let mut if else match loop while for in return break continue struct impl pub use " +
  "self Self as ref move const static enum trait where true false Some None Ok Err").split(" "));
const RUST_TY = new Set("usize i64 i32 i128 u8 u32 u64 f64 bool String str Vec Option char HashMap".split(" "));
export function hlRust(src) {
  const re = /(\/\/.*$)|("(?:\\.|[^"\\])*")|('(?:\\.|[^'\\])')|('[A-Za-z_]\w*)|(\b\d[\d_]*(?:\.\d+)?(?:[iuf](?:8|16|32|64|128|size))?\b)|([A-Za-z_]\w*!)|([A-Za-z_]\w*)/gm;
  let out = "", i = 0, m;
  while ((m = re.exec(src))) {
    out += esc(src.slice(i, m.index));
    if (m[1]) out += span("c", m[1]);
    else if (m[2] || m[3]) out += span("s", m[2] || m[3]);
    else if (m[4]) out += span("m", m[4]);
    else if (m[5]) out += span("n", m[5]);
    else if (m[6]) out += span("p", m[6]);
    else if (m[7]) out += RUST_KW.has(m[7]) ? span("k", m[7]) : RUST_TY.has(m[7]) ? span("p", m[7]) : esc(m[7]);
    i = re.lastIndex;
  }
  return out + esc(src.slice(i));
}
