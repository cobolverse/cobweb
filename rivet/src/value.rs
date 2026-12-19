//! Runtime values.

use crate::ast::{Expr, Name, Pat, StructDef};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IT {
    I8,
    I16,
    I32,
    I64,
    I128,
    Isize,
    U8,
    U16,
    U32,
    U64,
    U128,
    Usize,
    Infer,
}

impl IT {
    pub fn from_name(s: &str) -> Option<IT> {
        Some(match s {
            "i8" => IT::I8,
            "i16" => IT::I16,
            "i32" => IT::I32,
            "i64" => IT::I64,
            "i128" => IT::I128,
            "isize" => IT::Isize,
            "u8" => IT::U8,
            "u16" => IT::U16,
            "u32" => IT::U32,
            "u64" => IT::U64,
            "u128" => IT::U128,
            "usize" => IT::Usize,
            _ => return None,
        })
    }
    pub fn signed(self) -> bool {
        matches!(self, IT::I8 | IT::I16 | IT::I32 | IT::I64 | IT::I128 | IT::Isize | IT::Infer)
    }
    pub fn bits(self) -> u32 {
        match self {
            IT::I8 | IT::U8 => 8,
            IT::I16 | IT::U16 => 16,
            IT::I32 | IT::U32 => 32,
            IT::I64 | IT::U64 | IT::Isize | IT::Usize => 64,
            IT::I128 | IT::U128 | IT::Infer => 128,
        }
    }
    pub fn min(self) -> i128 {
        if !self.signed() {
            0
        } else if self.bits() == 128 {
            i128::MIN
        } else {
            -(1i128 << (self.bits() - 1))
        }
    }
    pub fn max(self) -> i128 {
        if self.bits() == 128 {
            i128::MAX
        } else if self.signed() {
            (1i128 << (self.bits() - 1)) - 1
        } else {
            (1i128 << self.bits()) - 1
        }
    }
    /// two's-complement wrap into this type's range
    pub fn wrap(self, v: i128) -> i128 {
        let b = self.bits();
        if b == 128 {
            return v;
        }
        let m = 1i128 << b;
        let mut r = v.rem_euclid(m);
        if self.signed() && r > self.max() {
            r -= m;
        }
        r
    }
    pub fn unsigned_of(self) -> IT {
        match self {
            IT::I8 => IT::U8,
            IT::I16 => IT::U16,
            IT::I32 => IT::U32,
            IT::I64 => IT::U64,
            IT::I128 => IT::U128,
            IT::Isize => IT::Usize,
            t => t,
        }
    }
}

pub struct SVal {
    pub def: Rc<StructDef>,
    pub fields: Vec<Value>,
}

pub enum IterV {
    Buf(VecDeque<Value>),
    Range { next: i128, end: i128, ty: IT },
}

pub struct Closure {
    pub params: Rc<Vec<Pat>>,
    pub body: Rc<Expr>,
    pub env: Env,
    pub self_ty: Option<Name>,
}

pub type Scope = Vec<(Name, Rc<RefCell<Value>>)>;
pub type Env = Vec<Rc<RefCell<Scope>>>;

#[derive(Clone)]
pub enum Place {
    Var(Rc<RefCell<Value>>),
    Field(Rc<RefCell<SVal>>, usize),
    Elem(Rc<RefCell<Vec<Value>>>, usize),
    Tup(Box<Place>, usize),
    MapVal(Rc<RefCell<Vec<(Value, Value)>>>, usize),
}

#[derive(Clone)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(i128, IT),
    Float(f64),
    Char(char),
    Str(Rc<RefCell<String>>),
    /// a Vec; the flag marks a fixed-size array, which is copied when moved
    Vec(Rc<RefCell<Vec<Value>>>, bool),
    /// a mutable view into part of a Vec: `&mut v[a..b]`
    Slice(Rc<RefCell<Vec<Value>>>, usize, usize),
    Tuple(Rc<Vec<Value>>),
    Struct(Rc<RefCell<SVal>>),
    Variant(Name, Rc<Vec<Value>>),
    Map(Rc<RefCell<Vec<(Value, Value)>>>),
    Iter(Rc<RefCell<IterV>>),
    Range(Option<i128>, Option<i128>, bool, IT),
    Closure(Rc<Closure>),
    Func(Rc<Vec<Name>>),
    Ref(Rc<Place>),
    /// seconds since the epoch (SystemTime) or a Duration
    Time(f64),
    /// the default value a failed parse or read leaves behind
    ErrVal(Rc<String>),
    /// an open file: its bytes and the read position
    File(Rc<RefCell<(Vec<u8>, usize)>>),
}

