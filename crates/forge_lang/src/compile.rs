//! Block AST -> bytecode compiler, with name resolution, arity checking,
//! constant folding and dead-branch elimination.

use crate::api::{find_api, find_builtin};
use crate::ast::*;
use crate::bytecode::*;
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct CompileError {
    /// e.g. `sprite Player / when start`
    pub location: String,
    pub msg: String,
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.msg)
    }
}

impl std::error::Error for CompileError {}

/// Compile a project. Returns every error found, not just the first.
pub fn compile(p: &Project) -> Result<Program, Vec<CompileError>> {
    let mut errors = Vec::new();
    let mut program = Program::default();

    let mut global_idx: HashMap<&str, u16> = HashMap::new();
    for g in &p.globals {
        let loc = format!("global {}", g.name);
        if global_idx.insert(&g.name, program.globals.len() as u16).is_some() {
            errors.push(CompileError { location: loc.clone(), msg: "declared twice".into() });
        }
        match const_value(&fold(&g.init)) {
            Some(c) => program.globals.push((g.name.clone(), c)),
            None => {
                errors.push(CompileError { location: loc, msg: "initial value must be a constant".into() });
                program.globals.push((g.name.clone(), Const::Nil));
            }
        }
    }

    let mut seen_sprites = HashMap::new();
    for s in &p.sprites {
        if seen_sprites.insert(s.name.as_str(), ()).is_some() {
            errors.push(CompileError {
                location: format!("sprite {}", s.name),
                msg: "sprite name used twice".into(),
            });
        }
        program.sprites.push(compile_sprite(s, &global_idx, &mut errors));
    }

    if errors.is_empty() {
        Ok(program)
    } else {
        Err(errors)
    }
}

fn compile_sprite(s: &Sprite, globals: &HashMap<&str, u16>, errors: &mut Vec<CompileError>) -> SpriteCode {
    let mut vars = Vec::new();
    let mut var_idx: HashMap<&str, u16> = HashMap::new();
    for v in &s.vars {
        let loc = format!("sprite {} / var {}", s.name, v.name);
        if var_idx.insert(&v.name, vars.len() as u16).is_some() {
            errors.push(CompileError { location: loc.clone(), msg: "declared twice".into() });
        }
        let c = const_value(&fold(&v.init)).unwrap_or_else(|| {
            errors.push(CompileError { location: loc, msg: "initial value must be a constant".into() });
            Const::Nil
        });
        vars.push((v.name.clone(), c));
    }

    let mut proc_idx: HashMap<&str, (u16, u8)> = HashMap::new();
    for (i, p) in s.procs.iter().enumerate() {
        let loc = format!("sprite {} / fn {}", s.name, p.name);
        if proc_idx.insert(&p.name, (i as u16, p.params.len() as u8)).is_some() {
            errors.push(CompileError { location: loc.clone(), msg: "defined twice".into() });
        }
        if find_builtin(&p.name).is_some() || find_api(&p.name).is_some() {
            errors.push(CompileError { location: loc, msg: "name clashes with a built-in block".into() });
        }
    }

    let env = Env { globals, vars: &var_idx, procs: &proc_idx };

    let procs = s
        .procs
        .iter()
        .map(|p| {
            let loc = format!("sprite {} / fn {}", s.name, p.name);
            let mut fc = FnCompiler::new(&env, p.name.clone(), loc, true);
            for param in &p.params {
                fc.declare(param);
            }
            fc.chunk.n_params = p.params.len() as u8;
            fc.block(&p.body);
            fc.emit(Op::Nil);
            fc.emit(Op::Return);
            errors.append(&mut fc.errors);
            fc.finish()
        })
        .collect();

    let scripts = s
        .scripts
        .iter()
        .map(|sc| {
            let name = format!("when {}", crate::print::print_event(&sc.event));
            let loc = format!("sprite {} / {}", s.name, name);
            let mut fc = FnCompiler::new(&env, name, loc, false);
            fc.block(&sc.body);
            fc.emit(Op::Stop);
            errors.append(&mut fc.errors);
            (sc.event.clone(), fc.finish())
        })
        .collect();

    SpriteCode { name: s.name.clone(), vars, procs, scripts }
}

struct Env<'a> {
    globals: &'a HashMap<&'a str, u16>,
    vars: &'a HashMap<&'a str, u16>,
    procs: &'a HashMap<&'a str, (u16, u8)>,
}

