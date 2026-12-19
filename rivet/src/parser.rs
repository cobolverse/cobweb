//! Recursive-descent parser for the Rust subset that cobol2rust emits.

use crate::ast::*;
use crate::lexer::{Tok, Token};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
    /// a `>>` that was split while closing generics: one `>` is still pending
    split_gt: bool,
}

type PResult<T> = Result<T, String>;

thread_local! {
    static INTERN: RefCell<std::collections::HashMap<String, Name>> = RefCell::new(std::collections::HashMap::new());
}

/// identifiers are interned, so name comparisons are usually one pointer compare
pub fn nm(s: &str) -> Name {
    INTERN.with(|t| {
        let mut t = t.borrow_mut();
        if let Some(n) = t.get(s) {
            return n.clone();
        }
        let n: Name = Rc::from(s);
        t.insert(s.to_string(), n.clone());
        n
    })
}

impl Parser {
    pub fn new(toks: Vec<Token>) -> Self {
        Parser { toks, pos: 0, split_gt: false }
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }
    fn peek_at(&self, k: usize) -> &Tok {
        let i = (self.pos + k).min(self.toks.len() - 1);
        &self.toks[i].tok
    }
    fn line(&self) -> u32 {
        self.toks[self.pos].line
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].tok.clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn is_p(&self, p: &str) -> bool {
        matches!(self.peek(), Tok::Punct(q) if *q == p)
    }
    fn is_p_at(&self, k: usize, p: &str) -> bool {
        matches!(self.peek_at(k), Tok::Punct(q) if *q == p)
    }
    fn is_kw(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Ident(q) if q == w)
    }
    fn is_kw_at(&self, k: usize, w: &str) -> bool {
        matches!(self.peek_at(k), Tok::Ident(q) if q == w)
    }
    fn eat_p(&mut self, p: &str) -> bool {
        if self.is_p(p) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, w: &str) -> bool {
        if self.is_kw(w) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn err<T>(&self, msg: &str) -> PResult<T> {
        Err(format!("line {}: {} (found {:?})", self.line(), msg, self.peek()))
    }
    fn expect_p(&mut self, p: &str) -> PResult<()> {
        if self.eat_p(p) {
            Ok(())
        } else {
            self.err(&format!("expected `{}`", p))
        }
    }
    fn ident(&mut self) -> PResult<Name> {
        match self.bump() {
            Tok::Ident(s) => Ok(nm(&s)),
            t => Err(format!("line {}: expected identifier, found {:?}", self.line(), t)),
        }
    }
    /// closing `>` of a generic list, splitting `>>` / `>=` / `>>=` when needed
    fn expect_gt(&mut self) -> PResult<()> {
        if self.split_gt {
            self.split_gt = false;
            self.bump();
            return Ok(());
        }
        if self.eat_p(">") {
            return Ok(());
        }
        if self.is_p(">>") {
            self.split_gt = true;
            return Ok(());
        }
        if self.is_p(">=") {
            self.toks[self.pos].tok = Tok::Punct("=");
            return Ok(());
        }
        if self.is_p(">>=") {
            self.toks[self.pos].tok = Tok::Punct(">=");
            return Ok(());
        }
        self.err("expected `>`")
    }

    fn skip_attr(&mut self) -> PResult<()> {
        // at '#'
        self.bump();
        self.eat_p("!");
        self.expect_p("[")?;
        let mut depth = 1;
        while depth > 0 {
            match self.bump() {
                Tok::Punct("[") => depth += 1,
                Tok::Punct("]") => depth -= 1,
                Tok::Eof => return self.err("unterminated attribute"),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn parse_file(&mut self) -> PResult<Vec<Item>> {
        let mut items = Vec::new();
        while !matches!(self.peek(), Tok::Eof) {
            if let Some(it) = self.parse_item()? {
                items.push(it);
            }
        }
        Ok(items)
    }

    fn skip_vis(&mut self) {
        if self.eat_kw("pub") {
            if self.is_p("(") {
                // pub(crate)
                while !self.eat_p(")") {
                    self.bump();
                }
            }
        }
    }

    fn parse_item(&mut self) -> PResult<Option<Item>> {
        while self.is_p("#") {
            self.skip_attr()?;
        }
        self.skip_vis();
        if self.is_kw("use") {
            while !self.eat_p(";") {
                self.bump();
            }
            return Ok(Some(Item::Use));
        }
        if self.is_kw("fn") {
            return Ok(Some(Item::Fn(Rc::new(self.parse_fn()?))));
        }
        if self.is_kw("struct") {
            self.bump();
            let name = self.ident()?;
            self.skip_generics_decl()?;
            let mut fields = Vec::new();
            let mut tuple = false;
            if self.eat_p("{") {
                while !self.eat_p("}") {
                    while self.is_p("#") {
                        self.skip_attr()?;
                    }
                    self.skip_vis();
                    let f = self.ident()?;
                    self.expect_p(":")?;
                    let t = self.parse_type()?;
                    fields.push((f, t));
                    if !self.eat_p(",") {
                        self.expect_p("}")?;
                        break;
                    }
                }
            } else if self.eat_p("(") {
                tuple = true;
                let mut k = 0;
                while !self.eat_p(")") {
                    self.skip_vis();
                    let t = self.parse_type()?;
                    fields.push((nm(&k.to_string()), t));
                    k += 1;
                    if !self.eat_p(",") {
                        self.expect_p(")")?;
                        break;
                    }
                }
                self.eat_p(";");
            } else {
                self.expect_p(";")?;
            }
            return Ok(Some(Item::Struct(Rc::new(StructDef { name, fields, tuple }))));
        }
        if self.is_kw("enum") {
            self.bump();
            let name = self.ident()?;
            self.expect_p("{")?;
            let mut vs = Vec::new();
            while !self.eat_p("}") {
                while self.is_p("#") {
                    self.skip_attr()?;
                }
                vs.push(self.ident()?);
                if self.eat_p("=") {
                    self.parse_expr()?;
                }
                if !self.eat_p(",") {
                    self.expect_p("}")?;
                    break;
                }
            }
            return Ok(Some(Item::Enum(name, vs)));
        }
        if self.is_kw("impl") {
            self.bump();
            self.skip_generics_decl()?;
            let mut ty = self.parse_type()?;
            if self.eat_kw("for") {
                ty = self.parse_type()?;
            }
            let name = nm(ty.last().unwrap_or("?"));
            self.expect_p("{")?;
            let mut fns = Vec::new();
            let mut consts = Vec::new();
            while !self.eat_p("}") {
                while self.is_p("#") {
                    self.skip_attr()?;
                }
                self.skip_vis();
                if self.is_kw("const") {
                    self.bump();
                    let n = self.ident()?;
                    self.expect_p(":")?;
                    self.parse_type()?;
                    self.expect_p("=")?;
                    let e = self.parse_expr()?;
                    self.expect_p(";")?;
                    consts.push((n, e));
                } else if self.is_kw("type") {
                    while !self.eat_p(";") {
                        self.bump();
                    }
                } else {
                    fns.push(Rc::new(self.parse_fn()?));
                }
            }
            return Ok(Some(Item::Impl(name, fns, consts)));
        }
        if self.is_kw("const") || self.is_kw("static") {
            self.bump();
            self.eat_kw("mut");
            let n = self.ident()?;
            self.expect_p(":")?;
            let t = self.parse_type()?;
            self.expect_p("=")?;
            let e = self.parse_expr()?;
            self.expect_p(";")?;
            return Ok(Some(Item::Const(n, t, e)));
        }
        if self.is_kw("mod") || self.is_kw("trait") {
            return self.err("modules and traits are not supported");
        }
        self.err("expected an item")
    }

    fn skip_generics_decl(&mut self) -> PResult<()> {
        if self.is_p("<") {
            let mut depth = 0;
            loop {
                match self.bump() {
                    Tok::Punct("<") => depth += 1,
                    Tok::Punct(">") => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    Tok::Punct(">>") => {
                        depth -= 2;
                        if depth <= 0 {
                            break;
                        }
                    }
                    Tok::Eof => return self.err("bad generics"),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn parse_fn(&mut self) -> PResult<FnDef> {
        self.eat_kw("const");
        self.eat_kw("unsafe");
        if !self.eat_kw("fn") {
            return self.err("expected `fn`");
        }
        let name = self.ident()?;
        self.skip_generics_decl()?;
        self.expect_p("(")?;
        let mut params = Vec::new();
        let mut has_self = false;
        while !self.eat_p(")") {
            // self forms: self, mut self, &self, &mut self, &'a self
            let save = self.pos;
            let mut k = 0;
            if self.is_p_at(0, "&") {
                k += 1;
                if matches!(self.peek_at(k), Tok::Lifetime(_)) {
                    k += 1;
                }
            }
            if self.is_kw_at(k, "mut") {
                k += 1;
            }
            if self.is_kw_at(k, "self") {
                has_self = true;
                for _ in 0..=k {
                    self.bump();
                }
                if self.eat_p(":") {
                    self.parse_type()?;
                }
            } else {
                self.pos = save;
                let p = self.parse_pat()?;
                self.expect_p(":")?;
                let t = self.parse_type()?;
                params.push((p, t));
            }
            if !self.eat_p(",") {
                self.expect_p(")")?;
                break;
            }
        }
        let ret = if self.eat_p("->") { Some(self.parse_type()?) } else { None };
        if self.eat_kw("where") {
            while !self.is_p("{") {
                self.bump();
            }
        }
        let body = self.parse_block()?;
        Ok(FnDef { name, has_self, params, ret, body })
    }

    pub fn parse_type(&mut self) -> PResult<Ty> {
        if self.eat_p("&") || self.eat_p("&&") {
            if matches!(self.peek(), Tok::Lifetime(_)) {
                self.bump();
            }
            self.eat_kw("mut");
            return Ok(Ty::Ref(Box::new(self.parse_type()?)));
        }
        if self.eat_p("*") {
            if !self.eat_kw("const") {
                self.eat_kw("mut");
            }
            return Ok(Ty::Ref(Box::new(self.parse_type()?)));
        }
        if self.eat_p("(") {
            let mut ts = Vec::new();
            while !self.eat_p(")") {
                ts.push(self.parse_type()?);
                if !self.eat_p(",") {
                    self.expect_p(")")?;
                    break;
                }
            }
            return Ok(Ty::Tuple(ts));
        }
        if self.eat_p("[") {
            let t = self.parse_type()?;
            if self.eat_p(";") {
                self.parse_expr()?;
                self.expect_p("]")?;
                return Ok(Ty::Array(Box::new(t)));
            }
            self.expect_p("]")?;
            return Ok(Ty::Slice(Box::new(t)));
        }
        if self.eat_p("!") {
            return Ok(Ty::Tuple(vec![]));
        }
        if self.is_kw("_") {
            self.bump();
            return Ok(Ty::Infer);
        }
        if self.eat_kw("dyn") || self.eat_kw("impl") {
            // Fn(..) -> .. and friends
            let t = self.parse_type()?;
            while self.eat_p("+") {
                self.parse_type()?;
            }
            return Ok(t);
        }
        if self.is_kw("fn") {
            self.bump();
            self.expect_p("(")?;
            while !self.eat_p(")") {
                self.parse_type()?;
                self.eat_p(",");
            }
            if self.eat_p("->") {
                self.parse_type()?;
            }
            return Ok(Ty::Fn);
        }
        if matches!(self.peek(), Tok::Lifetime(_)) {
            self.bump();
            return Ok(Ty::Infer);
        }
        let mut path = vec![self.ident()?];
        let mut gens = Vec::new();
        loop {
            if self.is_p("::") && matches!(self.peek_at(1), Tok::Ident(_)) {
                self.bump();
                path.push(self.ident()?);
                continue;
            }
            if self.is_p("<") || (self.is_p("::") && self.is_p_at(1, "<")) {
                self.eat_p("::");
                self.bump();
                gens = Vec::new();
                while !(self.is_p(">") || self.is_p(">>") || self.split_gt || self.is_p(">=") || self.is_p(">>=")) {
                    if matches!(self.peek(), Tok::Lifetime(_)) {
                        self.bump();
                    } else {
                        gens.push(self.parse_type()?);
                    }
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.expect_gt()?;
                continue;
            }
            if self.is_p("(") && matches!(path.last().map(|s| &**s), Some("Fn" | "FnMut" | "FnOnce")) {
                self.bump();
                while !self.eat_p(")") {
                    self.parse_type()?;
                    self.eat_p(",");
                }
                if self.eat_p("->") {
                    self.parse_type()?;
                }
                return Ok(Ty::Fn);
            }
            break;
        }
        Ok(Ty::Path(path, gens))
    }

    fn parse_block(&mut self) -> PResult<Block> {
        self.expect_p("{")?;
        let mut stmts = Vec::new();
        let mut tail = None;
        loop {
            if self.eat_p("}") {
                break;
            }
            if self.eat_p(";") {
                continue;
            }
            while self.is_p("#") {
                self.skip_attr()?;
            }
            if self.is_kw("let") {
                self.bump();
                let p = self.parse_pat()?;
                let ty = if self.eat_p(":") { Some(self.parse_type()?) } else { None };
                let init = if self.eat_p("=") { Some(self.parse_expr()?) } else { None };
                let els = if self.eat_kw("else") { Some(self.parse_block()?) } else { None };
                self.expect_p(";")?;
                stmts.push(Stmt::Let(p, ty, init, els));
                continue;
            }
            if self.is_kw("fn")
                || self.is_kw("use")
                || self.is_kw("struct")
                || self.is_kw("enum")
                || (self.is_kw("const") && !self.is_p_at(1, "{"))
                || self.is_kw("static")
                || self.is_kw("impl")
            {
                if let Some(it) = self.parse_item()? {
                    stmts.push(Stmt::Item(it));
                }
                continue;
            }
            let blocky = self.starts_blocklike();
            let e = self.parse_expr_stmt(blocky)?;
            if self.eat_p(";") {
                stmts.push(Stmt::Expr(e));
                continue;
            }
            if self.is_p("}") {
                self.bump();
                tail = Some(Box::new(e));
                break;
            }
            if is_blocklike(&e) {
                stmts.push(Stmt::Expr(e));
                continue;
            }
            return self.err("expected `;` or `}`");
        }
        Ok(Block { stmts, tail })
    }

    fn starts_blocklike(&self) -> bool {
        let k = if matches!(self.peek(), Tok::Lifetime(_)) && self.is_p_at(1, ":") { 2 } else { 0 };
        self.is_p_at(k, "{")
            || ["if", "match", "loop", "while", "for", "unsafe"].iter().any(|w| self.is_kw_at(k, w))
    }

    fn parse_expr_stmt(&mut self, blocky: bool) -> PResult<Expr> {
        if blocky {
            let e = self.parse_primary()?;
            // allow method chains on block-like (e.g. `match x {..}.foo()` is rare); stop otherwise
            if self.is_p(".") || self.is_p("?") {
                let e = self.parse_postfix_from(e)?;
                return self.parse_bin_rest(e, 0);
            }
            return Ok(e);
        }
        self.parse_expr()
    }

    pub fn parse_expr(&mut self) -> PResult<Expr> {
        self.parse_assign(false)
    }
    fn parse_expr_ns(&mut self) -> PResult<Expr> {
        self.parse_assign(true)
    }

    fn parse_assign(&mut self, ns: bool) -> PResult<Expr> {
        let lhs = self.parse_range(ns)?;
        if self.eat_p("=") {
            let rhs = self.parse_assign(ns)?;
            return Ok(Expr::Assign(Box::new(lhs), Box::new(rhs)));
        }
        let ops = [
            ("+=", BinOp::Add),
            ("-=", BinOp::Sub),
            ("*=", BinOp::Mul),
            ("/=", BinOp::Div),
            ("%=", BinOp::Rem),
            ("&=", BinOp::BitAnd),
            ("|=", BinOp::BitOr),
            ("^=", BinOp::BitXor),
            ("<<=", BinOp::Shl),
            (">>=", BinOp::Shr),
        ];
        for (p, op) in ops {
            if self.eat_p(p) {
                let rhs = self.parse_assign(ns)?;
                return Ok(Expr::AssignOp(op, Box::new(lhs), Box::new(rhs)));
            }
        }
        Ok(lhs)
    }

    fn range_end_follows(&self) -> bool {
        !(self.is_p(")")
            || self.is_p("]")
            || self.is_p("}")
            || self.is_p(",")
            || self.is_p(";")
            || self.is_p("=>")
            || matches!(self.peek(), Tok::Eof))
    }

    fn parse_range(&mut self, ns: bool) -> PResult<Expr> {
        if self.is_p("..") || self.is_p("..=") {
            let incl = self.is_p("..=");
            self.bump();
            if (ns && self.is_p("{")) || !self.range_end_follows() {
                return Ok(Expr::Range(None, None, false));
            }
            let r = self.parse_bin(0, ns)?;
            return Ok(Expr::Range(None, Some(Box::new(r)), incl));
        }
        let l = self.parse_bin(0, ns)?;
        if self.is_p("..") || self.is_p("..=") {
            let incl = self.is_p("..=");
            self.bump();
            if (ns && self.is_p("{")) || !self.range_end_follows() {
                return Ok(Expr::Range(Some(Box::new(l)), None, false));
            }
            let r = self.parse_bin(0, ns)?;
            return Ok(Expr::Range(Some(Box::new(l)), Some(Box::new(r)), incl));
        }
        Ok(l)
    }

    fn binop(&self) -> Option<(BinOp, u8)> {
        let t = match self.peek() {
            Tok::Punct(p) => *p,
            _ => return None,
        };
        if self.split_gt {
            return None;
        }
        Some(match t {
            "||" => (BinOp::Or, 1),
            "&&" => (BinOp::And, 2),
            "==" => (BinOp::Eq, 3),
            "!=" => (BinOp::Ne, 3),
            "<" => (BinOp::Lt, 3),
            "<=" => (BinOp::Le, 3),
            ">" => (BinOp::Gt, 3),
            ">=" => (BinOp::Ge, 3),
            "|" => (BinOp::BitOr, 4),
            "^" => (BinOp::BitXor, 5),
            "&" => (BinOp::BitAnd, 6),
            "<<" => (BinOp::Shl, 7),
            ">>" => (BinOp::Shr, 7),
            "+" => (BinOp::Add, 8),
            "-" => (BinOp::Sub, 8),
            "*" => (BinOp::Mul, 9),
            "/" => (BinOp::Div, 9),
            "%" => (BinOp::Rem, 9),
            _ => return None,
        })
    }

    fn parse_bin(&mut self, min: u8, ns: bool) -> PResult<Expr> {
        let lhs = self.parse_unary(ns)?;
        self.parse_bin_rest_ns(lhs, min, ns)
    }
    fn parse_bin_rest(&mut self, lhs: Expr, min: u8) -> PResult<Expr> {
        self.parse_bin_rest_ns(lhs, min, false)
    }
    fn parse_bin_rest_ns(&mut self, mut lhs: Expr, min: u8, ns: bool) -> PResult<Expr> {
        loop {
            // `as` binds tighter than any binary operator
            if self.is_kw("as") {
                self.bump();
                let t = self.parse_type()?;
                lhs = Expr::Cast(Box::new(lhs), t);
                continue;
            }
            let (op, prec) = match self.binop() {
                Some(x) => x,
                None => break,
            };
            if prec < min.max(1) && min > 0 {
                break;
            }
            if prec < min {
                break;
            }
            self.bump();
            let mut rhs = self.parse_unary(ns)?;
            loop {
                if self.is_kw("as") {
                    self.bump();
                    let t = self.parse_type()?;
                    rhs = Expr::Cast(Box::new(rhs), t);
                    continue;
                }
                match self.binop() {
                    Some((_, p2)) if p2 > prec => {
                        rhs = self.parse_bin_rest_ns(rhs, p2, ns)?;
                    }
                    _ => break,
                }
            }
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
            if prec == 3 {
                // comparisons are non-associative; continue with lower ops only
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, ns: bool) -> PResult<Expr> {
        if self.eat_p("-") {
            let e = self.parse_unary(ns)?;
            return Ok(Expr::Unary(UnOp::Neg, Box::new(e)));
        }
        if self.eat_p("!") {
            let e = self.parse_unary(ns)?;
            return Ok(Expr::Unary(UnOp::Not, Box::new(e)));
        }
        if self.eat_p("*") {
            let e = self.parse_unary(ns)?;
            return Ok(Expr::Deref(Box::new(e)));
        }
        if self.eat_p("&&") {
            let m = self.eat_kw("mut");
            let e = self.parse_unary(ns)?;
            return Ok(Expr::Ref(false, Box::new(Expr::Ref(m, Box::new(e)))));
        }
        if self.eat_p("&") {
            let m = self.eat_kw("mut");
            let e = self.parse_unary(ns)?;
            return Ok(Expr::Ref(m, Box::new(e)));
        }
        let e = self.parse_primary_ns(ns)?;
        self.parse_postfix_from(e)
    }

    fn parse_postfix_from(&mut self, mut e: Expr) -> PResult<Expr> {
        loop {
            if self.split_gt {
                break;
            }
            if self.eat_p("?") {
                e = Expr::Try(Box::new(e));
                continue;
            }
            if self.is_p(".") {
                self.bump();
                match self.bump() {
                    Tok::Ident(name) => {
                        if name == "await" {
                            return self.err("async is not supported");
                        }
                        let mut gens = Vec::new();
                        if self.is_p("::") {
                            self.bump();
                            self.expect_p("<")?;
                            while !(self.is_p(">") || self.is_p(">>") || self.split_gt) {
                                gens.push(self.parse_type()?);
                                if !self.eat_p(",") {
                                    break;
                                }
                            }
                            self.expect_gt()?;
                        }
                        if self.is_p("(") {
                            let args = self.parse_args("(", ")")?;
                            e = Expr::Method(Box::new(e), nm(&name), gens, args);
                        } else {
                            e = Expr::Field(Box::new(e), nm(&name), Cell::new(usize::MAX));
                        }
                    }
                    Tok::Int(v, _) => {
                        e = Expr::TupleField(Box::new(e), v as usize);
                    }
                    Tok::Float(_, _) => {
                        // `t.0.1` lexed as a float: split it
                        let s = match &self.toks[self.pos - 1].tok {
                            Tok::Float(f, _) => format!("{}", f),
                            _ => unreachable!(),
                        };
                        let mut it = s.split('.');
                        let a: usize = it.next().unwrap().parse().unwrap();
                        let b: usize = it.next().unwrap_or("0").parse().unwrap();
                        e = Expr::TupleField(Box::new(Expr::TupleField(Box::new(e), a)), b);
                    }
                    t => return Err(format!("line {}: unexpected {:?} after `.`", self.line(), t)),
                }
                continue;
            }
            if self.is_p("(") {
                let args = self.parse_args("(", ")")?;
                e = Expr::Call(Box::new(e), args);
                continue;
            }
            if self.is_p("[") {
                self.bump();
                let i = self.parse_expr()?;
                self.expect_p("]")?;
                e = Expr::Index(Box::new(e), Box::new(i));
                continue;
            }
            break;
        }
        Ok(e)
    }

    fn parse_args(&mut self, open: &str, close: &str) -> PResult<Vec<Expr>> {
        self.expect_p(open)?;
        let mut args = Vec::new();
        while !self.eat_p(close) {
            args.push(self.parse_expr()?);
            if !self.eat_p(",") {
                self.expect_p(close)?;
                break;
            }
        }
        Ok(args)
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        self.parse_primary_ns(false)
    }

    fn parse_label(&mut self) -> Option<Name> {
        if let Tok::Lifetime(l) = self.peek().clone() {
            if self.is_p_at(1, ":") {
                self.bump();
                self.bump();
                return Some(nm(&l));
            }
        }
        None
    }

    fn parse_cond(&mut self) -> PResult<Expr> {
        if self.eat_kw("let") {
            let p = self.parse_pat()?;
            self.expect_p("=")?;
            let e = self.parse_expr_ns()?;
            return Ok(Expr::Let(Box::new(p), Box::new(e)));
        }
        self.parse_expr_ns()
    }

    fn parse_if(&mut self) -> PResult<Expr> {
        // `if` already consumed
        let c = self.parse_cond()?;
        let then = self.parse_block()?;
        let els = if self.eat_kw("else") {
            if self.eat_kw("if") {
                Some(Box::new(self.parse_if()?))
            } else {
                Some(Box::new(Expr::Block(self.parse_block()?)))
            }
        } else {
            None
        };
        Ok(Expr::If(Box::new(c), then, els))
    }

    fn parse_primary_ns(&mut self, ns: bool) -> PResult<Expr> {
        let label = self.parse_label();
        if label.is_some() {
            if self.eat_kw("loop") {
                return Ok(Expr::Loop(label, self.parse_block()?));
            }
            if self.eat_kw("while") {
                let c = self.parse_cond()?;
                return Ok(Expr::While(label, Box::new(c), self.parse_block()?));
            }
            if self.eat_kw("for") {
                let p = self.parse_pat()?;
                if !self.eat_kw("in") {
                    return self.err("expected `in`");
                }
                let it = self.parse_expr_ns()?;
                return Ok(Expr::For(label, p, Box::new(it), self.parse_block()?));
            }
            if self.is_p("{") {
                // labeled block: model as a loop that breaks at the end
                let b = self.parse_block()?;
                return Ok(Expr::Loop(
                    label.clone(),
                    Block { stmts: vec![], tail: Some(Box::new(Expr::Break(label, Some(Box::new(Expr::Block(b)))))) },
                ));
            }
            return self.err("expected a loop after a label");
        }
        match self.peek().clone() {
            Tok::Int(v, suf) => {
                self.bump();
                Ok(Expr::Lit(Lit::Int(v, suf.map(|s| nm(&s)))))
            }
            Tok::Float(v, _) => {
                self.bump();
                Ok(Expr::Lit(Lit::Float(v)))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Expr::Lit(Lit::Str(nm(&s))))
            }
            Tok::Char(c) => {
                self.bump();
                Ok(Expr::Lit(Lit::Char(c)))
            }
            Tok::Byte(b) => {
                self.bump();
                Ok(Expr::Lit(Lit::Byte(b)))
            }
            Tok::Punct("(") => {
                self.bump();
                let mut es = Vec::new();
                let mut trailing = false;
                while !self.eat_p(")") {
                    es.push(self.parse_expr()?);
                    trailing = false;
                    if !self.eat_p(",") {
                        self.expect_p(")")?;
                        break;
                    }
                    trailing = true;
                }
                if es.len() == 1 && !trailing {
                    return Ok(es.pop().unwrap());
                }
                Ok(Expr::Tuple(es))
            }
            Tok::Punct("[") => {
                self.bump();
                if self.eat_p("]") {
                    return Ok(Expr::Array(vec![]));
                }
                let first = self.parse_expr()?;
                if self.eat_p(";") {
                    let n = self.parse_expr()?;
                    self.expect_p("]")?;
                    return Ok(Expr::Repeat(Box::new(first), Box::new(n)));
                }
                let mut es = vec![first];
                while self.eat_p(",") {
                    if self.is_p("]") {
                        break;
                    }
                    es.push(self.parse_expr()?);
                }
                self.expect_p("]")?;
                Ok(Expr::Array(es))
            }
            Tok::Punct("{") => Ok(Expr::Block(self.parse_block()?)),
            Tok::Punct("|") | Tok::Punct("||") => self.parse_closure(),
            Tok::Ident(w) => match w.as_str() {
                "true" => {
                    self.bump();
                    Ok(Expr::Lit(Lit::Bool(true)))
                }
                "false" => {
                    self.bump();
                    Ok(Expr::Lit(Lit::Bool(false)))
                }
                "move" if self.is_p_at(1, "|") || self.is_p_at(1, "||") => {
                    self.bump();
                    self.parse_closure()
                }
                "if" => {
                    self.bump();
                    self.parse_if()
                }
                "match" => {
                    self.bump();
                    let scrut = self.parse_expr_ns()?;
                    self.expect_p("{")?;
                    let mut arms = Vec::new();
                    while !self.eat_p("}") {
                        while self.is_p("#") {
                            self.skip_attr()?;
                        }
                        let pat = self.parse_pat()?;
                        let guard = if self.eat_kw("if") { Some(self.parse_expr()?) } else { None };
                        self.expect_p("=>")?;
                        let blocky = self.starts_blocklike();
                        let body = if blocky { self.parse_expr_stmt(true)? } else { self.parse_expr()? };
                        let comma = self.eat_p(",");
                        arms.push(Arm { pat, guard, body });
                        if !comma && !self.is_p("}") && !blocky {
                            return self.err("expected `,` between match arms");
                        }
                    }
                    Ok(Expr::Match(Box::new(scrut), arms, RefCell::new(None)))
                }
                "loop" => {
                    self.bump();
                    Ok(Expr::Loop(None, self.parse_block()?))
                }
                "while" => {
                    self.bump();
                    let c = self.parse_cond()?;
                    Ok(Expr::While(None, Box::new(c), self.parse_block()?))
                }
                "for" => {
                    self.bump();
                    let p = self.parse_pat()?;
                    if !self.eat_kw("in") {
                        return self.err("expected `in`");
                    }
                    let it = self.parse_expr_ns()?;
                    Ok(Expr::For(None, p, Box::new(it), self.parse_block()?))
                }
                "unsafe" => {
                    self.bump();
                    Ok(Expr::Unsafe(self.parse_block()?))
                }
                "break" => {
                    self.bump();
                    let lab = if let Tok::Lifetime(l) = self.peek().clone() {
                        self.bump();
                        Some(nm(&l))
                    } else {
                        None
                    };
                    let v = if self.range_end_follows() && !(ns && self.is_p("{")) {
                        Some(Box::new(self.parse_expr()?))
                    } else {
                        None
                    };
                    Ok(Expr::Break(lab, v))
                }
                "continue" => {
                    self.bump();
                    let lab = if let Tok::Lifetime(l) = self.peek().clone() {
                        self.bump();
                        Some(nm(&l))
                    } else {
                        None
                    };
                    Ok(Expr::Continue(lab))
                }
                "return" => {
                    self.bump();
                    let v = if self.range_end_follows() { Some(Box::new(self.parse_expr()?)) } else { None };
                    Ok(Expr::Return(v))
                }
                "__bytestr" => {
                    self.bump();
                    match self.bump() {
                        Tok::Str(s) => Ok(Expr::Lit(Lit::ByteStr(nm(&s)))),
                        _ => self.err("bad byte string"),
                    }
                }
                _ => self.parse_path_expr(ns),
            },
            Tok::Punct("<") => {
                // <T as Trait>::f  or <T>::f
                self.bump();
                let t = self.parse_type()?;
                if self.eat_kw("as") {
                    self.parse_type()?;
                }
                self.expect_gt()?;
                let mut path: Vec<Name> = match &t {
                    Ty::Path(p, _) => p.clone(),
                    _ => vec![nm("?")],
                };
                while self.eat_p("::") {
                    path.push(self.ident()?);
                }
                Ok(Expr::Path(path, vec![]))
            }
            _ => self.err("expected an expression"),
        }
    }

    fn parse_closure(&mut self) -> PResult<Expr> {
        let mut params = Vec::new();
        if !self.eat_p("||") {
            self.expect_p("|")?;
            while !self.eat_p("|") {
                let p = self.parse_pat_no_or()?;
                if self.eat_p(":") {
                    self.parse_type()?;
                }
                params.push(p);
                if !self.eat_p(",") {
                    self.expect_p("|")?;
                    break;
                }
            }
        }
        if self.eat_p("->") {
            self.parse_type()?;
            let b = self.parse_block()?;
            return Ok(Expr::Closure(Rc::new(params), Rc::new(Expr::Block(b))));
        }
        let body = self.parse_expr()?;
        Ok(Expr::Closure(Rc::new(params), Rc::new(body)))
    }

    fn parse_path_expr(&mut self, ns: bool) -> PResult<Expr> {
        let mut path = vec![self.ident()?];
        let mut gens = Vec::new();
        loop {
            if self.is_p("::") {
                if self.is_p_at(1, "<") {
                    self.bump();
                    self.bump();
                    gens = Vec::new();
                    while !(self.is_p(">") || self.is_p(">>") || self.split_gt) {
                        gens.push(self.parse_type()?);
                        if !self.eat_p(",") {
                            break;
                        }
                    }
                    self.expect_gt()?;
                    continue;
                }
                self.bump();
                path.push(self.ident()?);
                continue;
            }
            break;
        }
        // macros
        if self.is_p("!") && path.len() == 1 && (self.is_p_at(1, "(") || self.is_p_at(1, "[") || self.is_p_at(1, "{")) {
            self.bump();
            return self.parse_macro(path[0].clone());
        }
        // struct literal
        if !ns && self.is_p("{") && self.looks_like_struct_lit(&path) {
            self.bump();
            let mut fields = Vec::new();
            let mut base = None;
            while !self.eat_p("}") {
                if self.eat_p("..") {
                    base = Some(Box::new(self.parse_expr()?));
                    self.expect_p("}")?;
                    break;
                }
                let f = match self.bump() {
                    Tok::Ident(s) => nm(&s),
                    Tok::Int(v, _) => nm(&v.to_string()),
                    t => return Err(format!("line {}: bad field {:?}", self.line(), t)),
                };
                let e = if self.eat_p(":") { self.parse_expr()? } else { Expr::Path(vec![f.clone()], vec![]) };
                fields.push((f, e));
                if !self.eat_p(",") {
                    self.expect_p("}")?;
                    break;
                }
            }
            return Ok(Expr::StructLit(path, fields, base));
        }
        Ok(Expr::Path(path, gens))
    }

    fn looks_like_struct_lit(&self, path: &[Name]) -> bool {
        let last = path.last().unwrap();
        let upper = last.chars().next().map_or(false, |c| c.is_uppercase()) || last.starts_with("__");
        if !upper {
            return false;
        }
        // `Name { }` or `Name { ident :` or `Name { ident ,` or `Name { ..`
        if self.is_p_at(1, "}") {
            return true;
        }
        if self.is_p_at(1, "..") {
            return true;
        }
        if matches!(self.peek_at(1), Tok::Ident(_)) && (self.is_p_at(2, ":") || self.is_p_at(2, ",") || self.is_p_at(2, "}")) {
            return !self.is_p_at(2, "::");
        }
        false
    }

    fn parse_macro(&mut self, name: Name) -> PResult<Expr> {
        let (open, close) = if self.is_p("(") {
            ("(", ")")
        } else if self.is_p("[") {
            ("[", "]")
        } else {
            ("{", "}")
        };
        match &*name {
            "vec" => {
                self.expect_p(open)?;
                if self.eat_p(close) {
                    return Ok(Expr::Vec(vec![]));
                }
                let first = self.parse_expr()?;
                if self.eat_p(";") {
                    let n = self.parse_expr()?;
                    self.expect_p(close)?;
                    return Ok(Expr::VecRepeat(Box::new(first), Box::new(n)));
                }
                let mut es = vec![first];
                while self.eat_p(",") {
                    if self.is_p(close) {
                        break;
                    }
                    es.push(self.parse_expr()?);
                }
                self.expect_p(close)?;
                Ok(Expr::Vec(es))
            }
            "matches" => {
                self.expect_p(open)?;
                let e = self.parse_expr()?;
                self.expect_p(",")?;
                let p = self.parse_pat()?;
                let g = if self.eat_kw("if") { Some(Box::new(self.parse_expr()?)) } else { None };
                self.eat_p(",");
                self.expect_p(close)?;
                Ok(Expr::Matches(Box::new(e), Box::new(p), g))
            }
            "println" | "print" | "eprintln" | "eprint" | "format" | "panic" | "unreachable" | "todo"
            | "unimplemented" | "write" | "writeln" | "assert" | "assert_eq" | "assert_ne" | "debug_assert"
            | "debug_assert_eq" | "debug_assert_ne" => {
                self.expect_p(open)?;
                let mut pre = Vec::new();
                // write!(dest, ...) / assert!(cond, ...) / assert_eq!(a, b, ...)
                let npre = match &*name {
                    "write" | "writeln" | "assert" | "debug_assert" => 1,
                    "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => 2,
                    _ => 0,
                };
                for _ in 0..npre {
                    pre.push(self.parse_expr()?);
                    if !self.eat_p(",") {
                        break;
                    }
                }
                let mut fmt = Fmt { pieces: vec![], args: vec![], named: vec![] };
                if let Tok::Str(s) = self.peek().clone() {
                    self.bump();
                    fmt.pieces = parse_fmt(&s).map_err(|e| format!("line {}: {}", self.line(), e))?;
                    while self.eat_p(",") {
                        if self.is_p(close) {
                            break;
                        }
                        if matches!(self.peek(), Tok::Ident(_)) && self.is_p_at(1, "=") {
                            let n = self.ident()?;
                            self.bump();
                            let e = self.parse_expr()?;
                            fmt.named.push((n, e));
                        } else {
                            fmt.args.push(self.parse_expr()?);
                        }
                    }
                }
                self.expect_p(close)?;
                fmt.args.splice(0..0, pre);
                Ok(Expr::Format(name, Rc::new(fmt)))
            }
            "concat" | "stringify" | "include_str" | "env" | "line" | "file" | "column" => {
                self.err(&format!("macro {}! is not supported", name))
            }
            _ => self.err(&format!("macro {}! is not supported", name)),
        }
    }

    pub fn parse_pat(&mut self) -> PResult<Pat> {
        self.eat_p("|");
        let first = self.parse_pat_no_or()?;
        if self.is_p("|") {
            let mut ps = vec![first];
            while self.eat_p("|") {
                ps.push(self.parse_pat_no_or()?);
            }
            return Ok(Pat::Or(ps));
        }
        Ok(first)
    }

    fn pat_lit_expr(&mut self) -> PResult<Option<Box<Expr>>> {
        let neg = self.is_p("-");
        let k = if neg { 1 } else { 0 };
        let e = match self.peek_at(k).clone() {
            Tok::Int(v, s) => Expr::Lit(Lit::Int(v, s.map(|x| nm(&x)))),
            Tok::Float(v, _) => Expr::Lit(Lit::Float(v)),
            Tok::Char(c) if !neg => Expr::Lit(Lit::Char(c)),
            Tok::Byte(b) if !neg => Expr::Lit(Lit::Byte(b)),
            Tok::Str(s) if !neg => Expr::Lit(Lit::Str(nm(&s))),
            Tok::Ident(w) if !neg && (w == "true" || w == "false") => Expr::Lit(Lit::Bool(w == "true")),
            _ => return Ok(None),
        };
        for _ in 0..=k {
            self.bump();
        }
        Ok(Some(Box::new(if neg { Expr::Unary(UnOp::Neg, Box::new(e)) } else { e })))
    }

    fn parse_pat_no_or(&mut self) -> PResult<Pat> {
        if self.eat_p("&") || self.eat_p("&&") {
            self.eat_kw("mut");
            return Ok(Pat::Ref(Box::new(self.parse_pat_no_or()?)));
        }
        if self.eat_p("..") {
            return Ok(Pat::Rest);
        }
        if self.is_p("..=") {
            self.bump();
            let hi = self.pat_lit_expr()?.ok_or("bad range pattern")?;
            return Ok(Pat::Range(None, Some(hi), true));
        }
        if let Some(lo) = self.pat_lit_expr()? {
            if self.is_p("..=") || self.is_p("..") {
                let incl = self.is_p("..=");
                self.bump();
                let hi = self.pat_lit_expr()?;
                return Ok(Pat::Range(Some(lo), hi, incl));
            }
            return Ok(Pat::Lit(lo));
        }
        if self.eat_p("(") {
            let mut ps = Vec::new();
            let mut trailing = false;
            while !self.eat_p(")") {
                ps.push(self.parse_pat()?);
                trailing = false;
                if !self.eat_p(",") {
                    self.expect_p(")")?;
                    break;
                }
                trailing = true;
            }
            if ps.len() == 1 && !trailing {
                return Ok(ps.pop().unwrap());
            }
            return Ok(Pat::Tuple(ps));
        }
        if self.eat_p("[") {
            let mut ps = Vec::new();
            while !self.eat_p("]") {
                ps.push(self.parse_pat()?);
                if !self.eat_p(",") {
                    self.expect_p("]")?;
                    break;
                }
            }
            return Ok(Pat::Slice(ps));
        }
        if self.is_kw("_") {
            self.bump();
            return Ok(Pat::Wild);
        }
        if self.is_kw("ref") {
            self.bump();
            self.eat_kw("mut");
            let n = self.ident()?;
            return Ok(Pat::Bind(n, None));
        }
        if self.is_kw("mut") {
            self.bump();
            let n = self.ident()?;
            if self.eat_p("@") {
                return Ok(Pat::Bind(n, Some(Box::new(self.parse_pat_no_or()?))));
            }
            return Ok(Pat::Bind(n, None));
        }
        let mut path = vec![self.ident()?];
        while self.is_p("::") {
            self.bump();
            if self.is_p("<") {
                self.bump();
                while !(self.is_p(">") || self.is_p(">>") || self.split_gt) {
                    self.parse_type()?;
                    self.eat_p(",");
                }
                self.expect_gt()?;
                continue;
            }
            path.push(self.ident()?);
        }
        if self.is_p("(") {
            self.bump();
            let mut ps = Vec::new();
            while !self.eat_p(")") {
                ps.push(self.parse_pat()?);
                if !self.eat_p(",") {
                    self.expect_p(")")?;
                    break;
                }
            }
            return Ok(Pat::TupleStruct(path, ps));
        }
        if self.is_p("{") && path.last().map_or(false, |s| s.chars().next().map_or(false, |c| c.is_uppercase()) || s.starts_with("__")) {
            self.bump();
            let mut fs = Vec::new();
            while !self.eat_p("}") {
                if self.eat_p("..") {
                    self.expect_p("}")?;
                    break;
                }
                self.eat_kw("ref");
                self.eat_kw("mut");
                let f = self.ident()?;
                let p = if self.eat_p(":") { self.parse_pat()? } else { Pat::Bind(f.clone(), None) };
                fs.push((f, p));
                if !self.eat_p(",") {
                    self.expect_p("}")?;
                    break;
                }
            }
            return Ok(Pat::Struct(path, fs));
        }
        if path.len() == 1 {
            let n = path.pop().unwrap();
            let first = n.chars().next().unwrap_or('a');
            if first.is_uppercase() {
                return Ok(Pat::Path(vec![n]));
            }
            if self.eat_p("@") {
                return Ok(Pat::Bind(n, Some(Box::new(self.parse_pat_no_or()?))));
            }
            return Ok(Pat::Bind(n, None));
        }
        Ok(Pat::Path(path))
    }
}

fn is_blocklike(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Block(_) | Expr::If(..) | Expr::Match(..) | Expr::Loop(..) | Expr::While(..) | Expr::For(..) | Expr::Unsafe(_)
    )
}

pub fn parse_fmt(s: &str) -> Result<Vec<FmtPiece>, String> {
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    let mut lit = String::new();
    while i < cs.len() {
        let c = cs[i];
        if c == '{' {
            if cs.get(i + 1) == Some(&'{') {
                lit.push('{');
                i += 2;
                continue;
            }
            let mut j = i + 1;
            while j < cs.len() && cs[j] != '}' {
                j += 1;
            }
            if j >= cs.len() {
                return Err("unterminated `{` in format string".into());
            }
            let inner: String = cs[i + 1..j].iter().collect();
            if !lit.is_empty() {
                out.push(FmtPiece::Lit(std::mem::take(&mut lit)));
            }
            out.push(parse_spec(&inner)?);
            i = j + 1;
            continue;
        }
        if c == '}' {
            if cs.get(i + 1) == Some(&'}') {
                lit.push('}');
                i += 2;
                continue;
            }
            return Err("unmatched `}` in format string".into());
        }
        lit.push(c);
        i += 1;
    }
    if !lit.is_empty() {
        out.push(FmtPiece::Lit(lit));
    }
    Ok(out)
}

fn parse_argref(s: &str) -> FmtArg {
    if s.is_empty() {
        FmtArg::Next
    } else if let Ok(n) = s.parse::<usize>() {
        FmtArg::Index(n)
    } else {
        FmtArg::Name(nm(s))
    }
}

fn parse_spec(inner: &str) -> Result<FmtPiece, String> {
    let (arg, spec) = match inner.find(':') {
        Some(k) => (&inner[..k], &inner[k + 1..]),
        None => (inner, ""),
    };
    let arg = parse_argref(arg.trim());
    let cs: Vec<char> = spec.chars().collect();
    let mut sp = FmtSpec::default();
    let mut i = 0;
    let is_align = |c: char| c == '<' || c == '>' || c == '^';
    if cs.len() >= 2 && is_align(cs[1]) {
        sp.fill = Some(cs[0]);
        sp.align = Some(cs[1]);
        i = 2;
    } else if !cs.is_empty() && is_align(cs[0]) {
        sp.align = Some(cs[0]);
        i = 1;
    }
    if i < cs.len() && (cs[i] == '+' || cs[i] == '-') {
        sp.plus = cs[i] == '+';
        i += 1;
    }
    if i < cs.len() && cs[i] == '#' {
        sp.alt = true;
        i += 1;
    }
    if i < cs.len() && cs[i] == '0' && !(i + 1 < cs.len() && cs[i + 1] == '$') {
        sp.zero = true;
        i += 1;
    }
    // width
    let st = i;
    while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_') {
        i += 1;
    }
    if i > st {
        let w: String = cs[st..i].iter().collect();
        if i < cs.len() && cs[i] == '$' {
            sp.width = Some(Count::Arg(parse_argref(&w)));
            i += 1;
        } else if let Ok(n) = w.parse::<usize>() {
            sp.width = Some(Count::N(n));
        } else {
            // not a width: it's a type like `x` or `?`; rewind
            i = st;
        }
    }
    if i < cs.len() && cs[i] == '.' {
        i += 1;
        if i < cs.len() && cs[i] == '*' {
            sp.prec = Some(Count::Star);
            i += 1;
        } else {
            let st = i;
            while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_') {
                i += 1;
            }
            let w: String = cs[st..i].iter().collect();
            if i < cs.len() && cs[i] == '$' {
                sp.prec = Some(Count::Arg(parse_argref(&w)));
                i += 1;
            } else {
                sp.prec = Some(Count::N(w.parse().map_err(|_| format!("bad precision in {{{}}}", inner))?));
            }
        }
    }
    let rest: String = cs[i..].iter().collect();
    match rest.as_str() {
        "" => {}
        "?" | "#?" => sp.debug = true,
        "x" | "X" | "o" | "b" | "e" | "E" => sp.hex = rest.chars().next(),
        _ => return Err(format!("unsupported format spec {{{}}}", inner)),
    }
    Ok(FmtPiece::Arg { arg, spec: sp })
}
