//! The evaluator: walks the tree with Rust's value semantics.

use crate::ast::*;
use crate::format::format_one;
use crate::value::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub enum Ctrl {
    Break(Option<Name>, Value),
    Continue(Option<Name>),
    Return(Value),
    Exit(i32),
    Panic(String),
    Error(String),
}

pub type R<T> = Result<T, Ctrl>;

pub fn rt_err<T>(msg: impl Into<String>) -> R<T> {
    Err(Ctrl::Error(msg.into()))
}
pub fn panic<T>(msg: impl Into<String>) -> R<T> {
    Err(Ctrl::Panic(msg.into()))
}

pub struct Interp {
    pub fns: HashMap<Name, Rc<FnDef>>,
    pub methods: HashMap<(Name, Name), Rc<FnDef>>,
    pub assoc_consts: HashMap<(Name, Name), Rc<Expr>>,
    pub structs: HashMap<Name, Rc<StructDef>>,
    pub consts: HashMap<Name, (Ty, Rc<Expr>)>,
    pub const_cache: RefCell<HashMap<Name, Value>>,
    pub enums: HashMap<Name, Vec<Name>>,
    pub stdout: String,
    pub stderr: String,
    pub stdin: Vec<String>,
    pub stdin_pos: usize,
    pub files: BTreeMap<String, String>,
    pub now: f64,
    pub out_limit: usize,
    pub steps: u64,
    pub step_limit: u64,
    // per-call state
    pub env: Env,
    pub self_ty: Option<Name>,
    pub ret_ty: Option<Ty>,
    pub depth: usize,
    pub self_name: Name,
}

use crate::parser::nm;

impl Interp {
    pub fn new(items: Vec<Item>) -> Self {
        let mut it = Interp {
            fns: HashMap::new(),
            methods: HashMap::new(),
            assoc_consts: HashMap::new(),
            structs: HashMap::new(),
            consts: HashMap::new(),
            const_cache: RefCell::new(HashMap::new()),
            enums: HashMap::new(),
            stdout: String::new(),
            stderr: String::new(),
            stdin: Vec::new(),
            stdin_pos: 0,
            files: BTreeMap::new(),
            now: 0.0,
            out_limit: 4 << 20,
            steps: 0,
            step_limit: u64::MAX,
            env: Vec::new(),
            self_ty: None,
            ret_ty: None,
            depth: 0,
            self_name: nm("self"),
        };
        for i in items {
            it.add_item(i);
        }
        it
    }

    fn add_item(&mut self, i: Item) {
        match i {
            Item::Fn(f) => {
                self.fns.insert(f.name.clone(), f);
            }
            Item::Struct(s) => {
                self.structs.insert(s.name.clone(), s);
            }
            Item::Impl(ty, fns, consts) => {
                for f in fns {
                    self.methods.insert((ty.clone(), f.name.clone()), f);
                }
                for (n, e) in consts {
                    self.assoc_consts.insert((ty.clone(), n), Rc::new(e));
                }
            }
            Item::Const(n, t, e) => {
                self.consts.insert(n, (t, Rc::new(e)));
            }
            Item::Enum(n, vs) => {
                self.enums.insert(n, vs);
            }
            Item::Use => {}
        }
    }

    pub fn run_main(&mut self) -> R<Value> {
        let f = match self.fns.get("main") {
            Some(f) => f.clone(),
            None => return rt_err("no `fn main()`"),
        };
        self.call_fn(&f, None, vec![])
    }

    // ---------- environment ----------

    fn push_scope(&mut self) {
        self.env.push(Rc::new(RefCell::new(Vec::new())));
    }
    fn pop_scope(&mut self) {
        self.env.pop();
    }
    pub fn bind(&mut self, n: &Name, v: Value) {
        if self.env.is_empty() {
            self.push_scope();
        }
        self.env.last().unwrap().borrow_mut().push((n.clone(), Rc::new(RefCell::new(v))));
    }
    pub fn lookup(&self, n: &str) -> Option<Rc<RefCell<Value>>> {
        for sc in self.env.iter().rev() {
            let sc = sc.borrow();
            for (k, c) in sc.iter().rev() {
                if std::ptr::eq(k.as_ptr(), n.as_ptr()) || &**k == n {
                    return Some(c.clone());
                }
            }
        }
        None
    }

    // ---------- calls ----------

    pub fn call_fn(&mut self, f: &Rc<FnDef>, selfv: Option<Value>, args: Vec<Value>) -> R<Value> {
        self.call_fn_in(f, selfv, args, None)
    }