enum Slot {
    Local(u16),
    Var(u16),
    Global(u16),
}

struct FnCompiler<'a> {
    env: &'a Env<'a>,
    chunk: Chunk,
    locals: HashMap<String, u16>,
    const_idx: HashMap<ConstKey, u32>,
    location: String,
    errors: Vec<CompileError>,
    is_proc: bool,
}

#[derive(PartialEq, Eq, Hash)]
enum ConstKey {
    Num(u64),
    Str(String),
}

impl<'a> FnCompiler<'a> {
    fn new(env: &'a Env<'a>, name: String, location: String, is_proc: bool) -> Self {
        FnCompiler {
            env,
            chunk: Chunk { name, code: Vec::new(), consts: Vec::new(), n_params: 0, n_locals: 0 },
            locals: HashMap::new(),
            const_idx: HashMap::new(),
            location,
            errors: Vec::new(),
            is_proc,
        }
    }

    fn finish(self) -> Chunk {
        self.chunk
    }

    fn error(&mut self, msg: impl Into<String>) {
        self.errors.push(CompileError { location: self.location.clone(), msg: msg.into() });
    }

    fn emit(&mut self, op: Op) -> usize {
        self.chunk.code.push(op);
        self.chunk.code.len() - 1
    }

    fn here(&self) -> u32 {
        self.chunk.code.len() as u32
    }

    fn patch(&mut self, at: usize, target: u32) {
        self.chunk.code[at] = match self.chunk.code[at] {
            Op::Jump(_) => Op::Jump(target),
            Op::JumpIfFalse(_) => Op::JumpIfFalse(target),
            Op::JumpIfTrue(_) => Op::JumpIfTrue(target),
            Op::AndJump(_) => Op::AndJump(target),
            Op::OrJump(_) => Op::OrJump(target),
            Op::RepeatNext(s, _) => Op::RepeatNext(s, target),
            other => unreachable!("patching non-jump {other:?}"),
        };
    }

    fn new_local(&mut self) -> u16 {
        let slot = self.chunk.n_locals;
        self.chunk.n_locals += 1;
        slot
    }

    fn declare(&mut self, name: &str) -> u16 {
        if let Some(&s) = self.locals.get(name) {
            return s;
        }
        let s = self.new_local();
        self.locals.insert(name.to_string(), s);
        s
    }

    fn resolve(&mut self, name: &str) -> Option<Slot> {
        if let Some(&s) = self.locals.get(name) {
            Some(Slot::Local(s))
        } else if let Some(&s) = self.env.vars.get(name) {
            Some(Slot::Var(s))
        } else if let Some(&s) = self.env.globals.get(name) {
            Some(Slot::Global(s))
        } else {
            self.error(format!("unknown variable `{name}` (declare it with `var` or `global`)"));
            None
        }
    }

    fn constant(&mut self, c: Const) -> u32 {
        let key = match &c {
            Const::Num(n) => Some(ConstKey::Num(n.to_bits())),
            Const::Str(s) => Some(ConstKey::Str(s.clone())),
            _ => None,
        };
        if let Some(k) = &key {
            if let Some(&i) = self.const_idx.get(k) {
                return i;
            }
        }
        let i = self.chunk.consts.len() as u32;
        self.chunk.consts.push(c);
        if let Some(k) = key {
            self.const_idx.insert(k, i);
        }
        i
    }

    fn block(&mut self, body: &[Stmt]) {
        for s in body {
            self.stmt(s);
            // Anything after an unconditional exit is dead code.
            if matches!(s, Stmt::Stop | Stmt::Return(_) | Stmt::Forever(_)) {
                break;
            }
        }
    }

    fn store(&mut self, slot: Slot) {
        match slot {
            Slot::Local(s) => self.emit(Op::StoreLocal(s)),
            Slot::Var(s) => self.emit(Op::StoreVar(s)),
            Slot::Global(s) => self.emit(Op::StoreGlobal(s)),
        };
    }

