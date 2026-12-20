# COBWEB

A COBOL playground that runs entirely in the browser, dressed as a 1960s
machine room: you type on a keypunch, the current line shows up as an
80-column card punched in IBM 029 code, and the output comes off green-bar
line-printer paper.

**Live: <https://cobolverse.github.io/cobweb/>**

## How a program runs

```
COBOL ──► cobfront (WebAssembly) ──► cobol2rust.py (Pyodide) ──► Rust ──► rivet (WebAssembly) ──► SYSOUT
```

1. **cobfront**, the COBOL front end that
   [cobol2rust](https://github.com/cobolverse/cobol2rust) uses on the command
   line, reads the source (COPY members included) in its WebAssembly build.
2. **cobol2rust.py** runs unchanged in [Pyodide](https://pyodide.org) and
   turns cobfront's syntax tree into a Rust program.
3. **rivet** runs that Rust. A browser can't run `rustc`, so rivet is a
   small interpreter for the Rust that cobol2rust emits, written in Rust
   and compiled to `wasm32-unknown-unknown`. Integers keep their Rust
   types and wrap the way a release build does, and number formatting goes
   through Rust's own `format!`, so `{:09.2}` prints the same digits it
   would natively.

Both steps run in Web Workers: the compiler (about 10 MB of Python, loaded
once) and the runner, which the STOP key simply terminates.

rivet is not a general Rust interpreter. It covers what both of
cobol2rust's backends emit (structs and impls, closures, iterators,
pattern matching, `format!`, `String`/`Vec`/`HashMap`, byte buffers,
atomics, `std::fs` on an in-memory disk) and stops with a message naming
anything it does not implement. A deck with several programs that CALL
each other goes through cobol2rust's machine backend, as it does on the
command line.

## What the build checks

`tools/build.sh` (run by CI on every push) fails unless:

- all of cobol2rust's golden examples, translated by cobol2rust and run by
  rivet, print exactly their `expected/` output, and match a `rustc -O`
  build of the same Rust;
- every example on the site prints the same thing, writes the same files
  and exits with the same status under rivet, rivet's WebAssembly build
  (under node) and `rustc`;
- rivet's own tests pass (`cargo test`).

## Layout

```
rivet/            the interpreter (Rust; cdylib for the browser, rivet-run on the command line)
site/             the page: index.html, style.css, app.js, the workers, the punch card, examples/
site/glue.py      the Python side of the page's call into cobol2rust.py
tools/build.sh    builds and checks everything into dist/
tools/pins.env    the cobol2rust commit the site ships
tools/test_goldens.py   cobol2rust's golden suite through rivet
tools/test_examples.py  the site's examples through rivet, rivet.wasm and rustc
```

## Building

```console
$ tools/build.sh                     # needs cargo, python3, node 18+
$ python3 -m http.server -d dist     # then open http://localhost:8000
```

To try rivet on its own:

```console
$ python3 cobol2rust.py prog.cbl -o prog.rs
$ cargo run --release --manifest-path rivet/Cargo.toml --bin rivet-run -- prog.rs
```

To move the site to a newer cobol2rust, change `COBOL2RUST_REV` in
`tools/pins.env`; cobfront follows the commit cobol2rust pins.

## Datasets

Files a program writes land in the DATASETS tab and stay in the browser's
local storage, so the next run can read them. Edit them there to feed a
program new input. A dataset named `NAME.cpy` is a COPY member.
