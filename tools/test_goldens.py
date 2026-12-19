#!/usr/bin/env python3
"""Run cobol2rust's golden suite through rivet instead of rustc.

    python tools/test_goldens.py COBOL2RUST_CHECKOUT [name ...] [--rustc]

Every examples/*.cbl (and examples/machine/*.cbl) is translated with that
checkout's cobol2rust.py, the Rust is run by rivet (target/release/rivet),
and stdout and the exit status are compared with expected/. With --rustc,
each program is also built with rustc and both runs must agree exactly
(stdout, stderr's first line aside, and exit status).
"""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
RIVET = os.path.join(HERE, "..", "rivet", "target", "release", "rivet-run")


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    use_rustc = "--rustc" in sys.argv
    root = os.path.abspath(args[0])
    names = args[1:]
    ex = os.path.join(root, "examples")
    if not names:
        names = sorted(f[:-4] for f in os.listdir(ex) if f.endswith(".cbl"))
        mdir = os.path.join(ex, "machine")
        if os.path.isdir(mdir):
            names += sorted("machine/" + f[:-4] for f in os.listdir(mdir) if f.endswith(".cbl"))
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for n in names:
            rs = os.path.join(tmp, n.replace("/", "_") + ".rs")
            cmd = [sys.executable, os.path.join(root, "cobol2rust.py"), os.path.join(ex, n + ".cbl"), "-o", rs]
            if n.startswith("machine/"):
                cmd += ["--backend", "machine"]
            r = subprocess.run(cmd, capture_output=True, text=True, cwd=root)
            if r.returncode != 0:
                print(f"[ SKIP] {n}: cobol2rust: {(r.stdout + r.stderr).strip()[:200]}")
                bad += 1
                continue
            run_dir = os.path.join(tmp, "run_" + n.replace("/", "_"))
            os.makedirs(os.path.join(run_dir, "build"))
            r = subprocess.run([RIVET, rs], capture_output=True, text=True, timeout=120)
            exp = os.path.join(root, "expected", n + ".txt")
            want = open(exp, newline="").read() if os.path.exists(exp) else None
            rcf = os.path.join(root, "expected", n + ".rc")
            want_rc = int(open(rcf).read().strip()) if os.path.exists(rcf) else None
            status = "PASS"
            msg = ""
            if want is None:
                status, msg = "NOEXP", ""
            elif r.stdout != want:
                status = "DIFF"
                msg = f"stderr: {r.stderr.strip()[:400]}\n" + first_diff(r.stdout, want)
            elif want_rc is not None and r.returncode != want_rc:
                status, msg = "DIFF", f"exit {r.returncode}, want {want_rc}"
            if use_rustc and status == "PASS":
                exe = rs[:-3]
                c = subprocess.run(["rustc", "-O", "-A", "warnings", rs, "-o", exe], capture_output=True, text=True)
                if c.returncode == 0:
                    nat = subprocess.run([exe], capture_output=True, text=True, timeout=60, cwd=run_dir)
                    if nat.stdout != r.stdout or nat.returncode != r.returncode:
                        status, msg = "NATIV", f"native exit {nat.returncode}, rivet {r.returncode}"
            if status not in ("PASS",):
                bad += 1
            print(f"[{status:>5}] {n}" + (("\n" + "\n".join("        " + l for l in msg.splitlines())) if msg else ""))
    print(f"\n{len(names) - bad}/{len(names)} passed")
    sys.exit(1 if bad else 0)


def first_diff(got, want):
    g = got.splitlines()
    w = want.splitlines()
    for i in range(max(len(g), len(w))):
        a = g[i] if i < len(g) else "<missing>"
        b = w[i] if i < len(w) else "<missing>"
        if a != b:
            return f"line {i + 1}:\n  got:  {a!r}\n  want: {b!r}"
    return "trailing newline differs"


if __name__ == "__main__":
    main()