    fn load(&mut self, slot: &Slot) {
        match *slot {
            Slot::Local(s) => self.emit(Op::LoadLocal(s)),
            Slot::Var(s) => self.emit(Op::LoadVar(s)),
            Slot::Global(s) => self.emit(Op::LoadGlobal(s)),
        };
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Local(name, e) => {
                self.expr(e);
                let slot = self.declare(name);
                self.emit(Op::StoreLocal(slot));
            }
            Stmt::Set(name, e) => {
                self.expr(e);
                if let Some(slot) = self.resolve(name) {
                    self.store(slot);
                }
            }
            Stmt::Change(name, e) => {
                if let Some(slot) = self.resolve(name) {
                    self.load(&slot);
                    self.expr(e);
                    self.emit(Op::Add);
                    self.store(slot);
                }
            }
            Stmt::If(c, t, e) => match fold(c) {
                Expr::Bool(true) => self.block(t),
                Expr::Bool(false) => self.block(e),
                c => {
                    self.expr(&c);
                    let jf = self.emit(Op::JumpIfFalse(0));
                    self.block(t);
                    if e.is_empty() {
                        let h = self.here();
                        self.patch(jf, h);
                    } else {
                        let jend = self.emit(Op::Jump(0));
                        let h = self.here();
                        self.patch(jf, h);
                        self.block(e);
                        let h = self.here();
                        self.patch(jend, h);
                    }
                }
            },
            Stmt::Repeat(n, body) => {
                let counter = self.new_local();
                self.expr(n);
                self.emit(Op::StoreLocal(counter));
                let top = self.here();
                let check = self.emit(Op::RepeatNext(counter, 0));
                self.block(body);
                self.emit(Op::Loop(top));
                let h = self.here();
                self.patch(check, h);
            }
            Stmt::Forever(body) => {
                let top = self.here();
                self.block(body);
                self.emit(Op::Yield);
                self.emit(Op::Jump(top));
            }
            Stmt::While(c, body) => {
                let c = fold(c);
                if c == Expr::Bool(false) {
                    return;
                }
                let top = self.here();
                self.expr(&c);
                let jf = self.emit(Op::JumpIfFalse(0));
                self.block(body);
                self.emit(Op::Loop(top));
                let h = self.here();
                self.patch(jf, h);
            }
            Stmt::Wait(e) => {
                self.expr(e);
                self.emit(Op::Wait);
            }
            Stmt::WaitUntil(c) => {
                let top = self.here();
                self.expr(c);
                let jt = self.emit(Op::JumpIfTrue(0));
                self.emit(Op::Yield);
                self.emit(Op::Jump(top));
                let h = self.here();
                self.patch(jt, h);
            }
            Stmt::Broadcast(e) => {
                self.expr(e);
                self.emit(Op::Broadcast);
            }
            Stmt::Stop => {
                self.emit(Op::Stop);
            }
            Stmt::Return(e) => {
                if !self.is_proc {
                    if e.is_some() {
                        self.error("`return` with a value is only allowed inside `fn`");
                    }
                    self.emit(Op::Stop);
                    return;
                }
                match e {
                    Some(e) => self.expr(e),
                    None => {
                        self.emit(Op::Nil);
                    }
                }
                self.emit(Op::Return);
            }
            Stmt::Call(name, args) => {
                self.call(name, args);
                self.emit(Op::Pop);
            }
        }
    }

    fn call(&mut self, name: &str, args: &[Expr]) {
        let argc = args.len();
        let (op, arity) = if let Some(&(id, arity)) = self.env.procs.get(name) {
            (Op::CallProc(id, argc as u8), arity)
        } else if let Some((id, b)) = find_builtin(name) {
            (Op::CallBuiltin(id, argc as u8), b.arity)
        } else if let Some((id, a)) = find_api(name) {
            (Op::CallHost(id, argc as u8), a.arity)
        } else {
            self.error(format!("unknown block `{name}`"));
            return;
        };
        if argc != arity as usize {
            self.error(format!("`{name}` takes {arity} input(s) but got {argc}"));
            return;
        }
        for a in args {
            self.expr(a);
        }
        self.emit(op);
    }

    fn expr(&mut self, e: &Expr) {
        let e = fold(e);
        self.expr_folded(&e);
    }

    fn expr_folded(&mut self, e: &Expr) {
        match e {
            Expr::Num(n) => {
                let k = self.constant(Const::Num(*n));
                self.emit(Op::Const(k));
            }
            Expr::Str(s) => {
                let k = self.constant(Const::Str(s.clone()));
                self.emit(Op::Const(k));
            }
            Expr::Bool(true) => {
                self.emit(Op::True);
            }
            Expr::Bool(false) => {
                self.emit(Op::False);
            }
            Expr::Var(name) => {
                if let Some(slot) = self.resolve(name) {
                    self.load(&slot);
                } else {
                    self.emit(Op::Nil);
                }
            }
            Expr::List(items) => {
                for it in items {
                    self.expr_folded(it);
                }
                self.emit(Op::MakeList(items.len() as u16));
            }
            Expr::Un(op, inner) => {
                self.expr_folded(inner);
                self.emit(match op {
                    UnOp::Neg => Op::Neg,
                    UnOp::Not => Op::Not,
                });
            }
            Expr::Bin(BinOp::And, l, r) => {
                self.expr_folded(l);
                let j = self.emit(Op::AndJump(0));
                self.expr_folded(r);
                let h = self.here();
                self.patch(j, h);
            }
            Expr::Bin(BinOp::Or, l, r) => {
                self.expr_folded(l);
                let j = self.emit(Op::OrJump(0));
                self.expr_folded(r);
                let h = self.here();
                self.patch(j, h);
            }
            Expr::Bin(op, l, r) => {
                self.expr_folded(l);
                self.expr_folded(r);
                self.emit(match op {
                    BinOp::Add => Op::Add,
                    BinOp::Sub => Op::Sub,
                    BinOp::Mul => Op::Mul,
                    BinOp::Div => Op::Div,
                    BinOp::Mod => Op::Mod,
                    BinOp::Eq => Op::Eq,
                    BinOp::Ne => Op::Ne,
                    BinOp::Lt => Op::Lt,
                    BinOp::Le => Op::Le,
                    BinOp::Gt => Op::Gt,
                    BinOp::Ge => Op::Ge,
                    BinOp::And | BinOp::Or => unreachable!(),
                });
            }
            Expr::Call(name, args) => self.call(name, args),
        }
    }
}

