# The page's link to cobol2rust.py, which runs unchanged in Pyodide.
# Nothing here translates COBOL: it hands the text (or cobfront's syntax
# tree for it) to the compiler and turns its errors into a reply.
import json
import os
import tempfile

import cobol2rust


def first_error(doc):
    errs = [d for d in (doc.get("diagnostics") or [])
            if d.get("severity", "error") == "error"]
    if not errs:
        return None
    e = errs[0]
    line = (e.get("pos") or {}).get("line")
    return fail("%s%s" % ("line %s: " % line if line else "",
                          e.get("message", "syntax error")), line)


def machine_options(src):
    """cobc -f flags on the first line, as cobol2rust reads them from a file."""
    with tempfile.NamedTemporaryFile("w", suffix=".cbl", delete=False) as f:
        f.write(src.split("\n", 1)[0] + "\n")
    try:
        return cobol2rust.machine_file_options(f.name)
    finally:
        os.unlink(f.name)


def translate(src, copies=None, ast=None, ast_plain=None):
    """COBOL source -> {"ok", "rust", "program", "error", "line", "backend"}.

    ast is cobfront's JSON reply for src with cobol2rust's extensions (the
    browser build of the front end the command line uses); without it the
    built-in parser reads src. ast_plain, cobfront's reply without the
    extensions, is given when src holds several programs: those go through
    the machine backend, as `cobol2rust a.cbl --backend machine` would.
    copies maps COPY member names to their text."""
    try:
        if ast_plain is not None:
            doc = json.loads(ast_plain)
            bad = first_error(doc)
            if bad:
                return bad
            opts = machine_options(src)
            for p in doc.get("programs") or []:
                p["_opts"] = opts
            rust = cobol2rust.machine_generate(doc)
            prog = (doc.get("programs") or [{}])[0].get("name") or "PROGRAM"
            return {"ok": True, "rust": rust, "program": prog, "error": "",
                    "line": None, "backend": "machine"}
        if ast is not None:
            doc = json.loads(ast)
            bad = first_error(doc)
            if bad:
                return bad
            rust, prog = cobol2rust.compile_json(doc, "PROGRAM")
        else:
            with tempfile.TemporaryDirectory() as d:
                os.makedirs(os.path.join(d, "copy"))
                for name, text in (copies or {}).items():
                    with open(os.path.join(d, "copy", name + ".cbl"), "w") as f:
                        f.write(text)
                src = cobol2rust.expand_copies(src, d)
                rust, prog = cobol2rust.compile_file(src, "PROGRAM")
        return {"ok": True, "rust": rust, "program": prog or "", "error": "",
                "line": None, "backend": "classic"}
    except cobol2rust.CobolError as e:
        msg = str(e)
        line = None
        if msg.startswith("line "):
            try:
                line = int(msg[5:].split(":")[0])
            except ValueError:
                pass
        return fail(msg, line)
    except Exception as e:  # a crash is a compiler bug, not a user error
        return fail("internal compiler error (please report it): %s: %s"
                    % (type(e).__name__, e), None)


def fail(msg, line):
    return {"ok": False, "rust": "", "program": "", "error": msg, "line": line}
