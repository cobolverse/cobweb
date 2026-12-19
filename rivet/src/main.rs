//! rivet on the command line: `rivet-run prog.rs [--files DIR] [--stdin FILE]`.
//! Prints the program's stdout and stderr and exits with its exit code.
//! Files the program writes go back into DIR when one is given.

use std::collections::BTreeMap;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: rivet-run PROGRAM.rs [--files DIR] [--stdin FILE]");
        std::process::exit(2);
    }
    let src = std::fs::read_to_string(&args[1]).unwrap_or_else(|e| {
        eprintln!("rivet: {}: {}", args[1], e);
        std::process::exit(2)
    });
    let mut files = BTreeMap::new();
    let mut dir: Option<String> = None;
    let mut stdin = String::new();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--files" => {
                let d = args[i + 1].clone();
                if let Ok(rd) = std::fs::read_dir(&d) {
                    for e in rd.flatten() {
                        if let Ok(c) = std::fs::read_to_string(e.path()) {
                            files.insert(e.file_name().to_string_lossy().into_owned(), c);
                        }
                    }
                }
                dir = Some(d);
                i += 2;
            }
            "--stdin" => {
                stdin = std::fs::read_to_string(&args[i + 1]).unwrap_or_default();
                i += 2;
            }
            _ => i += 1,
        }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let r = rivet::run(&src, rivet::RunOptions { stdin, files, now, step_limit: u64::MAX });
    print!("{}", r.stdout);
    std::io::stdout().flush().ok();
    eprint!("{}", r.stderr);
    if let Some(e) = &r.error {
        eprintln!("{}", e);
    }
    if let Some(d) = dir {
        for (name, content) in &r.files {
            let _ = std::fs::write(std::path::Path::new(&d).join(name), content);
        }
    }
    std::process::exit(r.exit_code);
}
