//! The block tree. Every node here corresponds 1:1 to a block in the visual
//! editor, and 1:1 to a construct in the text script syntax, so projects can
//! round-trip between blocks, text and JSON without loss.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Project {
    pub globals: Vec<VarDecl>,
    pub sprites: Vec<Sprite>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VarDecl {
    pub name: String,
    pub init: Expr,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sprite {
    pub name: String,
    pub vars: Vec<VarDecl>,
    pub procs: Vec<Proc>,
    pub scripts: Vec<Script>,
}

/// A user-defined block ("custom block" / function).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proc {
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
}

/// A hat block plus the stack of blocks under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub event: Event,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Event {
    /// Game starts (the "green flag").
    Start,
    /// Runs once every frame (if the previous run has finished).
    Tick,
    /// A key was pressed.
    Key(String),
    /// A broadcast message was received.
    Message(String),
    /// This sprite was clicked.
    Clicked,
    /// This instance was just created as a clone.
    Cloned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Stmt {
    /// `var name = expr` — declare a script/function local.
    Local(String, Expr),
    /// `name = expr`
    Set(String, Expr),
    /// `name += expr` (use a negative value to subtract)
    Change(String, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Repeat(Expr, Vec<Stmt>),
    /// Loops forever, yielding one frame per iteration.
    Forever(Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    /// Wait N seconds (`wait 0` waits exactly one frame).
    Wait(Expr),
    WaitUntil(Expr),
    Broadcast(Expr),
    /// Stop this script.
    Stop,
    Return(Option<Expr>),
    /// Command block: custom block, builtin or engine API call.
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Var(String),
    List(Vec<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Un(UnOp, Box<Expr>),
    /// Reporter block: custom block, builtin or engine API call.
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnOp {
    Neg,
    Not,
}

impl BinOp {
    pub fn precedence(self) -> u8 {
        use BinOp::*;
        match self {
            Or => 1,
            And => 2,
            Eq | Ne | Lt | Le | Gt | Ge => 3,
            Add | Sub => 4,
            Mul | Div | Mod => 5,
        }
    }

    pub fn symbol(self) -> &'static str {
        use BinOp::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Mod => "%",
            Eq => "==",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            And => "and",
            Or => "or",
        }
    }
}
