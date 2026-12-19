#!/usr/bin/env python3
"""Run every example on the site three ways and require the same result.

    python tools/test_examples.py COBOL2RUST_CHECKOUT

Each site/examples/*.cbl is compiled by that checkout's cobol2rust.py, then
run by rivet natively, by rivet's WebAssembly build under node, and as a
rustc-built binary. stdout, the files written and the exit status must
match across all three.
"""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
RIVET = os.path.join(ROOT, "rivet", "target", "release", "rivet-run")
WASM = os.path.join(ROOT, "rivet", "target", "wasm32-unknown-unknown", "release", "rivet.wasm")


def run(cmd, cwd):
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=cwd, timeout=300)
    files = {f: open(os.path.join(cwd, f)).read() for f in sorted(os.listdir(cwd)) if not f.endswith((".rs", ".bin"))}
    return r.stdout, r.returncode, files


def main():
    c2r = os.path.abspath(sys.argv[1])
    ex = os.path.join(ROOT, "site", "examples")
    bad = 0
    names = sorted(f for f in os.listdir(ex) if f.endswith(".cbl"))
    with tempfile.TemporaryDirectory() as tmp:
        for f in names:
            n = f[:-4]
            d = os.path.join(tmp, n)
            os.makedirs(d)
            rs = os.path.join(tmp, n + ".rs")
            r = subprocess.run([sys.executable, os.path.join(c2r, "cobol2rust.py"), os.path.join(ex, f), "-o", rs],
                               capture_output=True, text=True)
            if r.returncode != 0:
                print(f"[FAIL] {n}: cobol2rust: {(r.stdout + r.stderr).strip()}")
                bad += 1
                continue
            results = {}
            for how in ("rivet", "wasm", "rustc"):
                wd = os.path.join(d, how)
                os.makedirs(wd)
                if how == "rivet":
                    results[how] = run([RIVET, rs, "--files", wd], wd)
                elif how == "wasm":
                    # the wasm runner keeps files in memory; compare stdout and status only
                    out, rc, _ = run(["node", os.path.join(HERE, "run_wasm.mjs"), WASM, rs], wd)
                    results[how] = (out, rc, None)
                else:
                    exe = os.path.join(tmp, n + ".bin")
                    c = subprocess.run(["rustc", "-O", "-A", "warnings", rs, "-o", exe], capture_output=True, text=True)
                    if c.returncode != 0:
                        print(f"[FAIL] {n}: rustc: {c.stderr[:300]}")
                        bad += 1
                        break
                    results[how] = run([exe], wd)
            if len(results) < 3:
                continue
            base = results["rustc"]
            ok = all(results[h][0] == base[0] and results[h][1] == base[1] for h in results)
            ok = ok and results["rivet"][2] == base[2]
            if not ok:
                bad += 1
                print(f"[DIFF] {n}")
                for h, (o, c, fs) in results.items():
                    print(f"   {h}: rc={c} lines={len(o.splitlines())} files={sorted(fs) if fs is not None else '-'}")
            else:
                print(f"[ OK ] {n}")
    print(f"\n{len(names) - bad}/{len(names)} examples agree across rivet, rivet.wasm and rustc")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
