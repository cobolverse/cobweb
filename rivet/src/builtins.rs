//! Calls: user functions, associated functions, and the slice of `std`
//! that generated programs use.

use crate::ast::*;
use crate::format::display_str;
use crate::interp::*;
use crate::value::*;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use crate::parser::nm;

fn to_ord(v: &Value) -> R<Ordering> {
    match deref(v.clone()) {
        Value::Variant(n, _) => Ok(match &*n {
            "Less" => Ordering::Less,
            "Equal" => Ordering::Equal,
            "Greater" => Ordering::Greater,
            _ => return rt_err("comparator did not return an Ordering"),
        }),
        _ => rt_err("comparator did not return an Ordering"),
    }
}

fn int_of(v: &Value) -> R<(i128, IT)> {
    match deref(v.clone()) {
        Value::Int(i, t) => Ok((i, t)),
        Value::Float(f) => Ok((f as i128, IT::Infer)),
        v => rt_err(format!("expected an integer, got a {}", v.type_name())),
    }
}
fn f64_of(v: &Value) -> R<f64> {
    match deref(v.clone()) {
        Value::Float(f) => Ok(f),
        Value::Int(i, _) => Ok(i as f64),
        v => rt_err(format!("expected an f64, got a {}", v.type_name())),
    }
}
fn str_of(v: &Value) -> R<String> {
    match deref(v.clone()) {
        Value::Str(s) => Ok(s.borrow().clone()),
        Value::Char(c) => Ok(c.to_string()),
        v => rt_err(format!("expected a string, got a {}", v.type_name())),
    }
}
fn char_of(v: &Value) -> R<char> {
    match deref(v.clone()) {
        Value::Char(c) => Ok(c),
        v => rt_err(format!("expected a char, got a {}", v.type_name())),
    }
}

/// a `&str` pattern argument: a char, a string, or a char predicate
enum StrPat {
    S(String),
    C(char),
    F(Value),
    Cs(Vec<char>),
}

fn str_pat(v: &Value) -> R<StrPat> {
    match deref(v.clone()) {
        Value::Str(s) => Ok(StrPat::S(s.borrow().clone())),
        Value::Char(c) => Ok(StrPat::C(c)),
        Value::Closure(_) | Value::Func(_) => Ok(StrPat::F(deref(v.clone()))),
        v => match vec_items(&v) {
            Some(items) => Ok(StrPat::Cs(items.iter().filter_map(|x| char_of(x).ok()).collect())),
            None => rt_err(format!("bad string pattern: {}", v.type_name())),
        },
    }
}

pub fn default_for(it: &Interp, t: Option<&Ty>) -> R<Value> {
    let t = match t {
        Some(t) => t.strip_ref(),
        None => return rt_err("cannot tell which default value to use here"),
    };
    match t {
        Ty::Tuple(ts) => {
            if ts.is_empty() {
                return Ok(Value::Unit);
            }
            let mut vs = Vec::new();
            for x in ts {
                vs.push(default_for(it, Some(x))?);
            }
            Ok(Value::Tuple(Rc::new(vs)))
        }
        Ty::Array(_) | Ty::Slice(_) => Ok(vecv(vec![])),
        Ty::Path(p, _) => {
            let n = &**p.last().unwrap();
            if let Some(i) = IT::from_name(n) {
                return Ok(Value::Int(0, i));
            }
            Ok(match n {
                "f64" | "f32" => Value::Float(0.0),
                "String" | "str" => s(""),
                "Vec" | "VecDeque" => vecv(vec![]),
                "bool" => Value::Bool(false),
                "char" => Value::Char('\0'),
                "Option" => none(),
                "HashMap" | "BTreeMap" => Value::Map(Rc::new(RefCell::new(vec![]))),
                _ => {
                    if let Some(def) = it.structs.get(n) {
                        let def = def.clone();
                        let mut fs = Vec::new();
                        for (_, ft) in &def.fields {
                            fs.push(default_for(it, Some(ft))?);
                        }
                        return Ok(Value::Struct(Rc::new(RefCell::new(SVal { def, fields: fs }))));
                    }
                    return rt_err(format!("no default value for {}", n));
                }
            })
        }
        _ => rt_err("cannot tell which default value to use here"),
    }
}

fn ty_named(n: &str) -> Ty {
    Ty::Path(vec![nm(n)], vec![])
}

