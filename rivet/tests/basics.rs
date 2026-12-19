//! Small programs whose output rustc fixes; rivet must print the same.

fn out(src: &str) -> String {
    let r = rivet::run(src, rivet::RunOptions::default());
    assert!(r.error.is_none(), "rivet error: {:?}", r.error);
    r.stdout
}

#[test]
fn formatting_matches_rust() {
    let src = r#"
fn main() {
    println!("{:09.2}|{:+06}|{:<5}|{:>5}|{:^7}|{:.*}", 3.14159, 42, "ab", "cd", "mid", 3, 2.0f64 / 3.0);
    println!("{:?} {:?} {}", "q\"s", 1.0f64, 1.0f64);
    let w = 6;
    println!("[{:>w$}] [{:0>4}] [{:x}] [{:#b}]", 7, 9, 255, 5);
    println!("{:.2} {:.0} {:.1}", 0.125f64, 2.5f64, -0.05f64);
}
"#;
    assert_eq!(
        out(src),
        format!(
            "{:09.2}|{:+06}|{:<5}|{:>5}|{:^7}|{:.*}\n{:?} {:?} {}\n[{:>6}] [{:0>4}] [{:x}] [{:#b}]\n{:.2} {:.0} {:.1}\n",
            3.14159, 42, "ab", "cd", "mid", 3, 2.0f64 / 3.0, "q\"s", 1.0f64, 1.0f64, 7, 9, 255, 5, 0.125f64, 2.5f64, -0.05f64
        )
    );
}

#[test]
fn integer_semantics() {
    let src = r#"
fn main() {
    let a: u8 = 250;
    let b = a.wrapping_add(10);
    let c = (-7i64).rem_euclid(3);
    let d = -7i64 / 2;
    let e = (300i64 as u8, -1i64 as u32, 3.99f64 as i64, -3.99f64 as i64, 1e20f64 as i64);
    println!("{} {} {} {:?}", b, c, d, e);
    println!("{:?} {:?}", 5u32.checked_sub(6), 5i64.checked_sub(6));
}
"#;
    assert_eq!(
        out(src),
        format!(
            "{} {} {} {:?}\n{:?} {:?}\n",
            250u8.wrapping_add(10),
            (-7i64).rem_euclid(3),
            -7i64 / 2,
            (300i64 as u8, -1i64 as u32, 3.99f64 as i64, -3.99f64 as i64, 1e20f64 as i64),
            5u32.checked_sub(6),
            5i64.checked_sub(6)
        )
    );
}

#[test]
fn strings_iterators_and_structs() {
    let src = r#"
#[derive(Clone)]
struct Acc { name: String, total: i64, hist: Vec<i64> }
impl Acc {
    fn new(n: &str) -> Self { Acc { name: n.to_string(), total: 0, hist: Vec::new() } }
    fn add(&mut self, v: i64) { self.total += v; self.hist.push(v); }
}
fn main() {
    let mut a = Acc::new("x");
    for v in (1..=4).rev() { a.add(v * 10); }
    let b = a.clone();
    a.add(1);
    let s: String = "hello world".chars().filter(|c| *c != 'o').map(|c| c.to_ascii_uppercase()).collect();
    let parts: Vec<&str> = "a,b,,c".split(',').collect();
    let (l, r) = "k=v".split_once('=').unwrap();
    println!("{} {} {:?} {:?} {}", a.total, b.total, b.hist, parts, s);
    println!("{}{} {:?}", l, r, "  pad ".trim_end());
    let mut v = vec![3, 1, 2];
    v.sort_by(|x, y| y.cmp(x));
    println!("{:?} {:?}", v, v.iter().position(|&x| x == 1));
}
"#;
    assert_eq!(
        out(src),
        "101 100 [40, 30, 20, 10] [\"a\", \"b\", \"\", \"c\"] HELL WRLD\nkv \"  pad\"\n[3, 2, 1] Some(2)\n"
    );
}

#[test]
fn panics_and_exit_codes() {
    let r = rivet::run("fn main() { let v: Vec<i64> = vec![1]; println!(\"{}\", v[3]); }", rivet::RunOptions::default());
    assert_eq!(r.exit_code, 101);
    assert!(r.stderr.contains("index out of bounds"));
    let r = rivet::run("fn main() { println!(\"a\"); std::process::exit(7); }", rivet::RunOptions::default());
    assert_eq!((r.stdout.as_str(), r.exit_code), ("a\n", 7));
}

#[test]
fn files() {
    let src = r#"
fn main() {
    let _ = std::fs::write("OUT.DAT", "one\ntwo\n");
    let n = std::fs::read_to_string("OUT.DAT").map(|s| s.lines().count()).unwrap_or(0);
    let missing = std::fs::read_to_string("NOPE").is_err();
    println!("{} {}", n, missing);
}
"#;
    let r = rivet::run(src, rivet::RunOptions::default());
    assert_eq!(r.stdout, "2 true\n");
    assert_eq!(r.files.get("OUT.DAT").map(|s| s.as_str()), Some("one\ntwo\n"));
}
