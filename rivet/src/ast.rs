//! Syntax tree for the Rust subset.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub type Name = Rc<str>;

#[derive(Debug, Clone)]
pub enum Ty {
    Path(Vec<Name>, Vec<Ty>),
    Ref(Box<Ty>),
    Slice(Box<Ty>),
    Array(Box<Ty>),
    Tuple(Vec<Ty>),
    Infer,
    Fn,
}

impl Ty {
    pub fn last(&self) -> Option<&str> {
        match self {
            Ty::Path(p, _) => p.last().map(|s| &**s),
            Ty::Ref(t) => t.last(),
            _ => None,
        }
    }
    pub fn strip_ref(&self) -> &Ty {
        match self {
            Ty::Ref(t) => t.strip_ref(),
            t => t,
        }
    }
    pub fn generic(&self, i: usize) -> Option<&Ty> {
        match self.strip_ref() {
            Ty::Path(_, g) => g.get(i),
            Ty::Slice(t) | Ty::Array(t) if i == 0 => Some(t),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct FnDef {
    pub name: Name,
    pub has_self: bool,
    pub params: Vec<(Pat, Ty)>,
    pub ret: Option<Ty>,
    pub body: Block,
}

#[derive(Debug)]
pub struct StructDef {
    pub name: Name,
    pub fields: Vec<(Name, Ty)>,
    pub tuple: bool,
}

#[derive(Debug)]
pub enum Item {
    Fn(Rc<FnDef>),
    Struct(Rc<StructDef>),
    Impl(Name, Vec<Rc<FnDef>>, Vec<(Name, Expr)>),
    Const(Name, Ty, Expr),
    Use,
    Enum(Name, Vec<Name>),
}

#[derive(Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
}

#[derive(Debug)]
pub enum Stmt {
    Let(Pat, Option<Ty>, Option<Expr>, Option<Block>),
    Expr(Expr),
    Item(Item),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Debug)]
pub enum Lit {
    Int(u128, Option<Name>),
    Float(f64),
    Str(Name),
    Char(char),
    Byte(u8),
    Bool(bool),
    ByteStr(Name),
}

/// arm index by integer pattern value, for `match pc { 0 => .., 1 => .. }`
#[derive(Debug, Default)]
pub struct JumpTable {
    pub base: i128,
    pub dense: Vec<u32>,
    pub sparse: HashMap<i128, usize>,
}

impl JumpTable {
    pub fn is_empty(&self) -> bool {
        self.dense.is_empty() && self.sparse.is_empty()
    }
    pub fn get(&self, k: &i128) -> Option<usize> {
        if !self.dense.is_empty() {
            let i = k.wrapping_sub(self.base);
            if i >= 0 && (i as usize) < self.dense.len() {
                let v = self.dense[i as usize];
                return if v == u32::MAX { None } else { Some(v as usize) };
            }
            return None;
        }
        self.sparse.get(k).copied()
    }
}

#[derive(Debug)]
pub struct Arm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
}

#[derive(Debug)]
pub enum FmtPiece {
    Lit(String),
    Arg { arg: FmtArg, spec: FmtSpec },
}

#[derive(Debug, Clone)]
pub enum FmtArg {
    Next,
    Index(usize),
    Name(Name),
}

#[derive(Debug, Clone, Default)]
pub struct FmtSpec {
    pub fill: Option<char>,
    pub align: Option<char>,
    pub plus: bool,
    pub alt: bool,
    pub zero: bool,
    pub width: Option<Count>,
    pub prec: Option<Count>,
    pub debug: bool,
    pub hex: Option<char>,
}

#[derive(Debug, Clone)]
pub enum Count {
    N(usize),
    Arg(FmtArg),
    Star,
}

#[derive(Debug)]
pub struct Fmt {
    pub pieces: Vec<FmtPiece>,
    pub args: Vec<Expr>,
    pub named: Vec<(Name, Expr)>,
}

#[derive(Debug)]
pub enum Expr {
    Lit(Lit),
    Path(Vec<Name>, Vec<Ty>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    AssignOp(BinOp, Box<Expr>, Box<Expr>),
    Cast(Box<Expr>, Ty),
    Call(Box<Expr>, Vec<Expr>),
    Method(Box<Expr>, Name, Vec<Ty>, Vec<Expr>),
    Field(Box<Expr>, Name, Cell<usize>),
    TupleField(Box<Expr>, usize),
    Index(Box<Expr>, Box<Expr>),
    Block(Block),
    If(Box<Expr>, Block, Option<Box<Expr>>),
    Let(Box<Pat>, Box<Expr>),
    Match(Box<Expr>, Vec<Arm>, RefCell<Option<Rc<JumpTable>>>),
    Loop(Option<Name>, Block),
    While(Option<Name>, Box<Expr>, Block),
    For(Option<Name>, Pat, Box<Expr>, Block),
    Break(Option<Name>, Option<Box<Expr>>),
    Continue(Option<Name>),
    Return(Option<Box<Expr>>),
    Range(Option<Box<Expr>>, Option<Box<Expr>>, bool),
    Closure(Rc<Vec<Pat>>, Rc<Expr>),
    Ref(bool, Box<Expr>),
    Deref(Box<Expr>),
    Tuple(Vec<Expr>),
    Array(Vec<Expr>),
    Repeat(Box<Expr>, Box<Expr>),
    StructLit(Vec<Name>, Vec<(Name, Expr)>, Option<Box<Expr>>),
    Try(Box<Expr>),
    Format(Name, Rc<Fmt>),
    Vec(Vec<Expr>),
    VecRepeat(Box<Expr>, Box<Expr>),
    Matches(Box<Expr>, Box<Pat>, Option<Box<Expr>>),
    Unsafe(Block),
}

#[derive(Debug)]
pub enum Pat {
    Wild,
    Rest,
    Bind(Name, Option<Box<Pat>>),
    Lit(Box<Expr>),
    Range(Option<Box<Expr>>, Option<Box<Expr>>, bool),
    Tuple(Vec<Pat>),
    TupleStruct(Vec<Name>, Vec<Pat>),
    Struct(Vec<Name>, Vec<(Name, Pat)>),
    Path(Vec<Name>),
    Ref(Box<Pat>),
    Or(Vec<Pat>),
    Slice(Vec<Pat>),
}
