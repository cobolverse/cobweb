#!/bin/bash
# Build the site into dist/ and check it.
#
#   tools/build.sh            # build and test
#
# 1. fetches cobol2rust at the commit in tools/pins.env and builds the
#    cobfront it pins, for WebAssembly
# 2. builds rivet natively and for WebAssembly
# 3. runs cobol2rust's golden suite through rivet, and every example on the
#    site through rivet (native and WebAssembly) and through rustc: all must
#    agree, or the build fails
# 4. grades every lesson's solution, starter and wrong answers, with GnuCOBOL
#    as the reference when cobc is installed
# 5. assembles dist/
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
. tools/pins.env
mkdir -p build
c2r=build/cobol2rust
if [ ! -d "$c2r/.git" ]; then
  git clone --quiet https://github.com/cobolverse/cobol2rust "$c2r"
fi
if ! git -C "$c2r" cat-file -e "$COBOL2RUST_REV^{commit}" 2>/dev/null; then
  git -C "$c2r" fetch --quiet origin "$COBOL2RUST_REV"
fi
git -C "$c2r" -c advice.detachedHead=false checkout --quiet "$COBOL2RUST_REV"
"$c2r/tools/get-cobfront.sh" --wasm

rustup target list --installed | grep -q wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown
cargo build --release --manifest-path rivet/Cargo.toml
cargo test --release --manifest-path rivet/Cargo.toml --quiet
cargo build --release --lib --target wasm32-unknown-unknown --manifest-path rivet/Cargo.toml

python3 tools/test_goldens.py "$c2r" --rustc | tee build/goldens.txt
python3 tools/test_examples.py "$c2r"
# GnuCOBOL is the lessons' reference; without it, trust the committed outputs
if command -v cobc >/dev/null; then node tools/test_lessons.mjs "$c2r"; else node tools/test_lessons.mjs "$c2r" --no-cobc; fi

rm -rf dist
mkdir -p dist/py dist/wasm dist/examples
cp site/*.html site/*.css site/*.js dist/
cp site/examples/* dist/examples/
cp -r site/lessons dist/lessons
cp site/glue.py dist/py/glue.py
cp "$c2r/cobol2rust.py" dist/py/cobol2rust.py
cp "$c2r/build/cobfront/web/wasm/target/wasm32-unknown-unknown/release/cobfront_web.wasm" dist/wasm/cobfront.wasm
cp rivet/target/wasm32-unknown-unknown/release/rivet.wasm dist/wasm/rivet.wasm
cobfront_rev=$(sed -n 's/.*rev = "\([0-9a-f]*\)".*/\1/p' "$c2r/tools/cobfront/Cargo.toml")
goldens=$(tail -1 build/goldens.txt)
python3 - "$COBOL2RUST_REV" "$cobfront_rev" "$(git rev-parse HEAD 2>/dev/null || echo unknown)" "$goldens" > dist/build.json <<'PY'
import json, sys, datetime
c2r, cf, me, gold = sys.argv[1:5]
print(json.dumps({"built": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
                  "cobol2rust": c2r, "cobfront": cf, "cobweb": me, "goldens": gold}))
PY
touch dist/.nojekyll
echo "dist/ is ready: python3 -m http.server -d dist"