/// Constant folding. Only folds cases whose result is unambiguous so the
/// runtime semantics are never changed.
pub fn fold(e: &Expr) -> Expr {
    match e {
        Expr::Bin(op, l, r) => {
            let (l, r) = (fold(l), fold(r));
            use BinOp::*;
            match (op, &l, &r) {
                (Add, Expr::Num(a), Expr::Num(b)) => Expr::Num(a + b),
                (Sub, Expr::Num(a), Expr::Num(b)) => Expr::Num(a - b),
                (Mul, Expr::Num(a), Expr::Num(b)) => Expr::Num(a * b),
                (Div, Expr::Num(a), Expr::Num(b)) if *b != 0.0 => Expr::Num(a / b),
                (Lt, Expr::Num(a), Expr::Num(b)) => Expr::Bool(a < b),
                (Le, Expr::Num(a), Expr::Num(b)) => Expr::Bool(a <= b),
                (Gt, Expr::Num(a), Expr::Num(b)) => Expr::Bool(a > b),
                (Ge, Expr::Num(a), Expr::Num(b)) => Expr::Bool(a >= b),
                (Eq, Expr::Num(a), Expr::Num(b)) => Expr::Bool(a == b),
                (Ne, Expr::Num(a), Expr::Num(b)) => Expr::Bool(a != b),
                (Add, Expr::Str(a), Expr::Str(b)) => Expr::Str(format!("{a}{b}")),
                (And, Expr::Bool(a), Expr::Bool(b)) => Expr::Bool(*a && *b),
                (Or, Expr::Bool(a), Expr::Bool(b)) => Expr::Bool(*a || *b),
                (And, Expr::Bool(false), _) => Expr::Bool(false),
                (Or, Expr::Bool(true), _) => Expr::Bool(true),
                _ => Expr::Bin(*op, Box::new(l), Box::new(r)),
            }
        }
        Expr::Un(op, inner) => match (op, fold(inner)) {
            (UnOp::Neg, Expr::Num(n)) => Expr::Num(-n),
            (UnOp::Not, Expr::Bool(b)) => Expr::Bool(!b),
            (op, inner) => Expr::Un(*op, Box::new(inner)),
        },
        Expr::List(items) => Expr::List(items.iter().map(fold).collect()),
        Expr::Call(n, args) => Expr::Call(n.clone(), args.iter().map(fold).collect()),
        other => other.clone(),
    }
}

fn const_value(e: &Expr) -> Option<Const> {
    Some(match e {
        Expr::Num(n) => Const::Num(*n),
        Expr::Str(s) => Const::Str(s.clone()),
        Expr::Bool(b) => Const::Bool(*b),
        Expr::List(items) => Const::List(items.iter().map(const_value).collect::<Option<_>>()?),
        _ => return None,
    })
}