    pub fn call_fn_in(&mut self, f: &Rc<FnDef>, selfv: Option<Value>, args: Vec<Value>, sty: Option<Name>) -> R<Value> {
        if self.depth > 2000 {
            return panic("stack overflow (recursion too deep)");
        }
        if args.len() != f.params.len() {
            return rt_err(format!("{}() takes {} arguments, {} given", f.name, f.params.len(), args.len()));
        }
        let saved_env = std::mem::take(&mut self.env);
        let saved_ret = std::mem::replace(&mut self.ret_ty, f.ret.clone());
        let saved_self = if sty.is_some() { Some(std::mem::replace(&mut self.self_ty, sty)) } else { None };
        self.depth += 1;
        self.push_scope();
        if let Some(sv) = selfv {
            let n = self.self_name.clone();
            self.bind(&n, sv);
        }
        let mut res = Ok(());
        for ((p, t), a) in f.params.iter().zip(args) {
            let a = self.coerce(a, Some(t));
            if let Err(e) = self.bind_pat(p, a) {
                res = Err(e);
                break;
            }
        }
        let out = match res {
            Ok(()) => {
                let hint = f.ret.clone();
                match self.eval_block(&f.body, hint.as_ref()) {
                    Ok(v) => Ok(v),
                    Err(Ctrl::Return(v)) => Ok(v),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        };
        self.depth -= 1;
        self.env = saved_env;
        self.ret_ty = saved_ret;
        if let Some(s) = saved_self {
            self.self_ty = s;
        }
        let ret = f.ret.clone();
        out.map(|v| self.coerce(v, ret.as_ref()))
    }

    pub fn call_value(&mut self, f: &Value, args: Vec<Value>) -> R<Value> {
        match deref(f.clone()) {
            Value::Closure(c) => {
                let saved_env = std::mem::replace(&mut self.env, c.env.clone());
                let saved_self = std::mem::replace(&mut self.self_ty, c.self_ty.clone());
                self.push_scope();
                let mut r = Ok(Value::Unit);
                if c.params.len() != args.len() {
                    r = rt_err(format!("closure takes {} arguments, {} given", c.params.len(), args.len()));
                } else {
                    for (p, a) in c.params.iter().zip(args) {
                        if let Err(e) = self.bind_pat(p, a) {
                            r = Err(e);
                            break;
                        }
                    }
                    if r.is_ok() {
                        r = match self.eval(&c.body, None) {
                            Err(Ctrl::Return(v)) => Ok(v),
                            x => x,
                        };
                    }
                }
                self.env = saved_env;
                self.self_ty = saved_self;
                r
            }
            Value::Func(path) => self.call_path(&path, &[], args, None),
            v => rt_err(format!("cannot call a {}", v.type_name())),
        }
    }

    /// Give an inferred integer literal the type a hint asks for.
    pub fn coerce(&self, v: Value, hint: Option<&Ty>) -> Value {
        let t = match hint {
            Some(t) => t.strip_ref(),
            None => return v,
        };
        match (&v, t.last()) {
            (Value::Int(i, IT::Infer), Some(n)) => match IT::from_name(n) {
                Some(it) => Value::Int(it.wrap(*i), it),
                None if n == "f64" || n == "f32" => Value::Float(*i as f64),
                None => v,
            },
            (Value::Vec(r, _), _) if matches!(t, Ty::Array(_)) => Value::Vec(r.clone(), true),
            _ => v,
        }
    }

    // ---------- statements ----------

    pub fn eval_block(&mut self, b: &Block, hint: Option<&Ty>) -> R<Value> {
        self.push_scope();
        let r = self.eval_block_inner(b, hint);
        self.pop_scope();
        r
    }

    fn eval_block_inner(&mut self, b: &Block, hint: Option<&Ty>) -> R<Value> {
        for s in &b.stmts {
            match s {
                Stmt::Let(p, ty, init, els) => {
                    let v = match init {
                        Some(e) => {
                            let v = self.eval(e, ty.as_ref())?;
                            let v = self.coerce(v, ty.as_ref());
                            copy_on_move(v)
                        }
                        None => Value::Unit,
                    };
                    if let Some(eb) = els {
                        if !self.pat_matches(p, &v)? {
                            self.eval_block(eb, None)?;
                            return rt_err("let-else block did not diverge");
                        }
                    }
                    self.bind_pat(p, v)?;
                }
                Stmt::Expr(e) => {
                    self.eval(e, None)?;
                }
                Stmt::Item(i) => {
                    // nested items are hoisted
                    match i {
                        Item::Fn(f) => {
                            self.fns.insert(f.name.clone(), f.clone());
                        }
                        Item::Struct(sd) => {
                            self.structs.insert(sd.name.clone(), sd.clone());
                        }
                        _ => {}
                    }
                }
            }
        }
        match &b.tail {
            Some(e) => {
                let v = self.eval(e, hint)?;
                Ok(self.coerce(v, hint))
            }
            None => Ok(Value::Unit),
        }
    }

    // ---------- patterns ----------

    pub fn bind_pat(&mut self, p: &Pat, v: Value) -> R<()> {
        if !self.match_bind(p, &v, true)? {
            return rt_err("refutable pattern in let did not match");
        }
        Ok(())
    }

    pub fn pat_matches(&mut self, p: &Pat, v: &Value) -> R<bool> {
        self.match_bind(p, v, false)
    }

    /// Match `v` against `p`; when `bind` is set, introduce the bindings.
    pub fn match_bind(&mut self, p: &Pat, v: &Value, bind: bool) -> R<bool> {
        match p {
            Pat::Wild | Pat::Rest => Ok(true),
            Pat::Bind(n, sub) => {
                if let Some(sp) = sub {
                    if !self.match_bind(sp, v, bind)? {
                        return Ok(false);
                    }
                }
                if bind {
                    self.bind(n, v.clone());
                }
                Ok(true)
            }
            Pat::Ref(inner) => {
                let d = deref(v.clone());
                self.match_bind(inner, &d, bind)
            }
            Pat::Lit(e) => {
                let lit = self.eval(e, None)?;
                Ok(value_eq(&lit, v))
            }
            Pat::Range(lo, hi, incl) => {
                let d = deref(v.clone());
                if let Some(lo) = lo {
                    let l = self.eval(lo, None)?;
                    if value_cmp(&d, &l) == Some(std::cmp::Ordering::Less) {
                        return Ok(false);
                    }
                }
                if let Some(hi) = hi {
                    let h = self.eval(hi, None)?;
                    match value_cmp(&d, &h) {
                        Some(std::cmp::Ordering::Greater) => return Ok(false),
                        Some(std::cmp::Ordering::Equal) if !incl => return Ok(false),
                        None => return Ok(false),
                        _ => {}
                    }
                }
                Ok(true)
            }
            Pat::Or(ps) => {
                for q in ps {
                    if self.match_bind(q, v, false)? {
                        if bind {
                            self.match_bind(q, v, true)?;
                        }
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Pat::Tuple(ps) => {
                let d = deref(v.clone());
                let items: Vec<Value> = match &d {
                    Value::Tuple(t) => (**t).clone(),
                    _ => return Ok(false),
                };
                self.match_seq(ps, &items, bind)
            }
            Pat::Slice(ps) => {
                let d = deref(v.clone());
                let items = match &d {
                    Value::Str(s) => s.borrow().chars().map(Value::Char).collect(),
                    _ => match vec_items(&d) {
                        Some(x) => x,
                        None => return Ok(false),
                    },
                };
                self.match_seq(ps, &items, bind)
            }
            Pat::TupleStruct(path, ps) => {
                let d = deref(v.clone());
                let last = path.last().unwrap();
                match &d {
                    Value::Variant(n, payload) => {
                        if n != last {
                            return Ok(false);
                        }
                        let items = (**payload).clone();
                        self.match_seq(ps, &items, bind)
                    }
                    Value::Struct(sv) => {
                        let items = sv.borrow().fields.clone();
                        self.match_seq(ps, &items, bind)
                    }
                    _ => Ok(false),
                }
            }
            Pat::Struct(_, fs) => {
                let d = deref(v.clone());
                if let Value::Struct(sv) = &d {
                    for (f, fp) in fs {
                        let idx = sv.borrow().def.fields.iter().position(|(n, _)| n == f);
                        let fv = match idx {
                            Some(i) => Value::Ref(Rc::new(Place::Field(sv.clone(), i))),
                            None => return rt_err(format!("no field `{}`", f)),
                        };
                        if !self.match_bind(fp, &fv, bind)? {
                            return Ok(false);
                        }
                    }
                    return Ok(true);
                }
                Ok(false)
            }
            Pat::Path(path) => {
                let d = deref(v.clone());
                let last = path.last().unwrap();
                match &d {
                    Value::Variant(n, _) => Ok(n == last),
                    _ => {
                        let c = self.eval_path(path, &[], None)?;
                        Ok(value_eq(&c, &d))
                    }
                }
            }
        }
    }

    fn match_seq(&mut self, ps: &[Pat], items: &[Value], bind: bool) -> R<bool> {
        let rest = ps.iter().position(|p| matches!(p, Pat::Rest));
        match rest {
            None => {
                if ps.len() != items.len() {
                    return Ok(false);
                }
                for (p, it) in ps.iter().zip(items) {
                    if !self.match_bind(p, it, bind)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Some(r) => {
                let after = ps.len() - r - 1;
                if items.len() < r + after {
                    return Ok(false);
                }
                for (p, it) in ps[..r].iter().zip(items) {
                    if !self.match_bind(p, it, bind)? {
                        return Ok(false);
                    }
                }
                for (p, it) in ps[r + 1..].iter().zip(&items[items.len() - after..]) {
                    if !self.match_bind(p, it, bind)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
        }
    }

    // ---------- places ----------

    pub fn eval_place(&mut self, e: &Expr) -> R<Place> {
        match e {
            Expr::Path(p, _) if p.len() == 1 => match self.lookup(&p[0]) {
                Some(c) => Ok(follow(Place::Var(c))),
                None => {
                    let v = self.eval(e, None)?;
                    Ok(Place::Var(Rc::new(RefCell::new(v))))
                }
            },
            Expr::Field(base, name, cache) => {
                let b = self.eval_noncopy(base)?;
                match b {
                    Value::Struct(sv) => {
                        let idx = {
                            let s = sv.borrow();
                            let c = cache.get();
                            if c < s.def.fields.len() && s.def.fields[c].0 == *name {
                                c
                            } else {
                                match s.def.fields.iter().position(|(n, _)| n == name) {
                                    Some(i) => {
                                        cache.set(i);
                                        i
                                    }
                                    None => return rt_err(format!("no field `{}` on {}", name, s.def.name)),
                                }
                            }
                        };
                        Ok(follow(Place::Field(sv, idx)))
                    }
                    v => rt_err(format!("field `{}` of a {}", name, v.type_name())),
                }
            }
            Expr::TupleField(base, i) => {
                let bp = self.eval_place(base)?;
                match deref(bp.get()) {
                    Value::Struct(sv) => Ok(follow(Place::Field(sv, *i))),
                    Value::Tuple(_) => Ok(follow(Place::Tup(Box::new(bp), *i))),
                    v => rt_err(format!(".{} of a {}", i, v.type_name())),
                }
            }
            Expr::Index(base, idx) => {
                let b = self.eval_noncopy(base)?;
                let i = self.eval(idx, None)?;
                match (&b, deref(i.clone())) {
                    (Value::Vec(r, _), Value::Int(k, _)) => {
                        let len = r.borrow().len();
                        if k < 0 || k as usize >= len {
                            return panic(format!("index out of bounds: the len is {} but the index is {}", len, k));
                        }
                        Ok(follow(Place::Elem(r.clone(), k as usize)))
                    }
                    (Value::Slice(r, a, bnd), Value::Int(k, _)) => {
                        let len = bnd - a;
                        if k < 0 || k as usize >= len {
                            return panic(format!("index out of bounds: the len is {} but the index is {}", len, k));
                        }
                        Ok(follow(Place::Elem(r.clone(), a + k as usize)))
                    }
                    (Value::Map(m), key) => {
                        let pos = m.borrow().iter().position(|(k, _)| value_eq(k, &key));
                        match pos {
                            Some(p) => Ok(Place::MapVal(m.clone(), p)),
                            None => panic("key not found in HashMap"),
                        }
                    }
                    _ => {
                        let v = self.index_value(b, i)?;
                        Ok(Place::Var(Rc::new(RefCell::new(v))))
                    }
                }
            }
            Expr::Deref(inner) => {
                let v = self.eval(inner, None)?;
                match v {
                    Value::Ref(p) => Ok(follow((*p).clone())),
                    v => Ok(Place::Var(Rc::new(RefCell::new(v)))),
                }
            }
            _ => {
                let v = self.eval(e, None)?;
                match v {
                    Value::Ref(p) => Ok(follow((*p).clone())),
                    v => Ok(Place::Var(Rc::new(RefCell::new(v)))),
                }
            }
        }
    }

    /// evaluate without copying arrays and with references followed
    pub fn eval_noncopy(&mut self, e: &Expr) -> R<Value> {
        match e {
            Expr::Path(p, _) if p.len() == 1 => match self.lookup(&p[0]) {
                Some(c) => Ok(deref(c.borrow().clone())),
                None => Ok(deref(self.eval(e, None)?)),
            },
            Expr::Field(..) | Expr::TupleField(..) | Expr::Index(..) => Ok(deref(self.eval_place(e)?.get())),
            Expr::Ref(_, inner) => self.eval_noncopy(inner),
            Expr::Deref(inner) => self.eval_noncopy(inner),
            _ => Ok(deref(self.eval(e, None)?)),
        }
    }

    // ---------- expressions ----------

    pub fn eval(&mut self, e: &Expr, hint: Option<&Ty>) -> R<Value> {
        match e {
            Expr::Lit(l) => Ok(match l {
                Lit::Int(v, suf) => {
                    let t = suf.as_ref().and_then(|s| IT::from_name(s));
                    match (t, suf.as_deref()) {
                        (Some(t), _) => Value::Int(*v as i128, t),
                        (None, Some("f64")) | (None, Some("f32")) => Value::Float(*v as f64),
                        _ => self.coerce(Value::Int(*v as i128, IT::Infer), hint),
                    }
                }
                Lit::Float(f) => Value::Float(*f),
                Lit::Str(st) => s(st),
                Lit::Char(c) => Value::Char(*c),
                Lit::Byte(b) => Value::Int(*b as i128, IT::U8),
                Lit::Bool(b) => Value::Bool(*b),
                Lit::ByteStr(st) => vecv(st.chars().map(|c| Value::Int(c as u32 as i128 & 0xff, IT::U8)).collect()),
            }),
            Expr::Path(p, g) => {
                if p.len() == 1 {
                    if let Some(c) = self.lookup(&p[0]) {
                        let v = c.borrow().clone();
                        return Ok(copy_on_move(v));
                    }
                }
                self.eval_path(p, g, hint)
            }
            Expr::Field(..) | Expr::TupleField(..) => {
                let p = self.eval_place(e)?;
                Ok(copy_on_move(p.get()))
            }
            Expr::Index(base, idx) => {
                let b = self.eval_noncopy(base)?;
                let i = self.eval(idx, None)?;
                let v = self.index_value(b, i)?;
                Ok(copy_on_move(v))
            }
            Expr::Unary(op, x) => {
                let v = deref(self.eval(x, hint)?);
                match (op, v) {
                    (UnOp::Neg, Value::Int(i, t)) => Ok(Value::Int(t.wrap(i.wrapping_neg()), t)),
                    (UnOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                    (UnOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (UnOp::Not, Value::Int(i, t)) => Ok(Value::Int(t.wrap(!i), t)),
                    (_, v) => rt_err(format!("bad operand {} for unary operator", v.type_name())),
                }
            }
            Expr::Binary(op, l, r) => {
                match op {
                    BinOp::And => {
                        let a = self.eval(l, None)?.as_bool().ok_or_else(|| Ctrl::Error("&& needs bool".into()))?;
                        if !a {
                            return Ok(Value::Bool(false));
                        }
                        let b = self.eval(r, None)?.as_bool().ok_or_else(|| Ctrl::Error("&& needs bool".into()))?;
                        return Ok(Value::Bool(b));
                    }
                    BinOp::Or => {
                        let a = self.eval(l, None)?.as_bool().ok_or_else(|| Ctrl::Error("|| needs bool".into()))?;
                        if a {
                            return Ok(Value::Bool(true));
                        }
                        let b = self.eval(r, None)?.as_bool().ok_or_else(|| Ctrl::Error("|| needs bool".into()))?;
                        return Ok(Value::Bool(b));
                    }
                    _ => {}
                }
                let arith = matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem);
                let a = self.eval(l, if arith { hint } else { None })?;
                let b = self.eval(r, if arith { hint } else { None })?;
                binop(*op, a, b)
            }
            Expr::Assign(l, r) => {
                let place = self.eval_place(l)?;
                let old_ty = match place.get() {
                    Value::Int(_, t) => Some(t),
                    _ => None,
                };
                let v = self.eval(r, None)?;
                let v = match (v, old_ty) {
                    (Value::Int(i, IT::Infer), Some(t)) => Value::Int(t.wrap(i), t),
                    (v, _) => copy_on_move(v),
                };
                place.set(v);
                Ok(Value::Unit)
            }
            Expr::AssignOp(op, l, r) => {
                let place = self.eval_place(l)?;
                let b = self.eval(r, None)?;
                let a = place.get();
                if let (BinOp::Add, Value::Str(sa)) = (op, deref(a.clone())) {
                    let add = crate::format::display_str(&b).map_err(Ctrl::Error)?;
                    sa.borrow_mut().push_str(&add);
                    return Ok(Value::Unit);
                }
                let v = binop(*op, a, b)?;
                place.set(v);
                Ok(Value::Unit)
            }
            Expr::Cast(x, t) => {
                let v = deref(self.eval(x, None)?);
                cast(v, t)
            }
            Expr::Call(f, args) => self.eval_call(f, args, hint),
            Expr::Method(recv, name, gens, args) => self.eval_method(recv, name, gens, args, hint),
            Expr::Block(b) => self.eval_block(b, hint),
            Expr::Unsafe(b) => self.eval_block(b, hint),
            Expr::If(c, then, els) => {
                if let Expr::Let(p, scrut) = &**c {
                    let v = self.eval(scrut, None)?;
                    self.push_scope();
                    let m = match self.match_bind(p, &v, true) {
                        Ok(m) => m,
                        Err(e) => {
                            self.pop_scope();
                            return Err(e);
                        }
                    };
                    if m {
                        let r = self.eval_block(then, hint);
                        self.pop_scope();
                        return r;
                    }
                    self.pop_scope();
                } else {
                    let cv = self.eval(c, None)?;
                    match cv.as_bool() {
                        Some(true) => return self.eval_block(then, hint),
                        Some(false) => {}
                        None => return rt_err("if condition is not a bool"),
                    }
                }
                match els {
                    Some(e) => self.eval(e, hint),
                    None => Ok(Value::Unit),
                }
            }
            Expr::Let(p, scrut) => {
                // a bare `let` condition (inside && chains) -- binds into the current scope
                let v = self.eval(scrut, None)?;
                let m = self.match_bind(p, &v, true)?;
                Ok(Value::Bool(m))
            }
            Expr::Match(scrut, arms, table) => {
                let v = self.eval(scrut, None)?;
                // fast path: a match on integer literals (the generated `match pc`)
                if let Value::Int(k, _) = deref(v.clone()) {
                    if table.borrow().is_none() {
                        let t = build_jump_table(arms).map(densify).unwrap_or_default();
                        *table.borrow_mut() = Some(Rc::new(t));
                    }
                    let tab = table.borrow().clone().unwrap();
                    if !tab.is_empty() {
                        let idx = match tab.get(&k) {
                            Some(i) => Some(i),
                            None => arms.iter().position(|a| matches!(a.pat, Pat::Wild | Pat::Bind(..)) && a.guard.is_none()),
                        };
                        if let Some(i) = idx {
                            let arm = &arms[i];
                            if let Pat::Bind(n, None) = &arm.pat {
                                self.push_scope();
                                self.bind(n, v.clone());
                                let r = self.eval(&arm.body, hint);
                                self.pop_scope();
                                return r;
                            }
                            return self.eval(&arm.body, hint);
                        }
                    }
                }
                for arm in arms {
                    self.push_scope();
                    let m = match self.match_bind(&arm.pat, &v, true) {
                        Ok(m) => m,
                        Err(e) => {
                            self.pop_scope();
                            return Err(e);
                        }
                    };
                    if m {
                        if let Some(g) = &arm.guard {
                            match self.eval(g, None) {
                                Ok(gv) => {
                                    if gv.as_bool() != Some(true) {
                                        self.pop_scope();
                                        continue;
                                    }
                                }
                                Err(e) => {
                                    self.pop_scope();
                                    return Err(e);
                                }
                            }
                        }
                        let r = self.eval(&arm.body, hint);
                        self.pop_scope();
                        return r;
                    }
                    self.pop_scope();
                }
                rt_err("no match arm matched")
            }
            Expr::Loop(label, b) => loop {
                self.tick()?;
                match self.eval_block(b, None) {
                    Ok(_) => {}
                    Err(Ctrl::Break(l, v)) if label_ok(&l, label) => return Ok(v),
                    Err(Ctrl::Continue(l)) if label_ok(&l, label) => {}
                    Err(e) => return Err(e),
                }
            },
            Expr::While(label, c, b) => {
                loop {
                    self.tick()?;
                    self.push_scope();
                    let go = if let Expr::Let(p, scrut) = &**c {
                        match self.eval(scrut, None).and_then(|v| self.match_bind(p, &v, true)) {
                            Ok(m) => m,
                            Err(e) => {
                                self.pop_scope();
                                return Err(e);
                            }
                        }
                    } else {
                        match self.eval(c, None) {
                            Ok(v) => v.as_bool() == Some(true),
                            Err(e) => {
                                self.pop_scope();
                                return Err(e);
                            }
                        }
                    };
                    if !go {
                        self.pop_scope();
                        break;
                    }
                    let r = self.eval_block(b, None);
                    self.pop_scope();
                    match r {
                        Ok(_) => {}
                        Err(Ctrl::Break(l, _)) if label_ok(&l, label) => break,
                        Err(Ctrl::Continue(l)) if label_ok(&l, label) => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok(Value::Unit)
            }
            Expr::For(label, p, it, b) => {
                let iter = if let Expr::Ref(true, inner) = &**it {
                    // `for x in &mut v[..]`: the loop variable refers into v
                    let v = match &**inner {
                        Expr::Index(base, idx) => {
                            let bv = self.eval_noncopy(base)?;
                            let iv = deref(self.eval(idx, None)?);
                            if let Value::Range(..) = iv {
                                self.slice_view(bv, iv)
                            } else {
                                self.eval_noncopy(inner)
                            }
                        }
                        _ => self.eval_noncopy(inner),
                    };
                    match v.map(deref) {
                        Ok(Value::Slice(r, a, e)) => Rc::new(RefCell::new(IterV::Buf(
                            (a..e).map(|i| Value::Ref(Rc::new(Place::Elem(r.clone(), i)))).collect(),
                        ))),
                        Ok(Value::Vec(r, _)) => {
                            let n = r.borrow().len();
                            Rc::new(RefCell::new(IterV::Buf((0..n).map(|i| Value::Ref(Rc::new(Place::Elem(r.clone(), i)))).collect())))
                        }
                        Ok(v) => self.into_iter(v)?,
                        Err(e) => return Err(e),
                    }
                } else {
                    let itv = self.eval(it, None)?;
                    self.into_iter(itv)?
                };
                loop {
                    self.tick()?;
                    let next = iter_next(&iter);
                    let item = match next {
                        Some(x) => x,
                        None => break,
                    };
                    self.push_scope();
                    if let Err(e) = self.bind_pat(p, item) {
                        self.pop_scope();
                        return Err(e);
                    }
                    let r = self.eval_block(b, None);
                    self.pop_scope();
                    match r {
                        Ok(_) => {}
                        Err(Ctrl::Break(l, _)) if label_ok(&l, label) => break,
                        Err(Ctrl::Continue(l)) if label_ok(&l, label) => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok(Value::Unit)
            }
            Expr::Break(l, v) => {
                let v = match v {
                    Some(e) => self.eval(e, None)?,
                    None => Value::Unit,
                };
                Err(Ctrl::Break(l.clone(), v))
            }
            Expr::Continue(l) => Err(Ctrl::Continue(l.clone())),
            Expr::Return(v) => {
                let rt = self.ret_ty.clone();
                let v = match v {
                    Some(e) => self.eval(e, rt.as_ref())?,
                    None => Value::Unit,
                };
                Err(Ctrl::Return(v))
            }
            Expr::Range(a, b, incl) => {
                let mut ty = IT::Infer;
                let mut lo = None;
                let mut hi = None;
                if let Some(a) = a {
                    match deref(self.eval(a, None)?) {
                        Value::Int(v, t) => {
                            lo = Some(v);
                            ty = t;
                        }
                        v => return rt_err(format!("range bound is a {}", v.type_name())),
                    }
                }
                if let Some(b) = b {
                    match deref(self.eval(b, None)?) {
                        Value::Int(v, t) => {
                            hi = Some(v);
                            if ty == IT::Infer {
                                ty = t;
                            }
                        }
                        v => return rt_err(format!("range bound is a {}", v.type_name())),
                    }
                }
                Ok(Value::Range(lo, hi, *incl, ty))
            }
            Expr::Closure(params, body) => Ok(Value::Closure(Rc::new(Closure {
                params: params.clone(),
                body: body.clone(),
                env: self.env.clone(),
                self_ty: self.self_ty.clone(),
            }))),
            Expr::Ref(m, inner) => {
                if *m {
                    match &**inner {
                        Expr::Index(base, idx) => {
                            // &mut v[a..b] -> a mutable view
                            let b = self.eval_noncopy(base)?;
                            let i = deref(self.eval(idx, None)?);
                            if let Value::Range(..) = i {
                                return self.slice_view(b, i);
                            }
                        }
                        Expr::Path(..) | Expr::Field(..) | Expr::TupleField(..) | Expr::Deref(_) => {}
                        _ => return self.eval(inner, hint),
                    }
                    let p = self.eval_place(inner)?;
                    return Ok(Value::Ref(Rc::new(p)));
                }
                match &**inner {
                    Expr::Path(..) | Expr::Field(..) | Expr::TupleField(..) => self.eval_noncopy(inner),
                    _ => self.eval(inner, hint),
                }
            }
            Expr::Deref(inner) => {
                let v = self.eval(inner, None)?;
                Ok(copy_on_move(deref(v)))
            }
            Expr::Tuple(es) => {
                if es.is_empty() {
                    return Ok(Value::Unit);
                }
                let hints: Vec<Option<Ty>> = match hint.map(|h| h.strip_ref()) {
                    Some(Ty::Tuple(ts)) => ts.iter().map(|t| Some(t.clone())).collect(),
                    _ => vec![None; es.len()],
                };
                let mut vs = Vec::with_capacity(es.len());
                for (i, x) in es.iter().enumerate() {
                    let h = hints.get(i).cloned().flatten();
                    let v = self.eval(x, h.as_ref())?;
                    vs.push(copy_on_move(self.coerce(v, h.as_ref())));
                }
                Ok(Value::Tuple(Rc::new(vs)))
            }
            Expr::Array(es) | Expr::Vec(es) => {
                let eh = hint.and_then(|h| h.generic(0)).cloned();
                let mut vs = Vec::with_capacity(es.len());
                for x in es {
                    let v = self.eval(x, eh.as_ref())?;
                    vs.push(copy_on_move(self.coerce(v, eh.as_ref())));
                }
                Ok(Value::Vec(Rc::new(RefCell::new(vs)), matches!(e, Expr::Array(_))))
            }
            Expr::Repeat(x, n) | Expr::VecRepeat(x, n) => {
                let eh = hint.and_then(|h| h.generic(0)).cloned();
                let v = self.eval(x, eh.as_ref())?;
                let v = self.coerce(v, eh.as_ref());
                let n = match deref(self.eval(n, None)?) {
                    Value::Int(n, _) => n,
                    _ => return rt_err("array length is not an integer"),
                };
                if n < 0 || n > 100_000_000 {
                    return panic("capacity overflow");
                }
                let vs: Vec<Value> = (0..n).map(|_| v.deep_clone()).collect();
                Ok(Value::Vec(Rc::new(RefCell::new(vs)), matches!(e, Expr::Repeat(..))))
            }
            Expr::StructLit(path, fields, base) => {
                let name = self.resolve_type_name(path);
                let def = match self.structs.get(&name) {
                    Some(d) => d.clone(),
                    None => return rt_err(format!("unknown struct `{}`", name)),
                };
                let mut vals: Vec<Option<Value>> = vec![None; def.fields.len()];
                for (f, x) in fields {
                    let idx = match def.fields.iter().position(|(n, _)| n == f) {
                        Some(i) => i,
                        None => return rt_err(format!("no field `{}` on {}", f, name)),
                    };
                    let fty = def.fields[idx].1.clone();
                    let v = self.eval(x, Some(&fty))?;
                    vals[idx] = Some(copy_on_move(self.coerce(v, Some(&fty))));
                }
                if let Some(b) = base {
                    let bv = deref(self.eval(b, None)?);
                    if let Value::Struct(sv) = bv {
                        let sb = sv.borrow();
                        for (i, slot) in vals.iter_mut().enumerate() {
                            if slot.is_none() {
                                *slot = Some(sb.fields[i].deep_clone());
                            }
                        }
                    }
                }
                let mut out = Vec::with_capacity(vals.len());
                for (i, v) in vals.into_iter().enumerate() {
                    match v {
                        Some(v) => out.push(v),
                        None => return rt_err(format!("missing field `{}` in {}", def.fields[i].0, name)),
                    }
                }
                Ok(Value::Struct(Rc::new(RefCell::new(SVal { def, fields: out }))))
            }
            Expr::Try(x) => {
                let v = deref(self.eval(x, None)?);
                match &v {
                    Value::Variant(n, p) if &**n == "Some" || &**n == "Ok" => Ok(p[0].clone()),
                    Value::Variant(n, _) if &**n == "None" || &**n == "Err" => Err(Ctrl::Return(v.clone())),
                    _ => rt_err("`?` on a value that is not Option or Result"),
                }
            }
            Expr::Format(name, f) => self.eval_format(name, f),
            Expr::Matches(x, p, g) => {
                let v = self.eval(x, None)?;
                self.push_scope();
                let r = (|| -> R<bool> {
                    if !self.match_bind(p, &v, true)? {
                        return Ok(false);
                    }
                    if let Some(g) = g {
                        return Ok(self.eval(g, None)?.as_bool() == Some(true));
                    }
                    Ok(true)
                })();
                self.pop_scope();
                Ok(Value::Bool(r?))
            }
        }
    }

    pub fn tick(&mut self) -> R<()> {
        self.steps += 1;
        if self.steps > self.step_limit {
            return panic("step limit reached (the program ran too long)");
        }
        Ok(())
    }

    pub fn resolve_type_name(&self, path: &[Name]) -> Name {
        let last = path.last().unwrap().clone();
        if &*last == "Self" {
            if let Some(s) = &self.self_ty {
                return s.clone();
            }
        }
        last
    }

    fn slice_view(&mut self, b: Value, range: Value) -> R<Value> {
        let (r, base, len) = match b {
            Value::Vec(r, _) => {
                let l = r.borrow().len();
                (r, 0, l)
            }
            Value::Slice(r, a, e) => (r, a, e - a),
            v => return rt_err(format!("cannot slice a {}", v.type_name())),
        };
        let (a, e) = range_bounds(&range, len)?;
        Ok(Value::Slice(r, base + a, base + e))
    }

    pub fn index_value(&mut self, b: Value, i: Value) -> R<Value> {
        let b = deref(b);
        let i = deref(i);
        match (&b, &i) {
            (Value::Vec(r, _), Value::Int(k, _)) => {
                let v = r.borrow();
                if *k < 0 || *k as usize >= v.len() {
                    return panic(format!("index out of bounds: the len is {} but the index is {}", v.len(), k));
                }
                Ok(v[*k as usize].clone())
            }
            (Value::Slice(r, a, e), Value::Int(k, _)) => {
                if *k < 0 || *k as usize >= e - a {
                    return panic(format!("index out of bounds: the len is {} but the index is {}", e - a, k));
                }
                Ok(r.borrow()[a + *k as usize].clone())
            }
            (Value::Vec(..), Value::Range(..)) | (Value::Slice(..), Value::Range(..)) => {
                let items = vec_items(&b).unwrap();
                let (x, y) = range_bounds(&i, items.len())?;
                Ok(Value::Slice(
                    match &b {
                        Value::Vec(r, _) | Value::Slice(r, _, _) => r.clone(),
                        _ => unreachable!(),
                    },
                    x + if let Value::Slice(_, a, _) = &b { *a } else { 0 },
                    y + if let Value::Slice(_, a, _) = &b { *a } else { 0 },
                ))
            }
            (Value::Str(st), Value::Range(..)) => {
                let st = st.borrow();
                let (x, y) = range_bounds(&i, st.len())?;
                match st.get(x..y) {
                    Some(sub) => Ok(s(sub)),
                    None => panic(format!("byte index {} is not a char boundary", x)),
                }
            }
            (Value::Map(m), key) => {
                let m = m.borrow();
                match m.iter().find(|(k, _)| value_eq(k, key)) {
                    Some((_, v)) => Ok(v.clone()),
                    None => panic("key not found in HashMap"),
                }
            }
            _ => rt_err(format!("cannot index a {} with a {}", b.type_name(), i.type_name())),
        }
    }

    fn eval_format(&mut self, name: &Name, f: &Rc<Fmt>) -> R<Value> {
        let npre = match &**name {
            "write" | "writeln" | "assert" | "debug_assert" => 1,
            "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => 2,
            _ => 0,
        };
        let mut pre = Vec::new();
        for a in f.args.iter().take(npre) {
            pre.push(a);
        }
        // assertions decide first whether the message is needed at all
        match &**name {
            "assert" | "debug_assert" => {
                if self.eval(pre[0], None)?.as_bool() == Some(true) {
                    return Ok(Value::Unit);
                }
            }
            "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => {
                let a = self.eval(pre[0], None)?;
                let b = self.eval(pre[1], None)?;
                let eq = value_eq(&a, &b);
                if eq == name.ends_with("eq") {
                    return Ok(Value::Unit);
                }
            }
            _ => {}
        }
        let mut args = Vec::new();
        for a in f.args.iter().skip(npre) {
            args.push(self.eval(a, None)?);
        }
        let mut named = Vec::new();
        for (n, a) in &f.named {
            named.push((n.clone(), self.eval(a, None)?));
        }
        let text = self.render_fmt(&f.pieces, &args, &named)?;
        match &**name {
            "format" => Ok(string(text)),
            "print" => self.emit(&text, false),
            "println" => self.emit(&format!("{}\n", text), false),
            "eprint" => self.emit(&text, true),
            "eprintln" => self.emit(&format!("{}\n", text), true),
            "panic" | "unreachable" | "todo" | "unimplemented" => {
                let msg = if f.pieces.is_empty() {
                    match &**name {
                        "panic" => "explicit panic".to_string(),
                        "unreachable" => "internal error: entered unreachable code".to_string(),
                        _ => "not yet implemented".to_string(),
                    }
                } else if &**name == "unreachable" {
                    format!("internal error: entered unreachable code: {}", text)
                } else {
                    text
                };
                panic(msg)
            }
            "write" | "writeln" => {
                let dest = deref(self.eval(pre[0], None)?);
                let t = if &**name == "writeln" { format!("{}\n", text) } else { text };
                match dest {
                    Value::Str(st) => {
                        st.borrow_mut().push_str(&t);
                    }
                    Value::Variant(n, _) if &*n == "Stdout" => {
                        self.emit(&t, false)?;
                    }
                    Value::Variant(n, _) if &*n == "Stderr" => {
                        self.emit(&t, true)?;
                    }
                    v => return rt_err(format!("write! into a {}", v.type_name())),
                }
                Ok(ok(Value::Unit))
            }
            _ => {
                // failed assertion
                let msg = if f.pieces.is_empty() { format!("assertion failed in {}!", name) } else { text };
                panic(msg)
            }
        }
    }

    pub fn emit(&mut self, t: &str, err: bool) -> R<Value> {
        let buf = if err { &mut self.stderr } else { &mut self.stdout };
        buf.push_str(t);
        if buf.len() > self.out_limit {
            return panic("output limit reached (more than 4 MB of output)");
        }
        Ok(Value::Unit)
    }

    pub fn render_fmt(&mut self, pieces: &[FmtPiece], args: &[Value], named: &[(Name, Value)]) -> R<String> {
        let mut out = String::new();
        let mut next = 0usize;
        let lookup_named = |this: &mut Self, n: &Name| -> R<Value> {
            if let Some((_, v)) = named.iter().find(|(k, _)| k == n) {
                return Ok(v.clone());
            }
            match this.lookup(n) {
                Some(c) => Ok(c.borrow().clone()),
                None => rt_err(format!("format argument `{}` not found", n)),
            }
        };
        for p in pieces {
            match p {
                FmtPiece::Lit(l) => out.push_str(l),
                FmtPiece::Arg { arg, spec } => {
                    // precision `.*` takes the next positional argument first
                    let prec = match &spec.prec {
                        None => None,
                        Some(Count::N(n)) => Some(*n),
                        Some(Count::Star) => {
                            let v = args.get(next).cloned().ok_or(Ctrl::Error("missing precision argument".into()))?;
                            next += 1;
                            Some(as_usize(&v)?)
                        }
                        Some(Count::Arg(FmtArg::Index(i))) => Some(as_usize(&args[*i])?),
                        Some(Count::Arg(FmtArg::Name(n))) => Some(as_usize(&lookup_named(self, n)?)?),
                        Some(Count::Arg(FmtArg::Next)) => None,
                    };
                    let width = match &spec.width {
                        None => None,
                        Some(Count::N(n)) => Some(*n),
                        Some(Count::Arg(FmtArg::Index(i))) => Some(as_usize(&args[*i])?),
                        Some(Count::Arg(FmtArg::Name(n))) => Some(as_usize(&lookup_named(self, n)?)?),
                        _ => None,
                    };
                    let v = match arg {
                        FmtArg::Next => {
                            let v = args.get(next).cloned().ok_or(Ctrl::Error("missing format argument".into()))?;
                            next += 1;
                            v
                        }
                        FmtArg::Index(i) => args.get(*i).cloned().ok_or(Ctrl::Error("missing format argument".into()))?,
                        FmtArg::Name(n) => lookup_named(self, n)?,
                    };
                    out.push_str(&format_one(&v, spec, width, prec).map_err(Ctrl::Error)?);
                }
            }
        }
        Ok(out)
    }

    pub fn into_iter(&mut self, v: Value) -> R<Rc<RefCell<IterV>>> {
        match deref(v) {
            Value::Iter(it) => Ok(it),
            Value::Range(lo, hi, incl, ty) => {
                let lo = lo.unwrap_or(0);
                let end = match hi {
                    Some(h) => {
                        if incl {
                            h + 1
                        } else {
                            h
                        }
                    }
                    None => i128::MAX,
                };
                Ok(Rc::new(RefCell::new(IterV::Range { next: lo, end, ty })))
            }
            Value::Map(m) => {
                let items: Vec<Value> =
                    m.borrow().iter().map(|(k, v)| Value::Tuple(Rc::new(vec![k.clone(), v.clone()]))).collect();
                Ok(Rc::new(RefCell::new(IterV::Buf(items.into()))))
            }
            Value::Variant(n, p) if &*n == "Some" || &*n == "Ok" => {
                Ok(Rc::new(RefCell::new(IterV::Buf(vec![p[0].clone()].into()))))
            }
            Value::Variant(n, _) if &*n == "None" || &*n == "Err" => Ok(Rc::new(RefCell::new(IterV::Buf(Default::default())))),
            v => match vec_items(&v) {
                Some(items) => Ok(Rc::new(RefCell::new(IterV::Buf(items.into())))),
                None => rt_err(format!("cannot iterate over a {}", v.type_name())),
            },
        }
    }
}

pub fn iter_next(it: &Rc<RefCell<IterV>>) -> Option<Value> {
    let mut b = it.borrow_mut();
    match &mut *b {
        IterV::Buf(d) => d.pop_front(),
        IterV::Range { next, end, ty } => {
            if *next < *end {
                let v = *next;
                *next += 1;
                Some(Value::Int(v, *ty))
            } else {
                None
            }
        }
    }
}

pub fn as_usize(v: &Value) -> R<usize> {
    match deref(v.clone()) {
        Value::Int(i, _) if i >= 0 => Ok(i as usize),
        v => rt_err(format!("expected a usize, got a {}", v.type_name())),
    }
}

pub fn range_bounds(r: &Value, len: usize) -> R<(usize, usize)> {
    match r {
        Value::Range(lo, hi, incl, _) => {
            let a = lo.unwrap_or(0);
            let b = match hi {
                Some(h) => {
                    if *incl {
                        h + 1
                    } else {
                        *h
                    }
                }
                None => len as i128,
            };
            if a > b {
                return panic(format!("slice index starts at {} but ends at {}", a, b));
            }
            if b > len as i128 || a < 0 {
                return panic(format!("range end index {} out of range for slice of length {}", b, len));
            }
            Ok((a as usize, b as usize))
        }
        _ => rt_err("not a range"),
    }
}

fn label_ok(got: &Option<Name>, mine: &Option<Name>) -> bool {
    match got {
        None => true,
        Some(l) => mine.as_ref() == Some(l),
    }
}

/// a place whose value is a reference stands for the referent
fn follow(p: Place) -> Place {
    let mut p = p;
    loop {
        let v = p.get();
        match v {
            Value::Ref(r) => p = (*r).clone(),
            _ => return p,
        }
    }
}

/// fixed-size arrays are Copy: moving one out of a place copies it
pub fn copy_on_move(v: Value) -> Value {
    match &v {
        Value::Vec(r, true) => Value::Vec(Rc::new(RefCell::new(r.borrow().clone())), true),
        _ => v,
    }
}

fn lit_int(e: &Expr) -> Option<i128> {
    match e {
        Expr::Lit(Lit::Int(v, _)) => Some(*v as i128),
        Expr::Lit(Lit::Byte(b)) => Some(*b as i128),
        Expr::Unary(UnOp::Neg, x) => lit_int(x).map(|v| -v),
        _ => None,
    }
}

fn densify(m: HashMap<i128, usize>) -> JumpTable {
    let lo = m.keys().min().copied().unwrap_or(0);
    let hi = m.keys().max().copied().unwrap_or(0);
    if !m.is_empty() && hi - lo < 1_000_000 && ((hi - lo + 1) as usize) <= m.len() * 4 + 16 {
        let mut dense = vec![u32::MAX; (hi - lo + 1) as usize];
        for (k, v) in &m {
            dense[(k - lo) as usize] = *v as u32;
        }
        JumpTable { base: lo, dense, sparse: HashMap::new() }
    } else {
        JumpTable { base: 0, dense: vec![], sparse: m }
    }
}

fn build_jump_table(arms: &[Arm]) -> Option<HashMap<i128, usize>> {
    let mut t = HashMap::new();
    for (i, a) in arms.iter().enumerate() {
        if a.guard.is_some() {
            return None;
        }
        match &a.pat {
            Pat::Lit(e) => {
                let v = lit_int(e)?;
                t.entry(v).or_insert(i);
            }
            Pat::Wild | Pat::Bind(_, None) => {
                if i != arms.len() - 1 {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(t)
}

fn unify(a: IT, b: IT) -> IT {
    if a == IT::Infer {
        b
    } else {
        a
    }
}

pub fn binop(op: BinOp, a: Value, b: Value) -> R<Value> {
    let a = deref(a);
    let b = deref(b);
    use BinOp::*;
    match (&a, &b) {
        (Value::Int(x, tx), Value::Int(y, ty)) => {
            let t = unify(*tx, *ty);
            let (x, y) = (*x, *y);
            let r = match op {
                Add => x.wrapping_add(y),
                Sub => x.wrapping_sub(y),
                Mul => x.wrapping_mul(y),
                Div => {
                    if y == 0 {
                        return panic("attempt to divide by zero");
                    }
                    x.wrapping_div(y)
                }
                Rem => {
                    if y == 0 {
                        return panic("attempt to calculate the remainder with a divisor of zero");
                    }
                    x.wrapping_rem(y)
                }
                BitAnd => x & y,
                BitOr => x | y,
                BitXor => x ^ y,
                Shl => {
                    let tt = *tx;
                    return Ok(Value::Int(tt.wrap(x.wrapping_shl(y as u32)), tt));
                }
                Shr => {
                    let tt = *tx;
                    return Ok(Value::Int(tt.wrap(x >> (y as u32).min(127)), tt));
                }
                Eq => return Ok(Value::Bool(x == y)),
                Ne => return Ok(Value::Bool(x != y)),
                Lt => return Ok(Value::Bool(x < y)),
                Le => return Ok(Value::Bool(x <= y)),
                Gt => return Ok(Value::Bool(x > y)),
                Ge => return Ok(Value::Bool(x >= y)),
                And | Or => unreachable!(),
            };
            Ok(Value::Int(t.wrap(r), t))
        }
        (Value::Float(_), Value::Float(_)) | (Value::Float(_), Value::Int(_, IT::Infer)) | (Value::Int(_, IT::Infer), Value::Float(_)) => {
            let x = match a {
                Value::Float(f) => f,
                Value::Int(i, _) => i as f64,
                _ => unreachable!(),
            };
            let y = match b {
                Value::Float(f) => f,
                Value::Int(i, _) => i as f64,
                _ => unreachable!(),
            };
            Ok(match op {
                Add => Value::Float(x + y),
                Sub => Value::Float(x - y),
                Mul => Value::Float(x * y),
                Div => Value::Float(x / y),
                Rem => Value::Float(x % y),
                Eq => Value::Bool(x == y),
                Ne => Value::Bool(x != y),
                Lt => Value::Bool(x < y),
                Le => Value::Bool(x <= y),
                Gt => Value::Bool(x > y),
                Ge => Value::Bool(x >= y),
                _ => return rt_err("bad float operator"),
            })
        }
        (Value::Bool(x), Value::Bool(y)) => Ok(Value::Bool(match op {
            Eq => x == y,
            Ne => x != y,
            BitAnd => *x & *y,
            BitOr => *x | *y,
            BitXor => *x ^ *y,
            Lt => !*x & *y,
            Gt => *x & !*y,
            Le => x <= y,
            Ge => x >= y,
            _ => return rt_err("bad bool operator"),
        })),
        (Value::Str(x), _) if op == Add => {
            let add = crate::format::display_str(&b).map_err(Ctrl::Error)?;
            let mut n = x.borrow().clone();
            n.push_str(&add);
            Ok(string(n))
        }
        _ => match op {
            Eq => Ok(Value::Bool(value_eq(&a, &b))),
            Ne => Ok(Value::Bool(!value_eq(&a, &b))),
            Lt | Le | Gt | Ge => {
                let o = value_cmp(&a, &b);
                use std::cmp::Ordering::*;
                Ok(Value::Bool(match (op, o) {
                    (_, None) => false,
                    (Lt, Some(o)) => o == Less,
                    (Le, Some(o)) => o != Greater,
                    (Gt, Some(o)) => o == Greater,
                    (Ge, Some(o)) => o != Less,
                    _ => unreachable!(),
                }))
            }
            _ => rt_err(format!("cannot apply {:?} to {} and {}", op, a.type_name(), b.type_name())),
        },
    }
}

pub fn cast(v: Value, t: &Ty) -> R<Value> {
    let name = match t.last() {
        Some(n) => n.to_string(),
        None => return Ok(v),
    };
    if let Some(it) = IT::from_name(&name) {
        let i: i128 = match v {
            Value::Int(i, _) => i,
            Value::Float(f) => {
                // saturating float -> int, NaN -> 0
                if f.is_nan() {
                    0
                } else {
                    let f = f.trunc();
                    if f <= it.min() as f64 {
                        it.min()
                    } else if f >= it.max() as f64 {
                        it.max()
                    } else {
                        f as i128
                    }
                }
            }
            Value::Char(c) => c as u32 as i128,
            Value::Bool(b) => b as i128,
            v => return rt_err(format!("cannot cast a {} to {}", v.type_name(), name)),
        };
        return Ok(Value::Int(it.wrap(i), it));
    }
    match name.as_str() {
        "f64" | "f32" => match v {
            Value::Int(i, _) => Ok(Value::Float(i as f64)),
            Value::Float(f) => Ok(Value::Float(if name == "f32" { f as f32 as f64 } else { f })),
            v => rt_err(format!("cannot cast a {} to f64", v.type_name())),
        },
        "char" => match v {
            Value::Int(i, _) => Ok(Value::Char(char::from_u32((i & 0xff) as u32).unwrap_or('\0'))),
            Value::Char(c) => Ok(Value::Char(c)),
            v => rt_err(format!("cannot cast a {} to char", v.type_name())),
        },
        "bool" => Ok(v),
        _ => Ok(v),
    }
}
