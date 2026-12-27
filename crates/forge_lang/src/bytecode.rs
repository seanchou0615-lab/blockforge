//! Compiled form of a project: compact stack-machine bytecode.

use crate::ast::Event;
use crate::print::{fmt_num, quote};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

/// A single instruction. Kept at 8 bytes so code stays cache-friendly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Op {
    Const(u32),
    Nil,
    True,
    False,
    LoadLocal(u16),
    StoreLocal(u16),
    /// Per-instance sprite variable.
    LoadVar(u16),
    StoreVar(u16),
    LoadGlobal(u16),
    StoreGlobal(u16),
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Neg,
    Not,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// Pop n values, push a new list.
    MakeList(u16),
    Jump(u32),
    /// Pop; jump if falsy.
    JumpIfFalse(u32),
    /// Pop; jump if truthy.
    JumpIfTrue(u32),
    /// Short-circuit `and`: if top is falsy jump (keeping it), else pop.
    AndJump(u32),
    /// Short-circuit `or`: if top is truthy jump (keeping it), else pop.
    OrJump(u32),
    /// Backward jump for `repeat`/`while`; may yield if the frame budget is spent.
    Loop(u32),
    /// Fused repeat counter: if local <= 0 jump to target, else decrement it.
    RepeatNext(u16, u32),
    Pop,
    /// Yield until the next frame.
    Yield,
    /// Pop seconds; sleep.
    Wait,
    /// Pop message name; broadcast.
    Broadcast,
    CallProc(u16, u8),
    CallBuiltin(u16, u8),
    CallHost(u16, u8),
    /// Pop return value; return from procedure (ends the script at top level).
    Return,
    /// End this script.
    Stop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Const {
    Nil,
    Num(f64),
    Str(String),
    Bool(bool),
    List(Vec<Const>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chunk {
    pub name: String,
    pub code: Vec<Op>,
    pub consts: Vec<Const>,
    pub n_params: u8,
    pub n_locals: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpriteCode {
    pub name: String,
    pub vars: Vec<(String, Const)>,
    pub procs: Vec<Chunk>,
    pub scripts: Vec<(Event, Chunk)>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Program {
    pub globals: Vec<(String, Const)>,
    pub sprites: Vec<SpriteCode>,
}

impl Program {
    pub fn op_count(&self) -> usize {
        self.sprites
            .iter()
            .map(|s| {
                s.procs.iter().map(|c| c.code.len()).sum::<usize>()
                    + s.scripts.iter().map(|(_, c)| c.code.len()).sum::<usize>()
            })
            .sum()
    }

    pub fn disasm(&self) -> String {
        let mut out = String::new();
        for (i, (n, c)) in self.globals.iter().enumerate() {
            let _ = writeln!(out, "global[{i}] {n} = {}", const_str(c));
        }
        for s in &self.sprites {
            let _ = writeln!(out, "\nsprite {}", s.name);
            for (i, (n, c)) in s.vars.iter().enumerate() {
                let _ = writeln!(out, "  var[{i}] {n} = {}", const_str(c));
            }
            for (i, p) in s.procs.iter().enumerate() {
                let _ = writeln!(out, "  proc[{i}] {}", p.name);
                p.disasm_into(&mut out);
            }
            for (ev, c) in &s.scripts {
                let _ = writeln!(out, "  when {}", crate::print::print_event(ev));
                c.disasm_into(&mut out);
            }
        }
        out
    }
}

pub fn const_str(c: &Const) -> String {
    match c {
        Const::Nil => "nil".into(),
        Const::Num(n) => fmt_num(*n),
        Const::Str(s) => quote(s),
        Const::Bool(b) => b.to_string(),
        Const::List(l) => format!("[{}]", l.iter().map(const_str).collect::<Vec<_>>().join(", ")),
    }
}

impl Chunk {
    fn disasm_into(&self, out: &mut String) {
        let _ = writeln!(out, "    ; params={} locals={}", self.n_params, self.n_locals);
        for (i, op) in self.code.iter().enumerate() {
            let extra = match op {
                Op::Const(k) => format!("  ; {}", const_str(&self.consts[*k as usize])),
                Op::CallBuiltin(id, _) => format!("  ; {}", crate::api::BUILTINS[*id as usize].name),
                Op::CallHost(id, _) => format!("  ; {}", crate::api::STD_API[*id as usize].name),
                _ => String::new(),
            };
            let _ = writeln!(out, "    {i:04} {op:?}{extra}");
        }
    }
}