pub fn s(st: &str) -> Value {
    Value::Str(Rc::new(RefCell::new(st.to_string())))
}
pub fn string(st: String) -> Value {
    Value::Str(Rc::new(RefCell::new(st)))
}
pub fn vecv(v: Vec<Value>) -> Value {
    Value::Vec(Rc::new(RefCell::new(v)), false)
}
pub fn some(v: Value) -> Value {
    Value::Variant(Rc::from("Some"), Rc::new(vec![v]))
}
pub fn none() -> Value {
    Value::Variant(Rc::from("None"), Rc::new(vec![]))
}
/// a None that remembers what its Some would have held, for unwrap_or_default
pub fn none_like(sample: Option<&Value>) -> Value {
    match sample {
        Some(x) => Value::Variant(Rc::from("None"), Rc::new(vec![default_like(x)])),
        None => none(),
    }
}
pub fn default_like(v: &Value) -> Value {
    match deref(v.clone()) {
        Value::Int(_, t) => Value::Int(0, t),
        Value::Float(_) => Value::Float(0.0),
        Value::Str(_) => s(""),
        Value::Bool(_) => Value::Bool(false),
        Value::Char(_) => Value::Char('\0'),
        Value::Vec(..) | Value::Slice(..) => vecv(vec![]),
        Value::Tuple(t) => Value::Tuple(Rc::new(t.iter().map(default_like).collect())),
        Value::Struct(sv) => {
            let b = sv.borrow();
            Value::Struct(Rc::new(RefCell::new(SVal { def: b.def.clone(), fields: b.fields.iter().map(default_like).collect() })))
        }
        Value::Map(_) => Value::Map(Rc::new(RefCell::new(vec![]))),
        _ => none(),
    }
}
pub fn ok(v: Value) -> Value {
    Value::Variant(Rc::from("Ok"), Rc::new(vec![v]))
}
pub fn err(v: Value) -> Value {
    Value::Variant(Rc::from("Err"), Rc::new(vec![v]))
}
pub fn ordering(o: Ordering) -> Value {
    let n = match o {
        Ordering::Less => "Less",
        Ordering::Equal => "Equal",
        Ordering::Greater => "Greater",
    };
    Value::Variant(Rc::from(n), Rc::new(vec![]))
}
pub fn iter_of(v: Vec<Value>) -> Value {
    Value::Iter(Rc::new(RefCell::new(IterV::Buf(v.into()))))
}
pub fn int(v: i128, t: IT) -> Value {
    Value::Int(v, t)
}
pub fn usize_v(v: usize) -> Value {
    Value::Int(v as i128, IT::Usize)
}

impl Place {
    pub fn get(&self) -> Value {
        match self {
            Place::Var(c) => c.borrow().clone(),
            Place::Field(s, i) => s.borrow().fields[*i].clone(),
            Place::Elem(v, i) => v.borrow()[*i].clone(),
            Place::Tup(p, i) => match deref(p.get()) {
                Value::Tuple(t) => t[*i].clone(),
                _ => Value::Unit,
            },
            Place::MapVal(m, i) => m.borrow()[*i].1.clone(),
        }
    }
    pub fn set(&self, v: Value) {
        match self {
            Place::Var(c) => *c.borrow_mut() = v,
            Place::Field(s, i) => s.borrow_mut().fields[*i] = v,
            Place::Elem(vec, i) => vec.borrow_mut()[*i] = v,
            Place::Tup(p, i) => {
                // tuples are values: rebuild and store back
                let mut inner = p.get();
                let mut target: Option<Rc<Place>> = None;
                while let Value::Ref(r) = &inner {
                    target = Some(r.clone());
                    inner = r.get();
                }
                if let Value::Tuple(t) = inner {
                    let mut nv: Vec<Value> = (*t).clone();
                    nv[*i] = v;
                    match target {
                        Some(r) => r.set(Value::Tuple(Rc::new(nv))),
                        None => p.set(Value::Tuple(Rc::new(nv))),
                    }
                }
            }
            Place::MapVal(m, i) => m.borrow_mut()[*i].1 = v,
        }
    }
}

