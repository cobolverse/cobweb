//! Tokens of the Rust subset that cobol2rust emits.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Lifetime(String),
    Int(u128, Option<String>),
    Float(f64, Option<String>),
    Str(String),
    Char(char),
    Byte(u8),
    Punct(&'static str),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub line: u32,
}

const PUNCTS: &[&str] = &[
    "<<=", ">>=", "...", "..=", "::", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=",
    "/=", "%=", "^=", "&=", "|=", "<<", ">>", "..", "+", "-", "*", "/", "%", "^", "!", "&", "|", "=",
    "<", ">", "@", ".", ",", ";", ":", "#", "$", "?", "{", "}", "[", "]", "(", ")",
];

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let cs: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut line = 1u32;
    let mut out = Vec::new();
    let n = cs.len();
    while i < n {
        let c = cs[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < n && cs[i + 1] == '/' {
            while i < n && cs[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < n && cs[i + 1] == '*' {
            let mut depth = 0;
            while i < n {
                if cs[i] == '/' && i + 1 < n && cs[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if cs[i] == '*' && i + 1 < n && cs[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if cs[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            continue;
        }
        let start_line = line;
        // byte literals b'x' and byte strings b"..."
        if c == 'b' && i + 1 < n && cs[i + 1] == '\'' {
            let (ch, j) = read_char_lit(&cs, i + 2)?;
            out.push(Token { tok: Tok::Byte(ch as u32 as u8), line });
            i = j;
            continue;
        }
        if c == 'b' && i + 1 < n && cs[i + 1] == '"' {
            let (s, j, nl) = read_str(&cs, i + 2)?;
            line += nl;
            // a byte string becomes an array of bytes; represented as Str with marker
            out.push(Token { tok: Tok::Ident("__bytestr".into()), line: start_line });
            out.push(Token { tok: Tok::Str(s), line: start_line });
            i = j;
            continue;
        }
        if c == 'r' && i + 1 < n && (cs[i + 1] == '"' || cs[i + 1] == '#') {
            // raw string
            let mut j = i + 1;
            let mut hashes = 0;
            while j < n && cs[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < n && cs[j] == '"' {
                j += 1;
                let mut s = String::new();
                loop {
                    if j >= n {
                        return Err(format!("line {}: unterminated raw string", line));
                    }
                    if cs[j] == '"' {
                        let mut k = 0;
                        while k < hashes && j + 1 + k < n && cs[j + 1 + k] == '#' {
                            k += 1;
                        }
                        if k == hashes {
                            j += 1 + hashes;
                            break;
                        }
                    }
                    if cs[j] == '\n' {
                        line += 1;
                    }
                    s.push(cs[j]);
                    j += 1;
                }
                out.push(Token { tok: Tok::Str(s), line: start_line });
                i = j;
                continue;
            }
        }
        if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < n && (cs[j].is_alphanumeric() || cs[j] == '_') {
                j += 1;
            }
            let w: String = cs[i..j].iter().collect();
            out.push(Token { tok: Tok::Ident(w), line });
            i = j;
            continue;
        }
        if c.is_ascii_digit() {
            let (t, j) = read_number(&cs, i)?;
            out.push(Token { tok: t, line });
            i = j;
            continue;
        }
        if c == '"' {
            let (s, j, nl) = read_str(&cs, i + 1)?;
            line += nl;
            out.push(Token { tok: Tok::Str(s), line: start_line });
            i = j;
            continue;
        }
        if c == '\'' {
            // char literal or lifetime/label
            if i + 2 < n && cs[i + 1] != '\\' && cs[i + 2] == '\'' {
                out.push(Token { tok: Tok::Char(cs[i + 1]), line });
                i += 3;
                continue;
            }
            if i + 1 < n && cs[i + 1] == '\\' {
                let (ch, j) = read_char_lit(&cs, i + 1)?;
                out.push(Token { tok: Tok::Char(ch), line });
                i = j;
                continue;
            }
            let mut j = i + 1;
            while j < n && (cs[j].is_alphanumeric() || cs[j] == '_') {
                j += 1;
            }
            let w: String = cs[i + 1..j].iter().collect();
            out.push(Token { tok: Tok::Lifetime(w), line });
            i = j;
            continue;
        }
        let mut matched = false;
        for p in PUNCTS {
            let pl = p.len();
            if i + pl <= n && cs[i..i + pl].iter().copied().eq(p.chars()) {
                out.push(Token { tok: Tok::Punct(p), line });
                i += pl;
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(format!("line {}: unexpected character {:?}", line, c));
        }
    }
    out.push(Token { tok: Tok::Eof, line });
    Ok(out)
}

fn read_escape(cs: &[char], i: usize) -> Result<(char, usize), String> {
    // cs[i] is the char after the backslash
    let c = cs.get(i).copied().ok_or("bad escape")?;
    Ok(match c {
        'n' => ('\n', i + 1),
        't' => ('\t', i + 1),
        'r' => ('\r', i + 1),
        '0' => ('\0', i + 1),
        '\\' => ('\\', i + 1),
        '\'' => ('\'', i + 1),
        '"' => ('"', i + 1),
        'x' => {
            let h: String = cs[i + 1..i + 3].iter().collect();
            let v = u32::from_str_radix(&h, 16).map_err(|e| e.to_string())?;
            (char::from_u32(v).ok_or("bad \\x")?, i + 3)
        }
        'u' => {
            // \u{XXXX}
            let mut j = i + 2;
            let mut h = String::new();
            while j < cs.len() && cs[j] != '}' {
                h.push(cs[j]);
                j += 1;
            }
            let v = u32::from_str_radix(&h, 16).map_err(|e| e.to_string())?;
            (char::from_u32(v).ok_or("bad \\u")?, j + 1)
        }
        _ => return Err(format!("unknown escape \\{}", c)),
    })
}

fn read_char_lit(cs: &[char], i: usize) -> Result<(char, usize), String> {
    // i points at the opening quote's following char... we accept either form
    let mut i = i;
    if cs.get(i) == Some(&'\'') {
        i += 1;
    }
    let (ch, j) = if cs.get(i) == Some(&'\\') { read_escape(cs, i + 1)? } else { (cs[i], i + 1) };
    if cs.get(j) != Some(&'\'') {
        return Err("unterminated char literal".into());
    }
    Ok((ch, j + 1))
}

fn read_str(cs: &[char], mut i: usize) -> Result<(String, usize, u32), String> {
    let mut s = String::new();
    let mut nl = 0;
    loop {
        if i >= cs.len() {
            return Err("unterminated string".into());
        }
        let c = cs[i];
        if c == '"' {
            return Ok((s, i + 1, nl));
        }
        if c == '\\' {
            if cs.get(i + 1) == Some(&'\n') {
                // line continuation: skip newline and leading whitespace
                nl += 1;
                i += 2;
                while i < cs.len() && cs[i].is_whitespace() {
                    if cs[i] == '\n' {
                        nl += 1;
                    }
                    i += 1;
                }
                continue;
            }
            let (ch, j) = read_escape(cs, i + 1)?;
            s.push(ch);
            i = j;
            continue;
        }
        if c == '\n' {
            nl += 1;
        }
        s.push(c);
        i += 1;
    }
}

const SUFFIXES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64",
];

fn read_number(cs: &[char], i: usize) -> Result<(Tok, usize), String> {
    let n = cs.len();
    let mut j = i;
    let mut radix = 10;
    if cs[i] == '0' && i + 1 < n && matches!(cs[i + 1], 'x' | 'o' | 'b') {
        radix = match cs[i + 1] {
            'x' => 16,
            'o' => 8,
            _ => 2,
        };
        j += 2;
        let st = j;
        while j < n && (cs[j].is_digit(radix) || cs[j] == '_') {
            j += 1;
        }
        let digits: String = cs[st..j].iter().filter(|c| **c != '_').collect();
        let v = u128::from_str_radix(&digits, radix).map_err(|e| e.to_string())?;
        let (suf, k) = read_suffix(cs, j);
        return Ok((Tok::Int(v, suf), k));
    }
    let _ = radix;
    while j < n && (cs[j].is_ascii_digit() || cs[j] == '_') {
        j += 1;
    }
    let mut is_float = false;
    // fraction: '.' followed by digit (not '..' and not '.method')
    if j + 1 < n && cs[j] == '.' && cs[j + 1].is_ascii_digit() {
        is_float = true;
        j += 1;
        while j < n && (cs[j].is_ascii_digit() || cs[j] == '_') {
            j += 1;
        }
    } else if j + 1 < n && cs[j] == '.' && !(cs[j + 1] == '.' || cs[j + 1].is_alphabetic() || cs[j + 1] == '_') {
        // "1." form
        is_float = true;
        j += 1;
    } else if j + 1 == n && j < n && cs[j] == '.' {
        is_float = true;
        j += 1;
    }
    if j < n && (cs[j] == 'e' || cs[j] == 'E') {
        let mut k = j + 1;
        if k < n && (cs[k] == '+' || cs[k] == '-') {
            k += 1;
        }
        if k < n && cs[k].is_ascii_digit() {
            is_float = true;
            j = k;
            while j < n && (cs[j].is_ascii_digit() || cs[j] == '_') {
                j += 1;
            }
        }
    }
    let text: String = cs[i..j].iter().filter(|c| **c != '_').collect();
    let (suf, k) = read_suffix(cs, j);
    if is_float || matches!(suf.as_deref(), Some("f32") | Some("f64")) {
        let v: f64 = text.parse().map_err(|e: std::num::ParseFloatError| e.to_string())?;
        Ok((Tok::Float(v, suf), k))
    } else {
        let v: u128 = text.parse().map_err(|e: std::num::ParseIntError| e.to_string())?;
        Ok((Tok::Int(v, suf), k))
    }
}

fn read_suffix(cs: &[char], j: usize) -> (Option<String>, usize) {
    for s in SUFFIXES {
        let l = s.len();
        if j + l <= cs.len() && cs[j..j + l].iter().copied().eq(s.chars()) {
            let after = cs.get(j + l);
            if after.map_or(true, |c| !(c.is_alphanumeric() || *c == '_')) {
                return (Some(s.to_string()), j + l);
            }
        }
    }
    (None, j)
}