impl Interp {
    pub fn eval_args(&mut self, args: &[Expr], hints: Option<&[(Pat, Ty)]>) -> R<Vec<Value>> {
        let mut out = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            let h = hints.and_then(|h| h.get(i)).map(|(_, t)| t);
            let v = self.eval(a, h)?;
            out.push(copy_on_move(self.coerce(v, h)));
        }
        Ok(out)
    }

    pub fn eval_call(&mut self, f: &Expr, args: &[Expr], hint: Option<&Ty>) -> R<Value> {
        if let Expr::Path(p, g) = f {
            if p.len() == 1 {
                if let Some(c) = self.lookup(&p[0]) {
                    let fv = c.borrow().clone();
                    let a = self.eval_args(args, None)?;
                    return self.call_value(&fv, a);
                }
                if let Some(fd) = self.fns.get(&p[0]).cloned() {
                    let a = self.eval_args(args, Some(&fd.params))?;
                    return self.call_fn(&fd, None, a);
                }
            }
            if p.len() >= 2 {
                let ty = self.resolve_type_name(&p[..p.len() - 1]);
                let m = p.last().unwrap();
                if let Some(fd) = self.methods.get(&(ty.clone(), m.clone())).cloned() {
                    let mut a = self.eval_args(args, None)?;
                    if fd.has_self {
                        if a.is_empty() {
                            return rt_err("method called without self");
                        }
                        let sv = a.remove(0);
                        let a: Vec<Value> = a.into_iter().zip(fd.params.iter()).map(|(v, (_, t))| self.coerce(v, Some(t))).collect();
                        return self.call_fn_in(&fd, Some(sv), a, Some(ty));
                    }
                    let a: Vec<Value> = a.into_iter().zip(fd.params.iter()).map(|(v, (_, t))| self.coerce(v, Some(t))).collect();
                    return self.call_fn_in(&fd, None, a, Some(ty));
                }
                // tuple-struct / enum variant constructors
            }
            let last = p.last().unwrap().clone();
            let name = self.resolve_type_name(p);
            if let Some(def) = self.structs.get(&name).cloned() {
                if def.tuple {
                    let mut fs = Vec::new();
                    for (a, (_, t)) in args.iter().zip(def.fields.iter()) {
                        let v = self.eval(a, Some(t))?;
                        fs.push(self.coerce(v, Some(t)));
                    }
                    return Ok(Value::Struct(Rc::new(RefCell::new(SVal { def, fields: fs }))));
                }
            }
            let hint_inner = match &*last {
                "Some" | "Ok" => hint.and_then(|h| h.generic(0)).cloned(),
                _ => None,
            };
            let mut a = Vec::with_capacity(args.len());
            for x in args {
                let v = self.eval(x, hint_inner.as_ref())?;
                a.push(copy_on_move(self.coerce(v, hint_inner.as_ref())));
            }
            return self.call_path(p, g, a, hint);
        }
        let fv = self.eval(f, None)?;
        let a = self.eval_args(args, None)?;
        self.call_value(&fv, a)
    }

    /// value of a path that is not a local variable
    pub fn eval_path(&mut self, p: &[Name], _g: &[Ty], hint: Option<&Ty>) -> R<Value> {
        let last = &**p.last().unwrap();
        if p.len() == 1 {
            if let Some(v) = self.const_cache.borrow().get(last) {
                return Ok(v.clone());
            }
            if let Some((t, e)) = self.consts.get(last).cloned() {
                let v = self.eval(&e, Some(&t))?;
                let v = self.coerce(v, Some(&t));
                self.const_cache.borrow_mut().insert(nm(last), v.clone());
                return Ok(v);
            }
            if self.fns.contains_key(last) {
                return Ok(Value::Func(Rc::new(p.to_vec())));
            }
        }
        if p.len() >= 2 {
            let ty = self.resolve_type_name(&p[..p.len() - 1]);
            if let Some(e) = self.assoc_consts.get(&(ty.clone(), nm(last))).cloned() {
                return self.eval(&e, hint);
            }
            if self.methods.contains_key(&(ty.clone(), nm(last))) {
                return Ok(Value::Func(Rc::new(vec![ty, nm(last)])));
            }
            if self.enums.get(&ty).map_or(false, |vs| vs.iter().any(|v| &**v == last)) {
                return Ok(Value::Variant(nm(last), Rc::new(vec![])));
            }
            let tyn = &*ty;
            if let Some(it) = IT::from_name(tyn) {
                match last {
                    "MAX" => return Ok(Value::Int(it.max(), it)),
                    "MIN" => return Ok(Value::Int(it.min(), it)),
                    "BITS" => return Ok(Value::Int(it.bits() as i128, IT::U32)),
                    _ => {}
                }
            }
            if tyn == "f64" || tyn == "f32" {
                let f = match last {
                    "MAX" => f64::MAX,
                    "MIN" => f64::MIN,
                    "EPSILON" => f64::EPSILON,
                    "INFINITY" => f64::INFINITY,
                    "NEG_INFINITY" => f64::NEG_INFINITY,
                    "NAN" => f64::NAN,
                    "MIN_POSITIVE" => f64::MIN_POSITIVE,
                    _ => return Ok(Value::Func(Rc::new(p.to_vec()))),
                };
                return Ok(Value::Float(f));
            }
            if tyn == "char" && last == "MAX" {
                return Ok(Value::Char(char::MAX));
            }
            if tyn == "Ordering" {
                if let "Less" | "Equal" | "Greater" = last {
                    return Ok(Value::Variant(nm(last), Rc::new(vec![])));
                }
            }
            if last == "PI" {
                return Ok(Value::Float(std::f64::consts::PI));
            }
            if last == "E" && tyn == "consts" {
                return Ok(Value::Float(std::f64::consts::E));
            }
        }
        match last {
            "None" => return Ok(none()),
            "UNIX_EPOCH" => return Ok(Value::Time(0.0)),
            "Relaxed" | "SeqCst" | "Acquire" | "Release" | "AcqRel" => return Ok(Value::Unit),
            "Less" | "Equal" | "Greater" => return Ok(Value::Variant(nm(last), Rc::new(vec![]))),
            _ => {}
        }
        // unit structs
        if let Some(def) = self.structs.get(last).cloned() {
            if def.fields.is_empty() {
                return Ok(Value::Struct(Rc::new(RefCell::new(SVal { def, fields: vec![] }))));
            }
        }
        // anything else may be a function used as a value (e.g. `.map(Some)`)
        if matches!(last, "Some" | "Ok" | "Err") || p.len() >= 2 {
            return Ok(Value::Func(Rc::new(p.to_vec())));
        }
        rt_err(format!("cannot find `{}` in this scope", p.iter().map(|s| &**s).collect::<Vec<_>>().join("::")))
    }

    pub fn call_path(&mut self, p: &[Name], g: &[Ty], a: Vec<Value>, hint: Option<&Ty>) -> R<Value> {
        // user functions reached through Value::Func
        if p.len() == 1 {
            if let Some(fd) = self.fns.get(&p[0]).cloned() {
                return self.call_fn(&fd, None, a);
            }
        }
        if p.len() == 2 {
            if let Some(fd) = self.methods.get(&(p[0].clone(), p[1].clone())).cloned() {
                let mut a = a;
                if fd.has_self {
                    let sv = a.remove(0);
                    return self.call_fn_in(&fd, Some(sv), a, Some(p[0].clone()));
                }
                return self.call_fn_in(&fd, None, a, Some(p[0].clone()));
            }
        }
        let last = &**p.last().unwrap();
        let ty = if p.len() >= 2 { &*p[p.len() - 2] } else { "" };
        let arg = |i: usize| -> R<Value> {
            a.get(i).cloned().ok_or_else(|| Ctrl::Error(format!("{}: missing argument", last)))
        };
        match (ty, last) {
            (_, "Some") => return Ok(some(arg(0)?)),
            (_, "Ok") => return Ok(ok(arg(0)?)),
            (_, "Err") => return Ok(err(arg(0)?)),
            ("String", "new") | ("String", "with_capacity") => return Ok(s("")),
            ("String", "from") | ("String", "from_str") => return Ok(string(display_str(&arg(0)?).map_err(Ctrl::Error)?)),
            ("String", "from_utf8") => {
                let items = vec_items(&deref(arg(0)?)).unwrap_or_default();
                let bytes: Vec<u8> = items.iter().map(|x| int_of(x).map(|(i, _)| i as u8)).collect::<R<_>>()?;
                return Ok(match String::from_utf8(bytes) {
                    Ok(st) => ok(string(st)),
                    Err(e) => err(Value::ErrVal(Rc::new(e.to_string()))),
                });
            }
            ("String", "from_utf8_lossy") => {
                let items = vec_items(&deref(arg(0)?)).unwrap_or_default();
                let bytes: Vec<u8> = items.iter().map(|x| int_of(x).map(|(i, _)| i as u8)).collect::<R<_>>()?;
                return Ok(string(String::from_utf8_lossy(&bytes).into_owned()));
            }
            ("Vec", "new") | ("Vec", "with_capacity") | ("VecDeque", "new") | ("VecDeque", "with_capacity") => {
                return Ok(vecv(vec![]))
            }
            ("Vec", "from") => {
                let v = deref(arg(0)?);
                return Ok(match v {
                    Value::Str(st) => vecv(st.borrow().bytes().map(|b| Value::Int(b as i128, IT::U8)).collect()),
                    v => vecv(vec_items(&v).unwrap_or_default().iter().map(|x| x.deep_clone()).collect()),
                });
            }
            ("HashMap", "new") | ("BTreeMap", "new") | ("HashMap", "with_capacity") => {
                return Ok(Value::Map(Rc::new(RefCell::new(vec![]))))
            }
            ("fs", "read_to_string") => {
                let path = str_of(&arg(0)?)?;
                return Ok(match self.files.get(&path) {
                    Some(c) => ok(s(c)),
                    None => err(Value::ErrVal(Rc::new(format!("No such file or directory (os error 2): {}", path)))),
                });
            }
            ("fs", "write") => {
                let path = str_of(&arg(0)?)?;
                let v = deref(arg(1)?);
                let content = match &v {
                    Value::Str(st) => st.borrow().clone(),
                    v => {
                        let items = vec_items(v).unwrap_or_default();
                        let bytes: Vec<u8> = items.iter().map(|x| int_of(x).map(|(i, _)| i as u8)).collect::<R<_>>()?;
                        String::from_utf8_lossy(&bytes).into_owned()
                    }
                };
                self.files.insert(path, content);
                return Ok(ok(Value::Unit));
            }
            ("fs", "remove_file") => {
                let path = str_of(&arg(0)?)?;
                return Ok(match self.files.remove(&path) {
                    Some(_) => ok(Value::Unit),
                    None => err(Value::ErrVal(Rc::new("No such file or directory (os error 2)".into()))),
                });
            }
            ("process", "exit") => {
                let (c, _) = int_of(&arg(0)?)?;
                return Err(Ctrl::Exit(c as i32));
            }
            (_, "drop") => return Ok(Value::Unit),
            ("cmp", "min") | ("", "min") => {
                let (x, y) = (arg(0)?, arg(1)?);
                return Ok(if value_cmp(&y, &x) == Some(Ordering::Less) { y } else { x });
            }
            ("cmp", "max") | ("", "max") => {
                let (x, y) = (arg(0)?, arg(1)?);
                return Ok(if value_cmp(&y, &x) == Some(Ordering::Less) { x } else { y });
            }
            ("mem", "swap") => {
                if let (Value::Ref(x), Value::Ref(y)) = (arg(0)?, arg(1)?) {
                    let (vx, vy) = (x.get(), y.get());
                    x.set(vy);
                    y.set(vx);
                    return Ok(Value::Unit);
                }
                return rt_err("mem::swap needs two &mut places");
            }
            ("mem", "replace") => {
                if let Value::Ref(x) = arg(0)? {
                    let old = x.get();
                    x.set(arg(1)?);
                    return Ok(old);
                }
                return rt_err("mem::replace needs a &mut place");
            }
            ("mem", "take") => {
                if let Value::Ref(x) = arg(0)? {
                    let old = deref(x.get());
                    let d = match &old {
                        Value::Str(_) => s(""),
                        Value::Vec(..) => vecv(vec![]),
                        Value::Variant(..) => none(),
                        Value::Int(_, t) => Value::Int(0, *t),
                        Value::Float(_) => Value::Float(0.0),
                        Value::Bool(_) => Value::Bool(false),
                        _ => return rt_err("mem::take of this type"),
                    };
                    x.set(d);
                    return Ok(old);
                }
                return rt_err("mem::take needs a &mut place");
            }
            ("SystemTime", "now") | ("Instant", "now") => return Ok(Value::Time(self.now)),
            ("Duration", "from_secs") => return Ok(Value::Time(int_of(&arg(0)?)?.0 as f64)),
            ("Duration", "from_millis") => return Ok(Value::Time(int_of(&arg(0)?)?.0 as f64 / 1000.0)),
            ("Builder", "new") if p.len() >= 2 && p.iter().any(|x| &**x == "thread") => {
                return Ok(Value::Variant(nm("ThreadBuilder"), Rc::new(vec![])))
            }
            ("thread", "spawn") => {
                let r = self.call_value(&arg(0)?, vec![])?;
                return Ok(Value::Variant(nm("JoinHandle"), Rc::new(vec![r])));
            }
            ("AtomicBool", "new") | ("AtomicUsize", "new") | ("AtomicI64", "new") | ("AtomicU64", "new")
            | ("AtomicI32", "new") | ("AtomicU32", "new") | ("Cell", "new_atomic") => {
                return Ok(Value::Variant(nm("Atomic"), Rc::new(vec![Value::Vec(Rc::new(RefCell::new(vec![arg(0)?])), false)])))
            }
            ("BufWriter", "new") | ("BufWriter", "with_capacity") | ("LineWriter", "new") => {
                return Ok(a.last().cloned().map(deref).unwrap_or(Value::Unit))
            }
            ("BufReader", "new") | ("BufReader", "with_capacity") => return Ok(a.last().cloned().map(deref).unwrap_or(Value::Unit)),
            ("File", "open") => {
                let path = str_of(&arg(0)?)?;
                return Ok(match self.files.get(&path) {
                    Some(c) => ok(Value::File(Rc::new(RefCell::new((c.clone().into_bytes(), 0))))),
                    None => err(Value::ErrVal(Rc::new("No such file or directory (os error 2)".into()))),
                });
            }
            ("io", "stdin") => return Ok(Value::Variant(nm("Stdin"), Rc::new(vec![]))),
            ("io", "stdout") => return Ok(Value::Variant(nm("Stdout"), Rc::new(vec![]))),
            ("io", "stderr") => return Ok(Value::Variant(nm("Stderr"), Rc::new(vec![]))),
            ("env", "args") => return Ok(iter_of(vec![s("program")])),
            ("env", "var") => return Ok(err(Value::ErrVal(Rc::new("environment variable not found".into())))),
            ("char", "from_u32") => {
                let (i, _) = int_of(&arg(0)?)?;
                return Ok(match char::from_u32(i as u32) {
                    Some(c) => some(Value::Char(c)),
                    None => none(),
                });
            }
            ("char", "from_digit") => {
                let (d, _) = int_of(&arg(0)?)?;
                let (r, _) = int_of(&arg(1)?)?;
                return Ok(match char::from_digit(d as u32, r as u32) {
                    Some(c) => some(Value::Char(c)),
                    None => none(),
                });
            }
            ("char", "from") => {
                let v = deref(arg(0)?);
                return Ok(match v {
                    Value::Int(i, _) => Value::Char(char::from_u32((i & 0xff) as u32).unwrap_or('\0')),
                    v => v,
                });
            }
            ("Box", "new") | ("Rc", "new") | ("RefCell", "new") | ("Cell", "new") => return arg(0),
            ("Default", "default") | (_, "default") if ty != "" => {
                let t = if ty == "Default" { hint.cloned() } else { Some(ty_named(&self.resolve_type_name(&[nm(ty)]))) };
                return default_for(self, t.as_ref());
            }
            _ => {}
        }
        if let Some(it) = IT::from_name(ty) {
            // u8::from(c), i64::from(x), i64::from_str_radix(s, r), i64::max(a, b), ...
            match last {
                "from" | "try_from" => {
                    let v = deref(arg(0)?);
                    let i = match v {
                        Value::Int(i, _) => i,
                        Value::Char(c) => c as i128,
                        Value::Bool(b) => b as i128,
                        v => return rt_err(format!("{}::from({})", ty, v.type_name())),
                    };
                    if last == "try_from" {
                        return Ok(if i < it.min() || i > it.max() {
                            err(Value::ErrVal(Rc::new("out of range integral type conversion attempted".into())))
                        } else {
                            ok(Value::Int(i, it))
                        });
                    }
                    return Ok(Value::Int(i, it));
                }
                "from_le_bytes" | "from_be_bytes" | "from_ne_bytes" => {
                let items = vec_items(&deref(arg(0)?)).unwrap_or_default();
                let mut bytes: Vec<u8> = items.iter().map(|x| int_of(x).map(|(i, _)| i as u8)).collect::<R<_>>()?;
                if last == "from_be_bytes" {
                    bytes.reverse();
                }
                let mut u: u128 = 0;
                for (k, b) in bytes.iter().enumerate() {
                    u |= (*b as u128) << (8 * k);
                }
                return Ok(Value::Int(it.wrap(u as i128), it));
            }
            "from_str_radix" => {
                    let st = str_of(&arg(0)?)?;
                    let (r, _) = int_of(&arg(1)?)?;
                    return Ok(match i128::from_str_radix(&st, r as u32) {
                        Ok(v) if v >= it.min() && v <= it.max() => ok(Value::Int(v, it)),
                        _ => err(Value::ErrVal(Rc::new("invalid digit found in string".into()))),
                    });
                }
                _ => {
                    // UFCS: i64::abs(x), i64::max(a, b)
                    let mut a = a;
                    if a.is_empty() {
                        return rt_err(format!("{}::{} needs arguments", ty, last));
                    }
                    let recv = a.remove(0);
                    return self.builtin_method(recv, None, last, g, a, hint);
                }
            }
        }
        if ty == "f64" || ty == "f32" || ty == "char" || ty == "str" || ty == "String" {
            let mut a = a;
            if !a.is_empty() {
                let recv = a.remove(0);
                return self.builtin_method(recv, None, last, g, a, hint);
            }
        }
        rt_err(format!("unsupported function `{}`", p.iter().map(|s| &**s).collect::<Vec<_>>().join("::")))
    }

    pub fn eval_method(&mut self, recv: &Expr, name: &Name, gens: &[Ty], args: &[Expr], hint: Option<&Ty>) -> R<Value> {
        // methods that replace the receiver itself need its place
        let needs_place = matches!(&**name, "take" | "replace" | "get_or_insert" | "get_or_insert_with" | "insert" | "as_mut");
        let (rv, place) = if needs_place {
            let p = self.eval_place(recv)?;
            (deref(p.get()), Some(p))
        } else if let (Expr::Method(..), true) = (recv, matches!(name.as_ref(), "unwrap" | "unwrap_or" | "expect" | "unwrap_or_default" | "unwrap_or_else" | "ok" | "unwrap_or_else_default")) {
            // `x.parse().unwrap_or(0.0)`: the hint for the whole call types the parse
            let rh = hint.map(|h| Ty::Path(vec![nm("Result")], vec![h.clone()]));
            (deref(self.eval(recv, rh.as_ref())?), None)
        } else {
            (self.eval_noncopy(recv)?, None)
        };
        // user methods
        if let Value::Struct(sv) = &rv {
            let tn = sv.borrow().def.name.clone();
            if let Some(fd) = self.methods.get(&(tn.clone(), name.clone())).cloned() {
                let a = self.eval_args(args, Some(&fd.params))?;
                return self.call_fn_in(&fd, Some(rv.clone()), a, Some(tn));
            }
        }
        // argument hints for a few methods
        let arg_hint: Option<Ty> = match (&rv, &**name) {
            (Value::Int(_, t), _) if *t != IT::Infer => Some(ty_named(int_name(*t))),
            _ => None,
        };
        let mut a = Vec::with_capacity(args.len());
        for x in args {
            let v = self.eval(x, arg_hint.as_ref())?;
            a.push(self.coerce(v, arg_hint.as_ref()));
        }
        // an inferred integer receiver takes the type of a typed argument
        let rv = match (&rv, a.first().map(|x| deref(x.clone()))) {
            (Value::Int(i, IT::Infer), Some(Value::Int(_, t))) => Value::Int(*i, t),
            _ => rv,
        };
        self.builtin_method(rv, place, name, gens, a, hint)
    }

    pub fn builtin_method(&mut self, rv: Value, place: Option<Place>, name: &str, gens: &[Ty], a: Vec<Value>, hint: Option<&Ty>) -> R<Value> {
        let rv = deref(rv);
        let arg = |i: usize| -> R<Value> {
            a.get(i).cloned().map(deref).ok_or_else(|| Ctrl::Error(format!(".{}(): missing argument", name)))
        };
        // methods every value has
        match name {
            "clone" | "cloned" if !matches!(rv, Value::Iter(_) | Value::Variant(..)) => return Ok(rv.deep_clone()),
            "to_owned" => return Ok(rv.deep_clone()),
            "borrow" | "borrow_mut" | "as_ref" | "as_mut" | "by_ref" | "as_deref" | "as_deref_mut" | "lock" | "get_ref" => {
                if name == "as_mut" {
                    if let (Some(p), Value::Variant(n, pl)) = (&place, &rv) {
                        if &**n == "Some" {
                            let _ = pl;
                            return Ok(rv.clone());
                        }
                        let _ = p;
                    }
                }
                return Ok(rv);
            }
            "into" => {
                let t = hint.and_then(|h| h.last()).unwrap_or("");
                return Ok(match (&rv, t) {
                    (Value::Int(i, _), t) if IT::from_name(t).is_some() => Value::Int(*i, IT::from_name(t).unwrap()),
                    (Value::Int(i, _), "f64") => Value::Float(*i as f64),
                    (Value::Char(c), "String") => s(&c.to_string()),
                    (Value::Str(st), _) => string(st.borrow().clone()),
                    _ => rv,
                });
            }
            "eq" | "ne" => {
                let e = value_eq(&rv, &arg(0)?);
                return Ok(Value::Bool(if name == "eq" { e } else { !e }));
            }
            "cmp" | "partial_cmp" | "total_cmp" => {
                let o = value_cmp(&rv, &arg(0)?);
                return Ok(match (name, o) {
                    ("partial_cmp", Some(o)) => some(ordering(o)),
                    ("partial_cmp", None) => none(),
                    (_, Some(o)) => ordering(o),
                    (_, None) => {
                        // total_cmp on NaN
                        let (x, y) = (f64_of(&rv)?, f64_of(&arg(0)?)?);
                        ordering(x.total_cmp(&y))
                    }
                });
            }
            "lt" | "le" | "gt" | "ge" => {
                let o = value_cmp(&rv, &arg(0)?);
                return Ok(Value::Bool(match (name, o) {
                    (_, None) => false,
                    ("lt", Some(o)) => o == Ordering::Less,
                    ("le", Some(o)) => o != Ordering::Greater,
                    ("gt", Some(o)) => o == Ordering::Greater,
                    (_, Some(o)) => o != Ordering::Less,
                }));
            }
            _ => {}
        }
        match &rv {
            Value::Int(i, t) => return self.int_method(*i, *t, name, &a, hint),
            Value::Float(f) => return self.float_method(*f, name, &a),
            Value::Char(c) => return self.char_method(*c, name, &a),
            Value::Bool(b) => {
                return match name {
                    "then" => {
                        if *b {
                            Ok(some(self.call_value(&arg(0)?, vec![])?))
                        } else {
                            Ok(none())
                        }
                    }
                    "then_some" => Ok(if *b { some(arg(0)?) } else { none() }),
                    "to_string" => Ok(s(&b.to_string())),
                    "not" => Ok(Value::Bool(!b)),
                    _ => rt_err(format!("no method `{}` on bool", name)),
                }
            }
            Value::Str(st) => return self.str_method(st.clone(), name, gens, &a, hint),
            Value::Vec(..) | Value::Slice(..) => return self.vec_method(rv.clone(), name, &a, hint),
            Value::Map(m) => return self.map_method(m.clone(), name, &a),
            Value::Variant(n, p) => return self.variant_method(n.clone(), p.clone(), place, name, &a, hint),
            Value::Iter(_) | Value::Range(..) => return self.iter_method(rv.clone(), name, gens, &a, hint),
            Value::Tuple(t) => {
                if name == "to_string" {
                    return rt_err("tuples have no to_string");
                }
                let _ = t;
            }
            Value::Time(t) => {
                return match name {
                    "duration_since" => Ok(ok(Value::Time(t - f64_of(&arg(0)?).unwrap_or(0.0)))),
                    "elapsed" => Ok(Value::Time(0.0)),
                    "as_secs" => Ok(Value::Int(t.floor() as i128, IT::U64)),
                    "as_millis" => Ok(Value::Int((t * 1000.0).floor() as i128, IT::U128)),
                    "as_micros" => Ok(Value::Int((t * 1e6).floor() as i128, IT::U128)),
                    "as_nanos" => Ok(Value::Int((t * 1e9).floor() as i128, IT::U128)),
                    "as_secs_f64" | "as_secs_f32" => Ok(Value::Float(*t)),
                    "subsec_nanos" => Ok(Value::Int(((t.fract()) * 1e9) as i128, IT::U32)),
                    "subsec_millis" => Ok(Value::Int(((t.fract()) * 1e3) as i128, IT::U32)),
                    "subsec_micros" => Ok(Value::Int(((t.fract()) * 1e6) as i128, IT::U32)),
                    _ => rt_err(format!("no method `{}` on time values", name)),
                };
            }
            Value::File(f) => {
                return match name {
                    "read" | "read_exact" => {
                        let dst = arg(0)?;
                        let (rc, lo, hi) = match &dst {
                            Value::Slice(r, a, b) => (r.clone(), *a, *b),
                            Value::Vec(r, _) => {
                                let l = r.borrow().len();
                                (r.clone(), 0, l)
                            }
                            _ => return rt_err("read into something that is not a byte buffer"),
                        };
                        let mut fb = f.borrow_mut();
                        let avail = fb.0.len() - fb.1;
                        let n = (hi - lo).min(avail);
                        {
                            let mut d = rc.borrow_mut();
                            for k in 0..n {
                                d[lo + k] = Value::Int(fb.0[fb.1 + k] as i128, IT::U8);
                            }
                        }
                        fb.1 += n;
                        if name == "read_exact" && n < hi - lo {
                            return Ok(err(Value::ErrVal(Rc::new("failed to fill whole buffer".into()))));
                        }
                        Ok(ok(usize_v(n)))
                    }
                    "read_to_string" => {
                        let mut fb = f.borrow_mut();
                        let rest = String::from_utf8_lossy(&fb.0[fb.1..]).into_owned();
                        fb.1 = fb.0.len();
                        if let Value::Str(st) = arg(0)? {
                            st.borrow_mut().push_str(&rest);
                        }
                        Ok(ok(usize_v(rest.len())))
                    }
                    "lines" => {
                        let mut fb = f.borrow_mut();
                        let rest = String::from_utf8_lossy(&fb.0[fb.1..]).into_owned();
                        fb.1 = fb.0.len();
                        Ok(iter_of(rest.lines().map(|l| ok(s(l))).collect()))
                    }
                    _ => rt_err(format!("no method `{}` on File", name)),
                };
            }
            Value::ErrVal(e) => {
                if name == "to_string" {
                    return Ok(s(e));
                }
                if name == "kind" {
                    return Ok(Value::Variant(nm("NotFound"), Rc::new(vec![])));
                }
            }
            _ => {}
        }
        if name == "to_string" {
            return Ok(string(display_str(&rv).map_err(Ctrl::Error)?));
        }
        rt_err(format!("no method `{}` on {}", name, rv.type_name()))
    }

    fn int_method(&mut self, i: i128, t: IT, name: &str, a: &[Value], _hint: Option<&Ty>) -> R<Value> {
        let arg = |k: usize| -> R<(i128, IT)> {
            match a.get(k) {
                Some(v) => int_of(v),
                None => rt_err(format!(".{}(): missing argument", name)),
            }
        };
        let w = |v: i128| Value::Int(t.wrap(v), t);
        let checked = |v: Option<i128>| -> Value {
            match v {
                Some(v) if v >= t.min() && v <= t.max() => some(Value::Int(v, t)),
                _ => none(),
            }
        };
        let sat = |v: Option<i128>, hi: bool| -> Value {
            match v {
                Some(v) => Value::Int(v.clamp(t.min(), t.max()), t),
                None => Value::Int(if hi { t.max() } else { t.min() }, t),
            }
        };
        Ok(match name {
            "abs" => {
                if i == t.min() && t.signed() && t.bits() < 128 {
                    return panic("attempt to negate with overflow");
                }
                w(i.abs())
            }
            "unsigned_abs" => {
                let ut = t.unsigned_of();
                Value::Int(i.unsigned_abs() as i128, ut)
            }
            "saturating_abs" => Value::Int(i.saturating_abs().min(t.max()), t),
            "wrapping_abs" => w(i.wrapping_abs()),
            "signum" => w(i.signum()),
            "is_negative" => Value::Bool(i < 0),
            "is_positive" => Value::Bool(i > 0),
            "pow" => {
                let (e, _) = arg(0)?;
                w(i.wrapping_pow(e as u32))
            }
            "checked_pow" => {
                let (e, _) = arg(0)?;
                checked(i.checked_pow(e as u32))
            }
            "saturating_pow" => {
                let (e, _) = arg(0)?;
                sat(i.checked_pow(e as u32), i >= 0 || arg(0)?.0 % 2 == 0)
            }
            "min" => w(i.min(arg(0)?.0)),
            "max" => w(i.max(arg(0)?.0)),
            "clamp" => {
                let (lo, hi) = (arg(0)?.0, arg(1)?.0);
                if lo > hi {
                    return panic("assertion failed: min <= max");
                }
                w(i.clamp(lo, hi))
            }
            "checked_add" => checked(i.checked_add(arg(0)?.0)),
            "checked_sub" => checked(i.checked_sub(arg(0)?.0)),
            "checked_mul" => checked(i.checked_mul(arg(0)?.0)),
            "checked_div" => {
                let d = arg(0)?.0;
                if d == 0 {
                    none()
                } else {
                    checked(i.checked_div(d))
                }
            }
            "checked_rem" => {
                let d = arg(0)?.0;
                if d == 0 {
                    none()
                } else {
                    checked(i.checked_rem(d))
                }
            }
            "checked_neg" => checked(i.checked_neg()),
            "saturating_add" => {
                let y = arg(0)?.0;
                sat(i.checked_add(y), y > 0)
            }
            "saturating_sub" => {
                let y = arg(0)?.0;
                sat(i.checked_sub(y), y < 0)
            }
            "saturating_mul" => {
                let y = arg(0)?.0;
                sat(i.checked_mul(y), (i < 0) == (y < 0))
            }
            "wrapping_add" => w(i.wrapping_add(arg(0)?.0)),
            "wrapping_sub" => w(i.wrapping_sub(arg(0)?.0)),
            "wrapping_mul" => w(i.wrapping_mul(arg(0)?.0)),
            "wrapping_neg" => w(i.wrapping_neg()),
            "overflowing_add" | "overflowing_sub" | "overflowing_mul" => {
                let y = arg(0)?.0;
                let r = match name {
                    "overflowing_add" => i + y,
                    "overflowing_sub" => i - y,
                    _ => i.wrapping_mul(y),
                };
                Value::Tuple(Rc::new(vec![w(r), Value::Bool(r < t.min() || r > t.max())]))
            }
            "rem_euclid" => {
                let d = arg(0)?.0;
                if d == 0 {
                    return panic("attempt to calculate the remainder with a divisor of zero");
                }
                w(i.rem_euclid(d))
            }
            "div_euclid" => {
                let d = arg(0)?.0;
                if d == 0 {
                    return panic("attempt to divide by zero");
                }
                w(i.div_euclid(d))
            }
            "count_ones" => {
                let u = if i < 0 { (i as u128) & mask(t) } else { i as u128 };
                Value::Int(u.count_ones() as i128, IT::U32)
            }
            "leading_zeros" => {
                let u = if i < 0 { (i as u128) & mask(t) } else { i as u128 };
                Value::Int((u.leading_zeros() - (128 - t.bits())) as i128, IT::U32)
            }
            "trailing_zeros" => Value::Int((i as u128).trailing_zeros().min(t.bits()) as i128, IT::U32),
            "is_power_of_two" => Value::Bool(i > 0 && (i & (i - 1)) == 0),
            "to_string" => s(&i.to_string()),
            "to_le_bytes" | "to_be_bytes" => {
                let n = (t.bits() / 8) as usize;
                let u = (i as u128) & mask(t);
                let mut bs: Vec<Value> = (0..n).map(|k| Value::Int(((u >> (8 * k)) & 0xff) as i128, IT::U8)).collect();
                if name == "to_be_bytes" {
                    bs.reverse();
                }
                Value::Vec(Rc::new(RefCell::new(bs)), true)
            }
            "is_ascii_digit" => Value::Bool((b'0' as i128..=b'9' as i128).contains(&i)),
            "is_ascii_alphabetic" => Value::Bool((i as u8).is_ascii_alphabetic() && i < 256),
            "is_ascii_alphanumeric" => Value::Bool((i as u8).is_ascii_alphanumeric() && i < 256),
            "is_ascii_whitespace" => Value::Bool((i as u8).is_ascii_whitespace() && i < 256),
            "is_ascii_uppercase" => Value::Bool((i as u8).is_ascii_uppercase() && i < 256),
            "is_ascii_lowercase" => Value::Bool((i as u8).is_ascii_lowercase() && i < 256),
            "is_ascii_punctuation" => Value::Bool((i as u8).is_ascii_punctuation() && i < 256),
            "is_ascii" => Value::Bool((0..128).contains(&i)),
            "to_ascii_uppercase" => w((i as u8).to_ascii_uppercase() as i128),
            "to_ascii_lowercase" => w((i as u8).to_ascii_lowercase() as i128),
            "hash" => Value::Unit,
            _ => return rt_err(format!("no method `{}` on integers", name)),
        })
    }

    fn float_method(&mut self, f: f64, name: &str, a: &[Value]) -> R<Value> {
        let arg = |k: usize| -> R<f64> {
            match a.get(k) {
                Some(v) => f64_of(v),
                None => rt_err(format!(".{}(): missing argument", name)),
            }
        };
        Ok(Value::Float(match name {
            "abs" => f.abs(),
            "round" => f.round(),
            "round_ties_even" => f.round_ties_even(),
            "trunc" => f.trunc(),
            "floor" => f.floor(),
            "ceil" => f.ceil(),
            "fract" => f.fract(),
            "sqrt" => f.sqrt(),
            "cbrt" => f.cbrt(),
            "exp" => f.exp(),
            "ln" => f.ln(),
            "log10" => f.log10(),
            "log2" => f.log2(),
            "log" => f.log(arg(0)?),
            "powf" => f.powf(arg(0)?),
            "powi" => f.powi(int_of(&a[0])?.0 as i32),
            "sin" => f.sin(),
            "cos" => f.cos(),
            "tan" => f.tan(),
            "atan" => f.atan(),
            "atan2" => f.atan2(arg(0)?),
            "signum" => f.signum(),
            "min" => f.min(arg(0)?),
            "max" => f.max(arg(0)?),
            "clamp" => f.clamp(arg(0)?, arg(1)?),
            "mul_add" => f.mul_add(arg(0)?, arg(1)?),
            "hypot" => f.hypot(arg(0)?),
            "recip" => f.recip(),
            "to_degrees" => f.to_degrees(),
            "to_radians" => f.to_radians(),
            "rem_euclid" => f.rem_euclid(arg(0)?),
            "div_euclid" => f.div_euclid(arg(0)?),
            "is_nan" => return Ok(Value::Bool(f.is_nan())),
            "is_finite" => return Ok(Value::Bool(f.is_finite())),
            "is_infinite" => return Ok(Value::Bool(f.is_infinite())),
            "is_sign_negative" => return Ok(Value::Bool(f.is_sign_negative())),
            "is_sign_positive" => return Ok(Value::Bool(f.is_sign_positive())),
            "to_string" => return Ok(s(&format!("{}", f))),
            "to_bits" => return Ok(Value::Int(f.to_bits() as i128, IT::U64)),
            _ => return rt_err(format!("no method `{}` on f64", name)),
        }))
    }

    fn char_method(&mut self, c: char, name: &str, a: &[Value]) -> R<Value> {
        let b = |x: bool| Ok(Value::Bool(x));
        match name {
            "is_ascii_digit" => b(c.is_ascii_digit()),
            "is_digit" => b(c.is_digit(int_of(&a[0])?.0 as u32)),
            "is_numeric" => b(c.is_numeric()),
            "is_alphabetic" => b(c.is_alphabetic()),
            "is_alphanumeric" => b(c.is_alphanumeric()),
            "is_ascii_alphabetic" => b(c.is_ascii_alphabetic()),
            "is_ascii_alphanumeric" => b(c.is_ascii_alphanumeric()),
            "is_ascii_uppercase" => b(c.is_ascii_uppercase()),
            "is_ascii_lowercase" => b(c.is_ascii_lowercase()),
            "is_uppercase" => b(c.is_uppercase()),
            "is_lowercase" => b(c.is_lowercase()),
            "is_whitespace" => b(c.is_whitespace()),
            "is_ascii_whitespace" => b(c.is_ascii_whitespace()),
            "is_ascii_punctuation" => b(c.is_ascii_punctuation()),
            "is_ascii_hexdigit" => b(c.is_ascii_hexdigit()),
            "is_ascii" => b(c.is_ascii()),
            "is_control" => b(c.is_control()),
            "eq_ignore_ascii_case" => b(c.eq_ignore_ascii_case(&char_of(&a[0])?)),
            "to_ascii_uppercase" => Ok(Value::Char(c.to_ascii_uppercase())),
            "to_ascii_lowercase" => Ok(Value::Char(c.to_ascii_lowercase())),
            "to_uppercase" => Ok(iter_of(c.to_uppercase().map(Value::Char).collect())),
            "to_lowercase" => Ok(iter_of(c.to_lowercase().map(Value::Char).collect())),
            "to_digit" => Ok(match c.to_digit(int_of(&a[0])?.0 as u32) {
                Some(d) => some(Value::Int(d as i128, IT::U32)),
                None => none(),
            }),
            "len_utf8" => Ok(usize_v(c.len_utf8())),
            "to_string" => Ok(s(&c.to_string())),
            _ => rt_err(format!("no method `{}` on char", name)),
        }
    }

    fn pat_test(&mut self, p: &StrPat, c: char) -> R<bool> {
        Ok(match p {
            StrPat::C(x) => *x == c,
            StrPat::Cs(cs) => cs.contains(&c),
            StrPat::F(f) => self.call_value(f, vec![Value::Char(c)])?.as_bool() == Some(true),
            StrPat::S(_) => false,
        })
    }

    /// byte position of the first match of `p` in `h`, and its length
    fn str_find(&mut self, h: &str, p: &StrPat) -> R<Option<(usize, usize)>> {
        if let StrPat::S(n) = p {
            return Ok(h.find(n.as_str()).map(|i| (i, n.len())));
        }
        for (i, c) in h.char_indices() {
            if self.pat_test(p, c)? {
                return Ok(Some((i, c.len_utf8())));
            }
        }
        Ok(None)
    }
    fn str_rfind(&mut self, h: &str, p: &StrPat) -> R<Option<(usize, usize)>> {
        if let StrPat::S(n) = p {
            return Ok(h.rfind(n.as_str()).map(|i| (i, n.len())));
        }
        for (i, c) in h.char_indices().rev() {
            if self.pat_test(p, c)? {
                return Ok(Some((i, c.len_utf8())));
            }
        }
        Ok(None)
    }

    fn str_method(&mut self, st: Rc<RefCell<String>>, name: &str, gens: &[Ty], a: &[Value], hint: Option<&Ty>) -> R<Value> {
        let arg = |k: usize| -> R<Value> {
            a.get(k).cloned().map(deref).ok_or_else(|| Ctrl::Error(format!(".{}(): missing argument", name)))
        };
        let me = st.borrow().clone();
        Ok(match name {
            "len" => usize_v(me.len()),
            "is_empty" => Value::Bool(me.is_empty()),
            "chars" => iter_of(me.chars().map(Value::Char).collect()),
            "bytes" => iter_of(me.bytes().map(|b| Value::Int(b as i128, IT::U8)).collect()),
            "as_bytes" | "into_bytes" | "to_vec" => vecv(me.bytes().map(|b| Value::Int(b as i128, IT::U8)).collect()),
            "char_indices" => iter_of(
                me.char_indices().map(|(i, c)| Value::Tuple(Rc::new(vec![usize_v(i), Value::Char(c)]))).collect(),
            ),
            "lines" => iter_of(me.lines().map(s).collect()),
            "split_whitespace" => iter_of(me.split_whitespace().map(s).collect()),
            "to_string" | "as_str" | "to_owned" | "clone" | "into_string" | "as_mut_str" => {
                if name == "as_str" || name == "as_mut_str" {
                    Value::Str(st.clone())
                } else {
                    s(&me)
                }
            }
            "push" => {
                let c = char_of(&arg(0)?)?;
                st.borrow_mut().push(c);
                Value::Unit
            }
            "push_str" => {
                let x = str_of(&arg(0)?)?;
                st.borrow_mut().push_str(&x);
                Value::Unit
            }
            "pop" => match st.borrow_mut().pop() {
                Some(c) => some(Value::Char(c)),
                None => none(),
            },
            "insert" => {
                let (i, _) = int_of(&arg(0)?)?;
                let c = char_of(&arg(1)?)?;
                let mut b = st.borrow_mut();
                if i as usize > b.len() || !b.is_char_boundary(i as usize) {
                    return panic("assertion failed: self.is_char_boundary(idx)");
                }
                b.insert(i as usize, c);
                Value::Unit
            }
            "insert_str" => {
                let (i, _) = int_of(&arg(0)?)?;
                let x = str_of(&arg(1)?)?;
                let mut b = st.borrow_mut();
                if i as usize > b.len() || !b.is_char_boundary(i as usize) {
                    return panic("assertion failed: self.is_char_boundary(idx)");
                }
                b.insert_str(i as usize, &x);
                Value::Unit
            }
            "remove" => {
                let (i, _) = int_of(&arg(0)?)?;
                let mut b = st.borrow_mut();
                if i as usize >= b.len() || !b.is_char_boundary(i as usize) {
                    return panic("cannot remove a char from the end of a string");
                }
                Value::Char(b.remove(i as usize))
            }
            "truncate" => {
                let (i, _) = int_of(&arg(0)?)?;
                let mut b = st.borrow_mut();
                if (i as usize) < b.len() {
                    if !b.is_char_boundary(i as usize) {
                        return panic("assertion failed: self.is_char_boundary(new_len)");
                    }
                    b.truncate(i as usize);
                }
                Value::Unit
            }
            "clear" => {
                st.borrow_mut().clear();
                Value::Unit
            }
            "extend" => {
                let it = arg(0)?;
                let iter = self.into_iter(it)?;
                let mut add = String::new();
                while let Some(x) = iter_next(&iter) {
                    add.push_str(&display_str(&x).map_err(Ctrl::Error)?);
                }
                st.borrow_mut().push_str(&add);
                Value::Unit
            }
            "trim" => s(me.trim()),
            "trim_start" | "trim_left" => s(me.trim_start()),
            "trim_end" | "trim_right" => s(me.trim_end()),
            "trim_matches" | "trim_start_matches" | "trim_end_matches" => {
                let p = str_pat(&arg(0)?)?;
                let cs: Vec<char> = me.chars().collect();
                let mut lo = 0;
                let mut hi = cs.len();
                if let StrPat::S(x) = &p {
                    let mut t = me.as_str();
                    if !x.is_empty() {
                        if name != "trim_end_matches" {
                            while let Some(r) = t.strip_prefix(x.as_str()) {
                                t = r;
                            }
                        }
                        if name != "trim_start_matches" {
                            while let Some(r) = t.strip_suffix(x.as_str()) {
                                t = r;
                            }
                        }
                    }
                    return Ok(s(t));
                }
                if name != "trim_end_matches" {
                    while lo < hi && self.pat_test(&p, cs[lo])? {
                        lo += 1;
                    }
                }
                if name != "trim_start_matches" {
                    while hi > lo && self.pat_test(&p, cs[hi - 1])? {
                        hi -= 1;
                    }
                }
                string(cs[lo..hi].iter().collect())
            }
            "starts_with" | "ends_with" | "contains" => {
                let p = str_pat(&arg(0)?)?;
                let r = match (&p, name) {
                    (StrPat::S(x), "starts_with") => me.starts_with(x.as_str()),
                    (StrPat::S(x), "ends_with") => me.ends_with(x.as_str()),
                    (StrPat::S(x), _) => me.contains(x.as_str()),
                    (_, "starts_with") => match me.chars().next() {
                        Some(c) => self.pat_test(&p, c)?,
                        None => false,
                    },
                    (_, "ends_with") => match me.chars().last() {
                        Some(c) => self.pat_test(&p, c)?,
                        None => false,
                    },
                    _ => self.str_find(&me, &p)?.is_some(),
                };
                Value::Bool(r)
            }
            "find" | "rfind" => {
                let p = str_pat(&arg(0)?)?;
                let r = if name == "find" { self.str_find(&me, &p)? } else { self.str_rfind(&me, &p)? };
                match r {
                    Some((i, _)) => some(usize_v(i)),
                    None => none(),
                }
            }
            "split_once" | "rsplit_once" => {
                let p = str_pat(&arg(0)?)?;
                let r = if name == "split_once" { self.str_find(&me, &p)? } else { self.str_rfind(&me, &p)? };
                match r {
                    Some((i, l)) => some(Value::Tuple(Rc::new(vec![s(&me[..i]), s(&me[i + l..])]))),
                    None => none(),
                }
            }
            "strip_prefix" => {
                let p = str_pat(&arg(0)?)?;
                match p {
                    StrPat::S(x) => match me.strip_prefix(x.as_str()) {
                        Some(r) => some(s(r)),
                        None => none(),
                    },
                    _ => match me.chars().next() {
                        Some(c) if self.pat_test(&p, c)? => some(s(&me[c.len_utf8()..])),
                        _ => none(),
                    },
                }
            }
            "strip_suffix" => {
                let p = str_pat(&arg(0)?)?;
                match p {
                    StrPat::S(x) => match me.strip_suffix(x.as_str()) {
                        Some(r) => some(s(r)),
                        None => none(),
                    },
                    _ => match me.chars().last() {
                        Some(c) if self.pat_test(&p, c)? => some(s(&me[..me.len() - c.len_utf8()])),
                        _ => none(),
                    },
                }
            }
            "split" | "split_terminator" | "rsplit" | "splitn" | "matches" => {
                let (p, limit) = if name == "splitn" {
                    (str_pat(&arg(1)?)?, Some(int_of(&arg(0)?)?.0 as usize))
                } else {
                    (str_pat(&arg(0)?)?, None)
                };
                let mut parts = Vec::new();
                let mut rest = me.as_str();
                let mut found = Vec::new();
                loop {
                    if let Some(l) = limit {
                        if parts.len() + 1 >= l {
                            break;
                        }
                    }
                    match self.str_find(rest, &p)? {
                        Some((i, l)) => {
                            parts.push(s(&rest[..i]));
                            found.push(s(&rest[i..i + l]));
                            rest = &rest[i + l..];
                            if l == 0 {
                                break;
                            }
                        }
                        None => break,
                    }
                }
                if name == "matches" {
                    return Ok(iter_of(found));
                }
                parts.push(s(rest));
                if name == "split_terminator" && me.is_empty() || (name == "split_terminator" && rest.is_empty()) {
                    parts.pop();
                }
                if name == "rsplit" {
                    parts.reverse();
                }
                iter_of(parts)
            }
            "replace" | "replacen" => {
                let p = str_pat(&arg(0)?)?;
                let to = str_of(&arg(1)?)?;
                let limit = if name == "replacen" { Some(int_of(&arg(2)?)?.0 as usize) } else { None };
                match &p {
                    StrPat::S(x) => match limit {
                        Some(n) => s(&me.replacen(x.as_str(), &to, n)),
                        None => s(&me.replace(x.as_str(), &to)),
                    },
                    _ => {
                        let mut out = String::new();
                        let mut n = 0;
                        for c in me.chars() {
                            if limit.map_or(true, |l| n < l) && self.pat_test(&p, c)? {
                                out.push_str(&to);
                                n += 1;
                            } else {
                                out.push(c);
                            }
                        }
                        string(out)
                    }
                }
            }
            "to_uppercase" => s(&me.to_uppercase()),
            "to_lowercase" => s(&me.to_lowercase()),
            "to_ascii_uppercase" => s(&me.to_ascii_uppercase()),
            "to_ascii_lowercase" => s(&me.to_ascii_lowercase()),
            "make_ascii_uppercase" => {
                st.borrow_mut().make_ascii_uppercase();
                Value::Unit
            }
            "make_ascii_lowercase" => {
                st.borrow_mut().make_ascii_lowercase();
                Value::Unit
            }
            "eq_ignore_ascii_case" => Value::Bool(me.eq_ignore_ascii_case(&str_of(&arg(0)?)?)),
            "repeat" => {
                let (n, _) = int_of(&arg(0)?)?;
                if n < 0 || me.len().saturating_mul(n as usize) > 64 << 20 {
                    return panic("capacity overflow");
                }
                s(&me.repeat(n as usize))
            }
            "is_char_boundary" => Value::Bool(me.is_char_boundary(int_of(&arg(0)?)?.0 as usize)),
            "is_ascii" => Value::Bool(me.is_ascii()),
            "get" => {
                let r = arg(0)?;
                match &r {
                    Value::Range(..) => {
                        let (x, y) = match range_bounds(&r, me.len()) {
                            Ok(b) => b,
                            Err(_) => return Ok(none()),
                        };
                        match me.get(x..y) {
                            Some(sub) => some(s(sub)),
                            None => none(),
                        }
                    }
                    _ => return rt_err("str::get needs a range"),
                }
            }
            "parse" => {
                let t = gens.first().cloned().or_else(|| hint.and_then(|h| h.generic(0)).cloned());
                let guess = if me.trim().contains(['.', 'e', 'E']) || me.trim() == "inf" || me.trim() == "NaN" { "f64" } else { "i64" };
                let tn = t.as_ref().and_then(|t| t.last()).filter(|n| *n != "_").unwrap_or(guess).to_string();
                parse_str(&me, &tn)
            }
            "cmp" => ordering(me.as_str().cmp(str_of(&arg(0)?)?.as_str())),
            "hash" => Value::Unit,
            _ => {
                // char methods on a one-char string are not valid Rust; fall through to iterators on chars
                return rt_err(format!("no method `{}` on String", name));
            }
        })
    }

    fn vec_method(&mut self, v: Value, name: &str, a: &[Value], hint: Option<&Ty>) -> R<Value> {
        let (rc, lo, hi) = match &v {
            Value::Vec(r, _) => {
                let l = r.borrow().len();
                (r.clone(), 0usize, l)
            }
            Value::Slice(r, x, y) => (r.clone(), *x, *y),
            _ => unreachable!(),
        };
        let is_slice = matches!(v, Value::Slice(..));
        let arg = |k: usize| -> R<Value> {
            a.get(k).cloned().map(deref).ok_or_else(|| Ctrl::Error(format!(".{}(): missing argument", name)))
        };
        let items = || rc.borrow()[lo..hi].to_vec();
        let len = hi - lo;
        let growing = matches!(
            name,
            "push" | "pop" | "insert" | "remove" | "clear" | "extend" | "extend_from_slice" | "truncate" | "resize" | "retain"
                | "drain" | "append" | "dedup" | "push_back" | "push_front" | "pop_back" | "pop_front" | "split_off"
                | "swap_remove"
        );
        if growing && is_slice {
            return rt_err(format!("cannot call .{}() on a slice", name));
        }
        Ok(match name {
            "len" => usize_v(len),
            "is_empty" => Value::Bool(len == 0),
            "push" | "push_back" => {
                let x = copy_on_move(arg(0)?);
                rc.borrow_mut().push(x);
                Value::Unit
            }
            "push_front" => {
                let x = arg(0)?;
                rc.borrow_mut().insert(0, x);
                Value::Unit
            }
            "pop" | "pop_back" => match rc.borrow_mut().pop() {
                Some(x) => some(x),
                None => none(),
            },
            "pop_front" => {
                let mut b = rc.borrow_mut();
                if b.is_empty() {
                    none()
                } else {
                    some(b.remove(0))
                }
            }
            "insert" => {
                let (i, _) = int_of(&arg(0)?)?;
                let x = arg(1)?;
                let mut b = rc.borrow_mut();
                if i as usize > b.len() {
                    return panic(format!("insertion index (is {}) should be <= len (is {})", i, b.len()));
                }
                b.insert(i as usize, x);
                Value::Unit
            }
            "remove" | "swap_remove" => {
                let (i, _) = int_of(&arg(0)?)?;
                let mut b = rc.borrow_mut();
                if i as usize >= b.len() {
                    return panic(format!("removal index (is {}) should be < len (is {})", i, b.len()));
                }
                if name == "remove" {
                    b.remove(i as usize)
                } else {
                    b.swap_remove(i as usize)
                }
            }
            "clear" => {
                rc.borrow_mut().clear();
                Value::Unit
            }
            "truncate" => {
                let (i, _) = int_of(&arg(0)?)?;
                rc.borrow_mut().truncate(i as usize);
                Value::Unit
            }
            "resize" => {
                let (n, _) = int_of(&arg(0)?)?;
                let x = arg(1)?;
                let mut b = rc.borrow_mut();
                let n = n as usize;
                while b.len() < n {
                    b.push(x.deep_clone());
                }
                b.truncate(n);
                Value::Unit
            }
            "extend" | "extend_from_slice" | "append" => {
                let it = arg(0)?;
                let add: Vec<Value> = match &it {
                    Value::Vec(r, _) if Rc::ptr_eq(r, &rc) => r.borrow().clone(),
                    _ => {
                        let iter = self.into_iter(it.clone())?;
                        let mut out = Vec::new();
                        while let Some(x) = iter_next(&iter) {
                            out.push(if name == "extend_from_slice" { x.deep_clone() } else { x });
                        }
                        out
                    }
                };
                rc.borrow_mut().extend(add);
                if name == "append" {
                    if let Value::Vec(r, _) = it {
                        r.borrow_mut().clear();
                    }
                }
                Value::Unit
            }
            "split_off" => {
                let (i, _) = int_of(&arg(0)?)?;
                let tail = rc.borrow_mut().split_off(i as usize);
                vecv(tail)
            }
            "retain" => {
                let f = arg(0)?;
                let old = std::mem::take(&mut *rc.borrow_mut());
                let mut keep = Vec::new();
                for x in old {
                    if self.call_value(&f, vec![x.clone()])?.as_bool() == Some(true) {
                        keep.push(x);
                    }
                }
                *rc.borrow_mut() = keep;
                Value::Unit
            }
            "dedup" => {
                let mut b = rc.borrow_mut();
                let mut out: Vec<Value> = Vec::new();
                for x in b.drain(..) {
                    if out.last().map_or(true, |l| !value_eq(l, &x)) {
                        out.push(x);
                    }
                }
                *b = out;
                Value::Unit
            }
            "drain" => {
                let r = arg(0)?;
                let (x, y) = range_bounds(&r, len)?;
                let d: Vec<Value> = rc.borrow_mut().drain(x..y).collect();
                iter_of(d)
            }
            "iter" | "into_iter" | "drain_all" => iter_of(items()),
            "iter_mut" => iter_of((lo..hi).map(|i| Value::Ref(Rc::new(Place::Elem(rc.clone(), i)))).collect()),
            "get" => {
                let i = arg(0)?;
                match i {
                    Value::Int(k, _) => {
                        if k >= 0 && (k as usize) < len {
                            some(rc.borrow()[lo + k as usize].clone())
                        } else {
                            none_like(rc.borrow().first())
                        }
                    }
                    Value::Range(..) => match range_bounds(&i, len) {
                        Ok((x, y)) => some(Value::Slice(rc.clone(), lo + x, lo + y)),
                        Err(_) => none(),
                    },
                    _ => return rt_err("bad index for .get()"),
                }
            }
            "get_mut" => {
                let (k, _) = int_of(&arg(0)?)?;
                if k >= 0 && (k as usize) < len {
                    some(Value::Ref(Rc::new(Place::Elem(rc.clone(), lo + k as usize))))
                } else {
                    none()
                }
            }
            "first" | "front" => {
                if len > 0 {
                    some(rc.borrow()[lo].clone())
                } else {
                    none_like(rc.borrow().first())
                }
            }
            "last" | "back" => {
                if len > 0 {
                    some(rc.borrow()[hi - 1].clone())
                } else {
                    none()
                }
            }
            "last_mut" | "first_mut" => {
                if len > 0 {
                    let i = if name == "last_mut" { hi - 1 } else { lo };
                    some(Value::Ref(Rc::new(Place::Elem(rc.clone(), i))))
                } else {
                    none()
                }
            }
            "contains" => {
                let x = arg(0)?;
                Value::Bool(items().iter().any(|y| value_eq(y, &x)))
            }
            "starts_with" | "ends_with" => {
                let p = vec_items(&arg(0)?).unwrap_or_default();
                let me = items();
                if p.len() > me.len() {
                    Value::Bool(false)
                } else if name == "starts_with" {
                    Value::Bool(me.iter().zip(&p).all(|(x, y)| value_eq(x, y)))
                } else {
                    Value::Bool(me[me.len() - p.len()..].iter().zip(&p).all(|(x, y)| value_eq(x, y)))
                }
            }
            "swap" => {
                let (i, _) = int_of(&arg(0)?)?;
                let (j, _) = int_of(&arg(1)?)?;
                if i as usize >= len || j as usize >= len {
                    return panic("index out of bounds in swap");
                }
                rc.borrow_mut().swap(lo + i as usize, lo + j as usize);
                Value::Unit
            }
            "reverse" => {
                rc.borrow_mut()[lo..hi].reverse();
                Value::Unit
            }
            "fill" => {
                let x = arg(0)?;
                for e in rc.borrow_mut()[lo..hi].iter_mut() {
                    *e = x.deep_clone();
                }
                Value::Unit
            }
            "copy_from_slice" | "clone_from_slice" => {
                let src = vec_items(&arg(0)?).unwrap_or_default();
                if src.len() != len {
                    return panic(format!(
                        "source slice length ({}) does not match destination slice length ({})",
                        src.len(),
                        len
                    ));
                }
                let mut b = rc.borrow_mut();
                for (k, x) in src.into_iter().enumerate() {
                    b[lo + k] = x.deep_clone();
                }
                Value::Unit
            }
            "sort" | "sort_unstable" => {
                let mut part = items();
                let mut bad = false;
                part.sort_by(|x, y| {
                    value_cmp(x, y).unwrap_or_else(|| {
                        bad = true;
                        Ordering::Equal
                    })
                });
                rc.borrow_mut()[lo..hi].clone_from_slice(&part);
                Value::Unit
            }
            "sort_by" | "sort_unstable_by" | "sort_by_key" | "sort_unstable_by_key" | "sort_by_cached_key" => {
                let f = arg(0)?;
                let mut part = items();
                let by_key = name.contains("key");
                let mut error: Option<Ctrl> = None;
                // compute keys up front for *_key
                let keys: Vec<Value> = if by_key {
                    let mut ks = Vec::new();
                    for x in &part {
                        ks.push(self.call_value(&f, vec![x.clone()])?);
                    }
                    ks
                } else {
                    vec![]
                };
                let mut idx: Vec<usize> = (0..part.len()).collect();
                idx.sort_by(|&i, &j| {
                    if error.is_some() {
                        return Ordering::Equal;
                    }
                    if by_key {
                        return value_cmp(&keys[i], &keys[j]).unwrap_or(Ordering::Equal);
                    }
                    match self.call_value(&f, vec![part[i].clone(), part[j].clone()]).and_then(|o| to_ord(&o)) {
                        Ok(o) => o,
                        Err(e) => {
                            error = Some(e);
                            Ordering::Equal
                        }
                    }
                });
                if let Some(e) = error {
                    return Err(e);
                }
                let sorted: Vec<Value> = idx.iter().map(|&i| part[i].clone()).collect();
                part = sorted;
                rc.borrow_mut()[lo..hi].clone_from_slice(&part);
                Value::Unit
            }
            "binary_search" => {
                let x = arg(0)?;
                let me = items();
                let mut l = 0;
                let mut h = me.len();
                let mut res = None;
                while l < h {
                    let m = (l + h) / 2;
                    match value_cmp(&me[m], &x).unwrap_or(Ordering::Equal) {
                        Ordering::Less => l = m + 1,
                        Ordering::Greater => h = m,
                        Ordering::Equal => {
                            res = Some(m);
                            break;
                        }
                    }
                }
                match res {
                    Some(m) => ok(usize_v(m)),
                    None => err(usize_v(l)),
                }
            }
            "join" | "concat" => {
                let sep = if name == "join" { str_of(&arg(0)?)? } else { String::new() };
                let me = items();
                if me.iter().all(|x| matches!(deref(x.clone()), Value::Str(_) | Value::Char(_))) {
                    let parts: Vec<String> = me.iter().map(|x| display_str(x).unwrap_or_default()).collect();
                    s(&parts.join(&sep))
                } else {
                    let mut out = Vec::new();
                    for x in me {
                        out.extend(vec_items(&x).unwrap_or_default());
                    }
                    vecv(out)
                }
            }
            "to_vec" | "to_owned" | "clone" => vecv(items().iter().map(|x| x.deep_clone()).collect()),
            "try_into" | "into" => ok(Value::Vec(Rc::new(RefCell::new(items())), true)),
            "copy_within" => {
                let r = arg(0)?;
                let (x, y) = range_bounds(&r, len)?;
                let (d, _) = int_of(&arg(1)?)?;
                let d = d as usize;
                if d + (y - x) > len {
                    return panic("dest is out of bounds");
                }
                let chunk: Vec<Value> = rc.borrow()[lo + x..lo + y].to_vec();
                let mut b = rc.borrow_mut();
                for (k, v) in chunk.into_iter().enumerate() {
                    b[lo + d + k] = v;
                }
                Value::Unit
            }
            "as_slice" | "as_mut_slice" | "as_ref" | "as_mut" => v.clone(),
            "split_at" | "split_at_mut" => {
                let (m, _) = int_of(&arg(0)?)?;
                let m = m as usize;
                if m > len {
                    return panic("mid > len");
                }
                Value::Tuple(Rc::new(vec![Value::Slice(rc.clone(), lo, lo + m), Value::Slice(rc.clone(), lo + m, hi)]))
            }
            "windows" | "chunks" => {
                let (n, _) = int_of(&arg(0)?)?;
                let n = n as usize;
                if n == 0 {
                    return panic("size is zero");
                }
                let mut out = Vec::new();
                if name == "windows" {
                    if len >= n {
                        for k in 0..=len - n {
                            out.push(Value::Slice(rc.clone(), lo + k, lo + k + n));
                        }
                    }
                } else {
                    let mut k = 0;
                    while k < len {
                        out.push(Value::Slice(rc.clone(), lo + k, lo + (k + n).min(len)));
                        k += n;
                    }
                }
                iter_of(out)
            }
            "hash" => Value::Unit,
            _ => {
                // iterator methods straight on a Vec (e.g. after `.into_iter()` was elided)
                let it = iter_of(items());
                return self.iter_method(it, name, &[], a, hint);
            }
        })
    }

    fn map_method(&mut self, m: Rc<RefCell<Vec<(Value, Value)>>>, name: &str, a: &[Value]) -> R<Value> {
        let arg = |k: usize| -> R<Value> {
            a.get(k).cloned().map(deref).ok_or_else(|| Ctrl::Error(format!(".{}(): missing argument", name)))
        };
        let pos = |m: &Rc<RefCell<Vec<(Value, Value)>>>, k: &Value| m.borrow().iter().position(|(x, _)| value_eq(x, k));
        Ok(match name {
            "insert" => {
                let k = arg(0)?;
                let v = arg(1)?;
                match pos(&m, &k) {
                    Some(i) => {
                        let old = std::mem::replace(&mut m.borrow_mut()[i].1, v);
                        some(old)
                    }
                    None => {
                        m.borrow_mut().push((k, v));
                        none()
                    }
                }
            }
            "get" => match pos(&m, &arg(0)?) {
                Some(i) => some(m.borrow()[i].1.clone()),
                None => none(),
            },
            "get_mut" => match pos(&m, &arg(0)?) {
                Some(i) => some(Value::Ref(Rc::new(Place::MapVal(m.clone(), i)))),
                None => none(),
            },
            "contains_key" => Value::Bool(pos(&m, &arg(0)?).is_some()),
            "remove" => match pos(&m, &arg(0)?) {
                Some(i) => some(m.borrow_mut().remove(i).1),
                None => none(),
            },
            "len" => usize_v(m.borrow().len()),
            "is_empty" => Value::Bool(m.borrow().is_empty()),
            "clear" => {
                m.borrow_mut().clear();
                Value::Unit
            }
            "keys" => iter_of(m.borrow().iter().map(|(k, _)| k.clone()).collect()),
            "values" => iter_of(m.borrow().iter().map(|(_, v)| v.clone()).collect()),
            "values_mut" => iter_of((0..m.borrow().len()).map(|i| Value::Ref(Rc::new(Place::MapVal(m.clone(), i)))).collect()),
            "iter" | "into_iter" | "drain" => {
                let items: Vec<Value> =
                    m.borrow().iter().map(|(k, v)| Value::Tuple(Rc::new(vec![k.clone(), v.clone()]))).collect();
                if name == "drain" {
                    m.borrow_mut().clear();
                }
                iter_of(items)
            }
            "entry" => {
                let k = arg(0)?;
                Value::Tuple(Rc::new(vec![Value::Map(m.clone()), k, Value::Variant(nm("__Entry"), Rc::new(vec![]))]))
            }
            "clone" => Value::Map(m.clone()).deep_clone(),
            _ => return rt_err(format!("no method `{}` on HashMap", name)),
        })
    }

    fn variant_method(&mut self, n: Name, p: Rc<Vec<Value>>, place: Option<Place>, name: &str, a: &[Value], hint: Option<&Ty>) -> R<Value> {
        let arg = |k: usize| -> R<Value> {
            a.get(k).cloned().map(deref).ok_or_else(|| Ctrl::Error(format!(".{}(): missing argument", name)))
        };
        let is_some = &*n == "Some" || &*n == "Ok";
        let is_opt = &*n == "Some" || &*n == "None";
        let inner = || p.first().cloned().unwrap_or(Value::Unit);
        let me = Value::Variant(n.clone(), p.clone());
        // Ordering methods
        if matches!(&*n, "Less" | "Equal" | "Greater") {
            let o = to_ord(&me)?;
            return Ok(match name {
                "reverse" => ordering(o.reverse()),
                "then" => ordering(o.then(to_ord(&arg(0)?)?)),
                "then_with" => {
                    if o == Ordering::Equal {
                        self.call_value(&arg(0)?, vec![])?
                    } else {
                        me
                    }
                }
                "is_eq" => Value::Bool(o == Ordering::Equal),
                "is_ne" => Value::Bool(o != Ordering::Equal),
                "is_lt" => Value::Bool(o == Ordering::Less),
                "is_gt" => Value::Bool(o == Ordering::Greater),
                "is_le" => Value::Bool(o != Ordering::Greater),
                "is_ge" => Value::Bool(o != Ordering::Less),
                _ => return rt_err(format!("no method `{}` on Ordering", name)),
            });
        }
        if &*n == "ThreadBuilder" {
            return Ok(match name {
                "stack_size" | "name" => me,
                "spawn" => {
                    let r = self.call_value(&arg(0)?, vec![])?;
                    ok(Value::Variant(nm("JoinHandle"), Rc::new(vec![r])))
                }
                _ => return rt_err(format!("no method `{}` on thread::Builder", name)),
            });
        }
        if &*n == "JoinHandle" && name == "join" {
            return Ok(ok(inner()));
        }
        if &*n == "Atomic" {
            let cell = match &p[0] {
                Value::Vec(r, _) => r.clone(),
                _ => return rt_err("bad atomic"),
            };
            let old = cell.borrow()[0].clone();
            return Ok(match name {
                "load" | "into_inner" => old,
                "store" => {
                    cell.borrow_mut()[0] = arg(0)?;
                    Value::Unit
                }
                "swap" => {
                    cell.borrow_mut()[0] = arg(0)?;
                    old
                }
                "fetch_add" | "fetch_sub" => {
                    let nv = binop(if name == "fetch_add" { BinOp::Add } else { BinOp::Sub }, old.clone(), arg(0)?)?;
                    cell.borrow_mut()[0] = nv;
                    old
                }
                _ => return rt_err(format!("no method `{}` on atomics", name)),
            });
        }
        if &*n == "Stdin" {
            return Ok(match name {
                "lock" => me,
                "read_line" => {
                    let line = if self.stdin_pos < self.stdin.len() {
                        let l = self.stdin[self.stdin_pos].clone();
                        self.stdin_pos += 1;
                        format!("{}\n", l)
                    } else {
                        String::new()
                    };
                    if let Value::Str(st) = arg(0)? {
                        st.borrow_mut().push_str(&line);
                    }
                    ok(usize_v(line.len()))
                }
                "lines" => {
                    let rest: Vec<Value> = self.stdin[self.stdin_pos..].iter().map(|l| ok(s(l))).collect();
                    self.stdin_pos = self.stdin.len();
                    iter_of(rest)
                }
                "read_to_string" => {
                    let rest = self.stdin[self.stdin_pos..].join("\n");
                    self.stdin_pos = self.stdin.len();
                    if let Value::Str(st) = arg(0)? {
                        st.borrow_mut().push_str(&rest);
                    }
                    ok(usize_v(rest.len()))
                }
                _ => return rt_err(format!("no method `{}` on Stdin", name)),
            });
        }
        if &*n == "Stdout" || &*n == "Stderr" {
            return Ok(match name {
                "flush" => ok(Value::Unit),
                "lock" => me,
                "write_all" | "write" => {
                    let v = arg(0)?;
                    let t = match &v {
                        Value::Str(st) => st.borrow().clone(),
                        v => {
                            let bytes: Vec<u8> = vec_items(v).unwrap_or_default().iter().map(|x| int_of(x).map(|(i, _)| i as u8)).collect::<R<_>>()?;
                            String::from_utf8_lossy(&bytes).into_owned()
                        }
                    };
                    self.emit(&t, &*n == "Stderr")?;
                    ok(Value::Unit)
                }
                _ => return rt_err(format!("no method `{}` on Stdout", name)),
            });
        }
        let none_or_err = || if is_opt { none() } else { me.clone() };
        Ok(match name {
            "is_some" | "is_ok" => Value::Bool(is_some),
            "is_none" | "is_err" => Value::Bool(!is_some),
            "is_some_and" | "is_ok_and" => {
                if is_some {
                    Value::Bool(self.call_value(&arg(0)?, vec![inner()])?.as_bool() == Some(true))
                } else {
                    Value::Bool(false)
                }
            }
            "unwrap" | "expect" => {
                if is_some {
                    inner()
                } else if is_opt {
                    return panic(if name == "expect" {
                        display_str(&arg(0)?).unwrap_or_default()
                    } else {
                        "called `Option::unwrap()` on a `None` value".to_string()
                    });
                } else {
                    let e = crate::format::format_one(&inner(), &FmtSpec { debug: true, ..Default::default() }, None, None)
                        .unwrap_or_default();
                    return panic(if name == "expect" {
                        format!("{}: {}", display_str(&arg(0)?).unwrap_or_default(), e)
                    } else {
                        format!("called `Result::unwrap()` on an `Err` value: {}", e)
                    });
                }
            }
            "unwrap_err" | "expect_err" => {
                if !is_some {
                    inner()
                } else {
                    return panic("called `Result::unwrap_err()` on an `Ok` value");
                }
            }
            "unwrap_or" => {
                if is_some {
                    inner()
                } else {
                    arg(0)?
                }
            }
            "unwrap_or_else" => {
                if is_some {
                    inner()
                } else if is_opt {
                    self.call_value(&arg(0)?, vec![])?
                } else {
                    self.call_value(&arg(0)?, vec![inner()])?
                }
            }
            "unwrap_or_default" => {
                if is_some {
                    inner()
                } else if p.len() >= 2 {
                    p[1].clone()
                } else if hint.is_some() {
                    default_for(self, hint)?
                } else if is_opt && p.len() == 1 {
                    p[0].clone()
                } else {
                    default_for(self, hint)?
                }
            }
            "map" => {
                if is_some {
                    let r = self.call_value(&arg(0)?, vec![inner()])?;
                    Value::Variant(n.clone(), Rc::new(vec![r]))
                } else {
                    // keep the default a failed parse carries only if it still fits
                    if !is_opt {
                        err(inner())
                    } else {
                        none()
                    }
                }
            }
            "map_err" => {
                if is_some {
                    me
                } else {
                    err(self.call_value(&arg(0)?, vec![inner()])?)
                }
            }
            "map_or" => {
                if is_some {
                    self.call_value(&arg(1)?, vec![inner()])?
                } else {
                    arg(0)?
                }
            }
            "map_or_else" => {
                if is_some {
                    self.call_value(&arg(1)?, vec![inner()])?
                } else if is_opt {
                    self.call_value(&arg(0)?, vec![])?
                } else {
                    self.call_value(&arg(0)?, vec![inner()])?
                }
            }
            "and_then" => {
                if is_some {
                    self.call_value(&arg(0)?, vec![inner()])?
                } else {
                    none_or_err()
                }
            }
            "and" => {
                if is_some {
                    arg(0)?
                } else {
                    none_or_err()
                }
            }
            "or" => {
                if is_some {
                    me
                } else {
                    arg(0)?
                }
            }
            "or_else" => {
                if is_some {
                    me
                } else if is_opt {
                    self.call_value(&arg(0)?, vec![])?
                } else {
                    self.call_value(&arg(0)?, vec![inner()])?
                }
            }
            "xor" => {
                let o = arg(0)?;
                let os = matches!(&o, Value::Variant(m, _) if &**m == "Some");
                match (is_some, os) {
                    (true, false) => me,
                    (false, true) => o,
                    _ => none(),
                }
            }
            "filter" => {
                if is_some {
                    if self.call_value(&arg(0)?, vec![inner()])?.as_bool() == Some(true) {
                        me
                    } else {
                        none_like(Some(&inner()))
                    }
                } else {
                    me
                }
            }
            "ok" => {
                if is_some {
                    some(inner())
                } else {
                    none()
                }
            }
            "err" => {
                if !is_some {
                    some(inner())
                } else {
                    none()
                }
            }
            "ok_or" => {
                if is_some {
                    ok(inner())
                } else {
                    err(arg(0)?)
                }
            }
            "ok_or_else" => {
                if is_some {
                    ok(inner())
                } else {
                    err(self.call_value(&arg(0)?, vec![])?)
                }
            }
            "copied" | "cloned" => {
                if is_some {
                    Value::Variant(n.clone(), Rc::new(vec![deref(inner()).deep_clone()]))
                } else {
                    me
                }
            }
            "take" => {
                if let Some(pl) = place {
                    pl.set(none());
                }
                me
            }
            "replace" => {
                if let Some(pl) = place {
                    pl.set(some(arg(0)?));
                }
                me
            }
            "insert" | "get_or_insert" | "get_or_insert_with" => {
                let pl = place.ok_or_else(|| Ctrl::Error("Option::insert needs a place".into()))?;
                if name == "insert" || !is_some {
                    let v = if name == "get_or_insert_with" { self.call_value(&arg(0)?, vec![])? } else { arg(0)? };
                    pl.set(some(v.clone()));
                    v
                } else {
                    inner()
                }
            }
            "iter" | "into_iter" => iter_of(if is_some { vec![inner()] } else { vec![] }),
            "unwrap_unchecked" => inner(),
            "flatten" => {
                if is_some {
                    inner()
                } else {
                    none()
                }
            }
            "zip" => {
                let o = arg(0)?;
                match (&o, is_some) {
                    (Value::Variant(m, q), true) if &**m == "Some" => some(Value::Tuple(Rc::new(vec![inner(), q[0].clone()]))),
                    _ => none(),
                }
            }
            "to_string" => return rt_err("Option has no to_string"),
            // the map entry API: map.entry(k).or_insert(v)
            _ => return rt_err(format!("no method `{}` on {}", name, n)),
        })
    }

    pub fn iter_method(&mut self, v: Value, name: &str, gens: &[Ty], a: &[Value], hint: Option<&Ty>) -> R<Value> {
        // the map-entry API rides on a tuple; handle here for simplicity
        let arg = |k: usize| -> R<Value> {
            a.get(k).cloned().map(deref).ok_or_else(|| Ctrl::Error(format!(".{}(): missing argument", name)))
        };
        // ranges: a few methods that do not consume
        if let Value::Range(lo, hi, incl, _) = &v {
            match name {
                "contains" => {
                    let x = arg(0)?;
                    let ok_lo = lo.map_or(true, |l| value_cmp(&x, &Value::Int(l, IT::Infer)) != Some(Ordering::Less));
                    let ok_hi = hi.map_or(true, |h| match value_cmp(&x, &Value::Int(h, IT::Infer)) {
                        Some(Ordering::Less) => true,
                        Some(Ordering::Equal) => *incl,
                        _ => false,
                    });
                    return Ok(Value::Bool(ok_lo && ok_hi));
                }
                "len" => {
                    let l = lo.unwrap_or(0);
                    let h = hi.map(|h| if *incl { h + 1 } else { h }).unwrap_or(l);
                    return Ok(usize_v((h - l).max(0) as usize));
                }
                "is_empty" => {
                    let l = lo.unwrap_or(0);
                    let h = hi.map(|h| if *incl { h + 1 } else { h }).unwrap_or(l);
                    return Ok(Value::Bool(h <= l));
                }
                "start" => return Ok(Value::Int(lo.unwrap_or(0), IT::Infer)),
                "end" => return Ok(Value::Int(hi.unwrap_or(0), IT::Infer)),
                _ => {}
            }
        }
        let it = self.into_iter(v)?;
        let take_all = |it: &Rc<RefCell<IterV>>| -> Vec<Value> {
            let mut out = Vec::new();
            while let Some(x) = iter_next(it) {
                out.push(x);
            }
            out
        };
        // bounded materialization guard for endless ranges
        let bounded = |it: &Rc<RefCell<IterV>>| -> R<()> {
            if let IterV::Range { end, next, .. } = &*it.borrow() {
                if *end - *next > 50_000_000 {
                    return panic("iterator too long to materialize");
                }
            }
            Ok(())
        };
        Ok(match name {
            "next" | "next_back" => {
                if name == "next_back" {
                    bounded(&it)?;
                    let mut all = take_all(&it);
                    let last = all.pop();
                    *it.borrow_mut() = IterV::Buf(all.into());
                    return Ok(match last {
                        Some(x) => some(x),
                        None => none(),
                    });
                }
                match iter_next(&it) {
                    Some(x) => some(x),
                    None => none(),
                }
            }
            "peek" => {
                let x = iter_next(&it);
                match x {
                    Some(x) => {
                        let mut rest = vec![x.clone()];
                        rest.extend(take_all(&it));
                        *it.borrow_mut() = IterV::Buf(rest.into());
                        some(x)
                    }
                    None => none(),
                }
            }
            "iter" | "into_iter" | "by_ref" | "peekable" | "fuse" | "iter_mut" => Value::Iter(it),
            "map" | "filter" | "filter_map" | "flat_map" | "inspect" | "take_while" | "skip_while" | "map_while" => {
                let f = arg(0)?;
                let mut out = Vec::new();
                let mut skipping = true;
                loop {
                    let x = match iter_next(&it) {
                        Some(x) => x,
                        None => break,
                    };
                    match name {
                        "map" => out.push(self.call_value(&f, vec![x])?),
                        "inspect" => {
                            self.call_value(&f, vec![x.clone()])?;
                            out.push(x);
                        }
                        "filter" => {
                            if self.call_value(&f, vec![x.clone()])?.as_bool() == Some(true) {
                                out.push(x);
                            }
                        }
                        "filter_map" => {
                            if let Value::Variant(n, p) = deref(self.call_value(&f, vec![x])?) {
                                if &*n == "Some" {
                                    out.push(p[0].clone());
                                }
                            }
                        }
                        "map_while" => {
                            if let Value::Variant(n, p) = deref(self.call_value(&f, vec![x])?) {
                                if &*n == "Some" {
                                    out.push(p[0].clone());
                                    continue;
                                }
                            }
                            break;
                        }
                        "flat_map" => {
                            let r = self.call_value(&f, vec![x])?;
                            let sub = self.into_iter(r)?;
                            out.extend(take_all(&sub));
                        }
                        "take_while" => {
                            if self.call_value(&f, vec![x.clone()])?.as_bool() == Some(true) {
                                out.push(x);
                            } else {
                                break;
                            }
                        }
                        _ => {
                            // skip_while
                            if skipping && self.call_value(&f, vec![x.clone()])?.as_bool() == Some(true) {
                                continue;
                            }
                            skipping = false;
                            out.push(x);
                        }
                    }
                }
                iter_of(out)
            }
            "enumerate" => {
                bounded(&it)?;
                iter_of(take_all(&it).into_iter().enumerate().map(|(i, x)| Value::Tuple(Rc::new(vec![usize_v(i), x]))).collect())
            }
            "rev" => {
                bounded(&it)?;
                let mut all = take_all(&it);
                all.reverse();
                iter_of(all)
            }
            "take" => {
                let (n, _) = int_of(&arg(0)?)?;
                let mut out = Vec::new();
                for _ in 0..n.max(0) {
                    match iter_next(&it) {
                        Some(x) => out.push(x),
                        None => break,
                    }
                }
                iter_of(out)
            }
            "skip" => {
                let (n, _) = int_of(&arg(0)?)?;
                for _ in 0..n.max(0) {
                    if iter_next(&it).is_none() {
                        break;
                    }
                }
                Value::Iter(it)
            }
            "step_by" => {
                let (n, _) = int_of(&arg(0)?)?;
                if n <= 0 {
                    return panic("assertion failed: step != 0");
                }
                bounded(&it)?;
                iter_of(take_all(&it).into_iter().step_by(n as usize).collect())
            }
            "chain" => {
                bounded(&it)?;
                let mut all = take_all(&it);
                let other = self.into_iter(arg(0)?)?;
                all.extend(take_all(&other));
                iter_of(all)
            }
            "zip" => {
                let other = self.into_iter(arg(0)?)?;
                let mut out = Vec::new();
                loop {
                    match (iter_next(&it), iter_next(&other)) {
                        (Some(x), Some(y)) => out.push(Value::Tuple(Rc::new(vec![x, y]))),
                        _ => break,
                    }
                }
                iter_of(out)
            }
            "copied" | "cloned" => {
                bounded(&it)?;
                iter_of(take_all(&it).into_iter().map(|x| deref(x).deep_clone()).collect())
            }
            "flatten" => {
                bounded(&it)?;
                let mut out = Vec::new();
                for x in take_all(&it) {
                    let sub = self.into_iter(x)?;
                    out.extend(take_all(&sub));
                }
                iter_of(out)
            }
            "count" => {
                bounded(&it)?;
                usize_v(take_all(&it).len())
            }
            "last" => {
                bounded(&it)?;
                match take_all(&it).pop() {
                    Some(x) => some(x),
                    None => none(),
                }
            }
            "nth" => {
                let (n, _) = int_of(&arg(0)?)?;
                let mut r = None;
                for _ in 0..=n {
                    r = iter_next(&it);
                    if r.is_none() {
                        break;
                    }
                }
                match r {
                    Some(x) => some(x),
                    None => none(),
                }
            }
            "for_each" => {
                let f = arg(0)?;
                while let Some(x) = iter_next(&it) {
                    self.call_value(&f, vec![x])?;
                }
                Value::Unit
            }
            "any" | "all" => {
                let f = arg(0)?;
                let want = name == "any";
                while let Some(x) = iter_next(&it) {
                    if (self.call_value(&f, vec![x])?.as_bool() == Some(true)) == want {
                        return Ok(Value::Bool(want));
                    }
                }
                Value::Bool(!want)
            }
            "position" | "rposition" => {
                let f = arg(0)?;
                bounded(&it)?;
                let all = take_all(&it);
                let order: Vec<usize> = if name == "position" { (0..all.len()).collect() } else { (0..all.len()).rev().collect() };
                for i in order {
                    if self.call_value(&f, vec![all[i].clone()])?.as_bool() == Some(true) {
                        return Ok(some(usize_v(i)));
                    }
                }
                none()
            }
            "find" | "find_map" => {
                let f = arg(0)?;
                while let Some(x) = iter_next(&it) {
                    let r = self.call_value(&f, vec![x.clone()])?;
                    if name == "find" {
                        if r.as_bool() == Some(true) {
                            return Ok(some(x));
                        }
                    } else if let Value::Variant(n, _) = deref(r.clone()) {
                        if &*n == "Some" {
                            return Ok(r);
                        }
                    }
                }
                none()
            }
            "fold" => {
                let mut acc = arg(0)?;
                let f = arg(1)?;
                while let Some(x) = iter_next(&it) {
                    acc = self.call_value(&f, vec![acc, x])?;
                }
                acc
            }
            "reduce" => {
                let f = arg(0)?;
                let mut acc = match iter_next(&it) {
                    Some(x) => x,
                    None => return Ok(none()),
                };
                while let Some(x) = iter_next(&it) {
                    acc = self.call_value(&f, vec![acc, x])?;
                }
                some(acc)
            }
            "sum" | "product" => {
                bounded(&it)?;
                let all = take_all(&it);
                let t = gens.first().or(hint).and_then(|t| t.last()).map(|s| s.to_string());
                let is_float = t.as_deref() == Some("f64") || all.first().map_or(false, |x| matches!(deref(x.clone()), Value::Float(_)));
                if is_float {
                    let mut acc = if name == "sum" { 0.0 } else { 1.0 };
                    for x in all {
                        let f = f64_of(&x)?;
                        if name == "sum" {
                            acc += f
                        } else {
                            acc *= f
                        }
                    }
                    Value::Float(acc)
                } else {
                    let mut ty = t.as_deref().and_then(IT::from_name).unwrap_or(IT::Infer);
                    let mut acc: i128 = if name == "sum" { 0 } else { 1 };
                    for x in all {
                        let (i, xt) = int_of(&x)?;
                        if ty == IT::Infer {
                            ty = xt;
                        }
                        acc = if name == "sum" { acc.wrapping_add(i) } else { acc.wrapping_mul(i) };
                    }
                    Value::Int(ty.wrap(acc), ty)
                }
            }
            "min" | "max" | "min_by_key" | "max_by_key" | "min_by" | "max_by" => {
                bounded(&it)?;
                let all = take_all(&it);
                if all.is_empty() {
                    return Ok(none());
                }
                let is_max = name.starts_with("max");
                let mut keys = Vec::new();
                if name.ends_with("by_key") {
                    let f = arg(0)?;
                    for x in &all {
                        keys.push(self.call_value(&f, vec![x.clone()])?);
                    }
                } else {
                    keys = all.clone();
                }
                let mut best = 0;
                for i in 1..all.len() {
                    let o = if name.ends_with("_by") {
                        let f = arg(0)?;
                        to_ord(&self.call_value(&f, vec![all[i].clone(), all[best].clone()])?)?
                    } else {
                        value_cmp(&keys[i], &keys[best]).unwrap_or(Ordering::Equal)
                    };
                    // max keeps the last of equals, min the first
                    if (is_max && o != Ordering::Less) || (!is_max && o == Ordering::Less) {
                        best = i;
                    }
                }
                some(all[best].clone())
            }
            "collect" => {
                bounded(&it)?;
                let all = take_all(&it);
                let t = gens.first().or(hint);
                self.collect_into(all, t)?
            }
            "unzip" => {
                let all = take_all(&it);
                let mut xs = Vec::new();
                let mut ys = Vec::new();
                for p in all {
                    if let Value::Tuple(t) = deref(p) {
                        xs.push(t[0].clone());
                        ys.push(t[1].clone());
                    }
                }
                Value::Tuple(Rc::new(vec![vecv(xs), vecv(ys)]))
            }
            "partition" => {
                let f = arg(0)?;
                let mut xs = Vec::new();
                let mut ys = Vec::new();
                while let Some(x) = iter_next(&it) {
                    if self.call_value(&f, vec![x.clone()])?.as_bool() == Some(true) {
                        xs.push(x);
                    } else {
                        ys.push(x);
                    }
                }
                Value::Tuple(Rc::new(vec![vecv(xs), vecv(ys)]))
            }
            "join" => {
                let sep = str_of(&arg(0)?)?;
                let parts: Vec<String> = take_all(&it).iter().map(|x| display_str(x).unwrap_or_default()).collect();
                s(&parts.join(&sep))
            }
            "eq" => {
                let other = self.into_iter(arg(0)?)?;
                let x = take_all(&it);
                let y = take_all(&other);
                Value::Bool(x.len() == y.len() && x.iter().zip(&y).all(|(p, q)| value_eq(p, q)))
            }
            "len" => {
                bounded(&it)?;
                let all = take_all(&it);
                let n = all.len();
                *it.borrow_mut() = IterV::Buf(all.into());
                usize_v(n)
            }
            "to_string" => {
                // char::to_uppercase() and friends produce an iterator that displays
                let parts: Vec<String> = take_all(&it).iter().map(|x| display_str(x).unwrap_or_default()).collect();
                s(&parts.concat())
            }
            _ => return rt_err(format!("no method `{}` on iterators", name)),
        })
    }

    fn collect_into(&mut self, all: Vec<Value>, t: Option<&Ty>) -> R<Value> {
        let tn = t.and_then(|t| t.last()).unwrap_or("");
        match tn {
            "String" | "str" => {
                let mut out = String::new();
                for x in all {
                    out.push_str(&display_str(&x).map_err(Ctrl::Error)?);
                }
                Ok(string(out))
            }
            "HashMap" | "BTreeMap" => {
                let mut m: Vec<(Value, Value)> = Vec::new();
                for p in all {
                    if let Value::Tuple(t) = deref(p) {
                        let k = t[0].clone();
                        if let Some(e) = m.iter_mut().find(|(x, _)| value_eq(x, &k)) {
                            e.1 = t[1].clone();
                        } else {
                            m.push((k, t[1].clone()));
                        }
                    }
                }
                if tn == "BTreeMap" {
                    m.sort_by(|a, b| value_cmp(&a.0, &b.0).unwrap_or(Ordering::Equal));
                }
                Ok(Value::Map(Rc::new(RefCell::new(m))))
            }
            "Result" | "Option" => {
                let mut out = Vec::new();
                for x in all {
                    match deref(x) {
                        Value::Variant(n, p) if &*n == "Ok" || &*n == "Some" => out.push(p[0].clone()),
                        v => return Ok(v),
                    }
                }
                let inner = t.and_then(|t| t.generic(0));
                let col = self.collect_into(out, inner)?;
                Ok(if tn == "Result" { ok(col) } else { some(col) })
            }
            _ => Ok(vecv(all)),
        }
    }
}