pub fn deref(mut v: Value) -> Value {
    while let Value::Ref(p) = &v {
        v = p.get();
    }
    v
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Unit => "()",
            Value::Bool(_) => "bool",
            Value::Int(..) => "integer",
            Value::Float(_) => "f64",
            Value::Char(_) => "char",
            Value::Str(_) => "String",
            Value::Vec(..) | Value::Slice(..) => "Vec",
            Value::Tuple(_) => "tuple",
            Value::Struct(_) => "struct",
            Value::Variant(..) => "enum",
            Value::Map(_) => "HashMap",
            Value::Iter(_) => "iterator",
            Value::Range(..) => "range",
            Value::Closure(_) => "closure",
            Value::Func(_) => "fn",
            Value::Ref(_) => "reference",
            Value::Time(_) => "time",
            Value::ErrVal(_) => "error",
            Value::File(_) => "File",
        }
    }

    /// Clone the way `.clone()` does: a new copy of everything owned.
    pub fn deep_clone(&self) -> Value {
        match self {
            Value::Str(s) => Value::Str(Rc::new(RefCell::new(s.borrow().clone()))),
            Value::Vec(v, a) => Value::Vec(Rc::new(RefCell::new(v.borrow().iter().map(|x| x.deep_clone()).collect())), *a),
            Value::Slice(v, a, b) => vecv(v.borrow()[*a..*b].iter().map(|x| x.deep_clone()).collect()),
            Value::Tuple(t) => Value::Tuple(Rc::new(t.iter().map(|x| x.deep_clone()).collect())),
            Value::Struct(sv) => {
                let b = sv.borrow();
                Value::Struct(Rc::new(RefCell::new(SVal {
                    def: b.def.clone(),
                    fields: b.fields.iter().map(|x| x.deep_clone()).collect(),
                })))
            }
            Value::Variant(n, p) => Value::Variant(n.clone(), Rc::new(p.iter().map(|x| x.deep_clone()).collect())),
            Value::Map(m) => Value::Map(Rc::new(RefCell::new(
                m.borrow().iter().map(|(k, v)| (k.deep_clone(), v.deep_clone())).collect(),
            ))),
            Value::Iter(it) => {
                let b = it.borrow();
                Value::Iter(Rc::new(RefCell::new(match &*b {
                    IterV::Buf(d) => IterV::Buf(d.iter().map(|x| x.deep_clone()).collect()),
                    IterV::Range { next, end, ty } => IterV::Range { next: *next, end: *end, ty: *ty },
                })))
            }
            Value::Ref(p) => deref(Value::Ref(p.clone())).deep_clone(),
            v => v.clone(),
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match deref(self.clone()) {
            Value::Bool(b) => Some(b),
            _ => None,
        }
    }
}

/// elements of a Vec or Slice value
pub fn vec_items(v: &Value) -> Option<Vec<Value>> {
    match v {
        Value::Vec(r, _) => Some(r.borrow().clone()),
        Value::Slice(r, a, b) => Some(r.borrow()[*a..*b].to_vec()),
        Value::Ref(p) => vec_items(&p.get()),
        _ => None,
    }
}

pub fn value_eq(a: &Value, b: &Value) -> bool {
    let a = deref(a.clone());
    let b = deref(b.clone());
    match (&a, &b) {
        (Value::Unit, Value::Unit) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x, _), Value::Int(y, _)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x, _), Value::Float(y)) | (Value::Float(y), Value::Int(x, _)) => (*x as f64) == *y,
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => Rc::ptr_eq(x, y) || *x.borrow() == *y.borrow(),
        (Value::Tuple(x), Value::Tuple(y)) => x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| value_eq(p, q)),
        (Value::Variant(n, _), Value::Variant(m, _)) if &**n == "None" || &**m == "None" => n == m,
        (Value::Variant(n, x), Value::Variant(m, y)) => {
            n == m && x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| value_eq(p, q))
        }
        (Value::Struct(x), Value::Struct(y)) => {
            let (x, y) = (x.borrow(), y.borrow());
            x.fields.len() == y.fields.len() && x.fields.iter().zip(y.fields.iter()).all(|(p, q)| value_eq(p, q))
        }
        _ => match (vec_items(&a), vec_items(&b)) {
            (Some(x), Some(y)) => x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| value_eq(p, q)),
            _ => false,
        },
    }
}

pub fn value_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    let a = deref(a.clone());
    let b = deref(b.clone());
    match (&a, &b) {
        (Value::Unit, Value::Unit) => Some(Ordering::Equal),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        (Value::Int(x, _), Value::Int(y, _)) => Some(x.cmp(y)),
        (Value::Float(x), Value::Float(y)) => x.partial_cmp(y),
        (Value::Int(x, _), Value::Float(y)) => (*x as f64).partial_cmp(y),
        (Value::Float(x), Value::Int(y, _)) => x.partial_cmp(&(*y as f64)),
        (Value::Char(x), Value::Char(y)) => Some(x.cmp(y)),
        (Value::Str(x), Value::Str(y)) => Some(x.borrow().as_str().cmp(y.borrow().as_str())),
        (Value::Tuple(x), Value::Tuple(y)) => lex_cmp(x, y),
        (Value::Variant(n, x), Value::Variant(m, y)) => {
            let rank = |s: &str| match s {
                "None" | "Less" | "Ok" => 0,
                "Some" | "Equal" | "Err" => 1,
                _ => 2,
            };
            if n == m {
                lex_cmp(x, y)
            } else {
                Some(rank(n).cmp(&rank(m)))
            }
        }
        _ => match (vec_items(&a), vec_items(&b)) {
            (Some(x), Some(y)) => lex_cmp(&x, &y),
            _ => None,
        },
    }
}

fn lex_cmp(x: &[Value], y: &[Value]) -> Option<Ordering> {
    for (p, q) in x.iter().zip(y.iter()) {
        match value_cmp(p, q)? {
            Ordering::Equal => continue,
            o => return Some(o),
        }
    }
    Some(x.len().cmp(&y.len()))
}
