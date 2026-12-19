//! `format!` and friends, with Rust's own formatting for numbers so the
//! digits match what a native build prints.

use crate::ast::FmtSpec;
use crate::value::*;

fn debug_str(v: &Value) -> String {
    match deref(v.clone()) {
        Value::Str(s) => format!("{:?}", s.borrow().as_str()),
        Value::Char(c) => format!("{:?}", c),
        Value::Float(f) => format!("{:?}", f),
        Value::Int(i, _) => i.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Unit => "()".into(),
        Value::Tuple(t) => {
            let parts: Vec<String> = t.iter().map(debug_str).collect();
            if parts.len() == 1 {
                format!("({},)", parts[0])
            } else {
                format!("({})", parts.join(", "))
            }
        }
        Value::Variant(n, p) => {
            if p.is_empty() || &*n == "None" {
                n.to_string()
            } else {
                let parts: Vec<String> = p.iter().map(debug_str).collect();
                format!("{}({})", n, parts.join(", "))
            }
        }
        Value::Struct(sv) => {
            let b = sv.borrow();
            let parts: Vec<String> =
                b.def.fields.iter().zip(b.fields.iter()).map(|((n, _), v)| format!("{}: {}", n, debug_str(v))).collect();
            format!("{} {{ {} }}", b.def.name, parts.join(", "))
        }
        Value::Map(m) => {
            let parts: Vec<String> =
                m.borrow().iter().map(|(k, v)| format!("{}: {}", debug_str(k), debug_str(v))).collect();
            format!("{{{}}}", parts.join(", "))
        }
        Value::ErrVal(e) => format!("{:?}", e.as_str()),
        v => match vec_items(&v) {
            Some(items) => {
                let parts: Vec<String> = items.iter().map(debug_str).collect();
                format!("[{}]", parts.join(", "))
            }
            None => format!("<{}>", v.type_name()),
        },
    }
}

pub fn display_str(v: &Value) -> Result<String, String> {
    Ok(match deref(v.clone()) {
        Value::Str(s) => s.borrow().clone(),
        Value::Char(c) => c.to_string(),
        Value::Float(f) => format!("{}", f),
        Value::Int(i, _) => i.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::ErrVal(e) => e.to_string(),
        Value::Time(t) => format!("{}s", t),
        v => return Err(format!("a {} cannot be shown with {{}}", v.type_name())),
    })
}

/// Format one argument. `prec` and `width` are already resolved.
pub fn format_one(v: &Value, sp: &FmtSpec, width: Option<usize>, prec: Option<usize>) -> Result<String, String> {
    let v = deref(v.clone());
    let numeric = matches!(v, Value::Int(..) | Value::Float(_));
    let mut body: String;
    if sp.debug && !numeric {
        body = debug_str(&v);
        if let Some(p) = prec {
            let _ = p;
        }
    } else {
        match &v {
            Value::Float(f) => {
                body = match (prec, sp.plus) {
                    (Some(p), false) => format!("{:.*}", p, f),
                    (Some(p), true) => format!("{:+.*}", p, f),
                    (None, false) => {
                        if sp.debug {
                            format!("{:?}", f)
                        } else {
                            format!("{}", f)
                        }
                    }
                    (None, true) => {
                        if sp.debug {
                            format!("{:+?}", f)
                        } else {
                            format!("{:+}", f)
                        }
                    }
                };
                if let Some(h) = sp.hex {
                    if h == 'e' {
                        body = match prec {
                            Some(p) => format!("{:.*e}", p, f),
                            None => format!("{:e}", f),
                        };
                    } else if h == 'E' {
                        body = match prec {
                            Some(p) => format!("{:.*E}", p, f),
                            None => format!("{:E}", f),
                        };
                    }
                }
            }
            Value::Int(i, t) => {
                body = match sp.hex {
                    Some(h) => {
                        let u: u128 = if *i < 0 {
                            let bits = t.bits();
                            if bits == 128 {
                                *i as u128
                            } else {
                                (*i as u128) & ((1u128 << bits) - 1)
                            }
                        } else {
                            *i as u128
                        };
                        let digits = match h {
                            'x' => format!("{:x}", u),
                            'X' => format!("{:X}", u),
                            'o' => format!("{:o}", u),
                            'b' => format!("{:b}", u),
                            'e' => format!("{:e}", *i as f64),
                            _ => format!("{:E}", *i as f64),
                        };
                        if sp.alt {
                            let pre = match h {
                                'x' | 'X' => "0x",
                                'o' => "0o",
                                'b' => "0b",
                                _ => "",
                            };
                            format!("{}{}", pre, digits)
                        } else {
                            digits
                        }
                    }
                    None => {
                        if sp.plus && *i >= 0 {
                            format!("+{}", i)
                        } else {
                            i.to_string()
                        }
                    }
                };
            }
            _ => {
                body = display_str(&v)?;
                if let Some(p) = prec {
                    // precision truncates strings
                    body = body.chars().take(p).collect();
                }
            }
        }
    }
    let w = match width {
        Some(w) => w,
        None => return Ok(body),
    };
    let len = body.chars().count();
    if len >= w {
        return Ok(body);
    }
    let pad = w - len;
    if sp.zero && numeric {
        // sign-aware zero padding
        let (sign, rest) = if body.starts_with('-') || body.starts_with('+') {
            body.split_at(1)
        } else {
            ("", body.as_str())
        };
        let (pre, digits) = if rest.starts_with("0x") || rest.starts_with("0o") || rest.starts_with("0b") {
            rest.split_at(2)
        } else {
            ("", rest)
        };
        return Ok(format!("{}{}{}{}", sign, pre, "0".repeat(pad), digits));
    }
    let fill = sp.fill.unwrap_or(' ').to_string();
    let align = sp.align.unwrap_or(if numeric { '>' } else { '<' });
    Ok(match align {
        '<' => format!("{}{}", body, fill.repeat(pad)),
        '>' => format!("{}{}", fill.repeat(pad), body),
        _ => {
            let l = pad / 2;
            format!("{}{}{}", fill.repeat(l), body, fill.repeat(pad - l))
        }
    })
}