fn mask(t: IT) -> u128 {
    if t.bits() == 128 {
        u128::MAX
    } else {
        (1u128 << t.bits()) - 1
    }
}

pub fn int_name(t: IT) -> &'static str {
    match t {
        IT::I8 => "i8",
        IT::I16 => "i16",
        IT::I32 => "i32",
        IT::I64 => "i64",
        IT::I128 => "i128",
        IT::Isize => "isize",
        IT::U8 => "u8",
        IT::U16 => "u16",
        IT::U32 => "u32",
        IT::U64 => "u64",
        IT::U128 => "u128",
        IT::Usize => "usize",
        IT::Infer => "i32",
    }
}

fn parse_str(st: &str, tn: &str) -> Value {
    let fail = |msg: &str, d: Value| Value::Variant(nm("Err"), Rc::new(vec![Value::ErrVal(Rc::new(msg.to_string())), d]));
    if let Some(it) = IT::from_name(tn) {
        let d = Value::Int(0, it);
        if st.is_empty() {
            return fail("cannot parse integer from empty string", d);
        }
        return match st.parse::<i128>() {
            Ok(v) if v >= it.min() && v <= it.max() => ok(Value::Int(v, it)),
            Ok(v) if v > it.max() => fail("number too large to fit in target type", d),
            Ok(_) => fail("number too small to fit in target type", d),
            Err(_) => {
                if !it.signed() && st.starts_with('-') && st[1..].bytes().all(|b| b.is_ascii_digit()) && st.len() > 1 {
                    fail("invalid digit found in string", d)
                } else {
                    fail("invalid digit found in string", d)
                }
            }
        };
    }
    match tn {
        "f64" | "f32" => match st.parse::<f64>() {
            Ok(v) => ok(Value::Float(v)),
            Err(_) => fail("invalid float literal", Value::Float(0.0)),
        },
        "bool" => match st {
            "true" => ok(Value::Bool(true)),
            "false" => ok(Value::Bool(false)),
            _ => fail("provided string was not `true` or `false`", Value::Bool(false)),
        },
        "char" => {
            let mut cs = st.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) => ok(Value::Char(c)),
                _ => fail("invalid character", Value::Char('\0')),
            }
        }
        "String" => ok(s(st)),
        _ => fail("cannot parse into this type", Value::Unit),
    }
}
