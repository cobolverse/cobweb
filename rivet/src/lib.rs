//! rivet: a small interpreter for the Rust that cobol2rust emits, so that
//! COBOL compiled to Rust can run in a browser without rustc.

pub mod ast;
pub mod builtins;
pub mod format;
pub mod interp;
pub mod lexer;
pub mod parser;
pub mod value;

use std::collections::BTreeMap;

pub struct RunResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    /// set when the program could not be run at all (parse error, or a Rust
    /// feature rivet does not implement)
    pub error: Option<String>,
    pub files: BTreeMap<String, String>,
    pub steps: u64,
}

pub struct RunOptions {
    pub stdin: String,
    pub files: BTreeMap<String, String>,
    /// seconds since the Unix epoch, for SystemTime::now()
    pub now: f64,
    pub step_limit: u64,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions { stdin: String::new(), files: BTreeMap::new(), now: 0.0, step_limit: u64::MAX }
    }
}

pub fn run(src: &str, opts: RunOptions) -> RunResult {
    let fail = |e: String, files: BTreeMap<String, String>| RunResult {
        stdout: String::new(),
        stderr: String::new(),
        exit_code: 1,
        error: Some(e),
        files,
        steps: 0,
    };
    let toks = match lexer::lex(src) {
        Ok(t) => t,
        Err(e) => return fail(format!("rivet: {}", e), opts.files),
    };
    let items = match parser::Parser::new(toks).parse_file() {
        Ok(i) => i,
        Err(e) => return fail(format!("rivet: {}", e), opts.files),
    };
    let mut it = interp::Interp::new(items);
    it.stdin = opts.stdin.lines().map(|s| s.to_string()).collect();
    it.files = opts.files;
    it.now = opts.now;
    it.step_limit = opts.step_limit;
    let r = it.run_main();
    let (code, error) = match r {
        Ok(_) => (0, None),
        Err(interp::Ctrl::Exit(c)) => (c, None),
        Err(interp::Ctrl::Panic(m)) => {
            it.stderr.push_str(&format!("thread 'main' panicked:\n{}\n", m));
            (101, None)
        }
        Err(interp::Ctrl::Error(m)) => (1, Some(format!("rivet: {}", m))),
        Err(interp::Ctrl::Return(_)) => (0, None),
        Err(interp::Ctrl::Break(..)) | Err(interp::Ctrl::Continue(_)) => (1, Some("rivet: break outside a loop".into())),
    };
    RunResult { stdout: it.stdout, stderr: it.stderr, exit_code: code, error, files: it.files, steps: it.steps }
}

// ---------- WebAssembly interface ----------
//
// One request in, one reply out, over linear memory. Both are a list of
// byte strings, each a little-endian u32 length followed by its bytes.
// Request: source, stdin, now (decimal text), then name/content pairs of
// input files. Reply: exit code (decimal text), stdout, stderr, error
// ("" when none), steps, then name/content pairs of the files afterwards.

static mut OUT: Vec<u8> = Vec::new();

#[no_mangle]
pub extern "C" fn rv_alloc(n: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(n);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

fn decode(buf: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 <= buf.len() {
        let n = u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as usize;
        i += 4;
        let end = (i + n).min(buf.len());
        out.push(String::from_utf8_lossy(&buf[i..end]).into_owned());
        i = end;
    }
    out
}

fn encode(parts: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in parts {
        out.extend_from_slice(&(p.len() as u32).to_le_bytes());
        out.extend_from_slice(p.as_bytes());
    }
    out
}

/// # Safety
/// `p` must point to `n` bytes written by the caller into memory from rv_alloc.
#[no_mangle]
pub unsafe extern "C" fn rv_run(p: *mut u8, n: usize) {
    let buf = Vec::from_raw_parts(p, n, n);
    let parts = decode(&buf);
    let get = |i: usize| parts.get(i).cloned().unwrap_or_default();
    let mut files = BTreeMap::new();
    let mut k = 3;
    while k + 1 < parts.len() {
        files.insert(parts[k].clone(), parts[k + 1].clone());
        k += 2;
    }
    let opts = RunOptions { stdin: get(1), files, now: get(2).parse().unwrap_or(0.0), step_limit: u64::MAX };
    let r = run(&get(0), opts);
    let code = r.exit_code.to_string();
    let steps = r.steps.to_string();
    let err = r.error.unwrap_or_default();
    let mut v: Vec<&str> = vec![&code, &r.stdout, &r.stderr, &err, &steps];
    for (name, content) in &r.files {
        v.push(name);
        v.push(content);
    }
    let out = encode(&v);
    #[allow(static_mut_refs)]
    {
        OUT = out;
    }
}

#[no_mangle]
pub extern "C" fn rv_out_ptr() -> *const u8 {
    #[allow(static_mut_refs)]
    unsafe {
        OUT.as_ptr()
    }
}

#[no_mangle]
pub extern "C" fn rv_out_len() -> usize {
    #[allow(static_mut_refs)]
    unsafe {
        OUT.len()
    }
}
