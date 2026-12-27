//! Pretty-printer: block AST -> canonical text script.
//! `parse(print(p)) == p` for every project (tested).

use crate::ast::*;
use std::fmt::Write;

pub fn print_project(p: &Project) -> String {
    let mut out = String::new();
    for g in &p.globals {
        let _ = writeln!(out, "global {} = {}", g.name, print_expr(&g.init));
    }
    for (i, s) in p.sprites.iter().enumerate() {
        if i > 0 || !p.globals.is_empty() {
            out.push('\n');
        }
        print_sprite(&mut out, s);
    }
    out
}

fn print_sprite(out: &mut String, s: &Sprite) {
    let _ = writeln!(out, "sprite {} {{", s.name);
    let mut first = true;
    let mut sep = |out: &mut String| {
        if !first {
            out.push('\n');
        }
        first = false;
    };
    if !s.vars.is_empty() {
        sep(out);
        for v in &s.vars {
            let _ = writeln!(out, "    var {} = {}", v.name, print_expr(&v.init));
        }
    }
    for p in &s.procs {
        sep(out);
        let _ = write!(out, "    fn {}({}) ", p.name, p.params.join(", "));
        print_block(out, &p.body, 1);
        out.push('\n');
    }
    for sc in &s.scripts {
        sep(out);
        let _ = write!(out, "    when {} ", print_event(&sc.event));
        print_block(out, &sc.body, 1);
        out.push('\n');
    }
    out.push_str("}\n");
}

pub fn print_event(e: &Event) -> String {
    match e {
        Event::Start => "start".into(),
        Event::Tick => "tick".into(),
        Event::Clicked => "clicked".into(),
        Event::Cloned => "cloned".into(),
        Event::Key(k) => format!("key {}", quote(k)),
        Event::Message(m) => format!("message {}", quote(m)),
    }
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn print_block(out: &mut String, body: &[Stmt], level: usize) {
    if body.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push_str("{\n");
    for s in body {
        indent(out, level + 1);
        print_stmt(out, s, level + 1);
        out.push('\n');
    }
    indent(out, level);
    out.push('}');
}

pub fn print_stmt(out: &mut String, s: &Stmt, level: usize) {
    match s {
        Stmt::Local(n, e) => {
            let _ = write!(out, "var {n} = {}", print_expr(e));
        }
        Stmt::Set(n, e) => {
            let _ = write!(out, "{n} = {}", print_expr(e));
        }
        Stmt::Change(n, e) => {
            let _ = write!(out, "{n} += {}", print_expr(e));
        }
        Stmt::If(c, t, e) => {
            let _ = write!(out, "if {} ", print_expr(c));
            print_block(out, t, level);
            match e.as_slice() {
                [] => {}
                [inner @ Stmt::If(..)] => {
                    out.push_str(" else ");
                    print_stmt(out, inner, level);
                }
                _ => {
                    out.push_str(" else ");
                    print_block(out, e, level);
                }
            }
        }
        Stmt::Repeat(n, b) => {
            let _ = write!(out, "repeat {} ", print_expr(n));
            print_block(out, b, level);
        }
        Stmt::Forever(b) => {
            out.push_str("forever ");
            print_block(out, b, level);
        }
        Stmt::While(c, b) => {
            let _ = write!(out, "while {} ", print_expr(c));
            print_block(out, b, level);
        }
        Stmt::Wait(e) => {
            let _ = write!(out, "wait {}", print_expr(e));
        }
        Stmt::WaitUntil(e) => {
            let _ = write!(out, "wait until {}", print_expr(e));
        }
        Stmt::Broadcast(e) => {
            let _ = write!(out, "broadcast {}", print_expr(e));
        }
        Stmt::Stop => out.push_str("stop"),
        Stmt::Return(None) => out.push_str("return"),
        Stmt::Return(Some(e)) => {
            let _ = write!(out, "return {}", print_expr(e));
        }
        Stmt::Call(n, args) => {
            let _ = write!(out, "{n}({})", print_args(args));
        }
    }
}

fn print_args(args: &[Expr]) -> String {
    args.iter().map(print_expr).collect::<Vec<_>>().join(", ")
}

pub fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

pub fn print_expr(e: &Expr) -> String {
    expr_prec(e, 0)
}

fn expr_prec(e: &Expr, parent: u8) -> String {
    match e {
        Expr::Num(n) => {
            let s = fmt_num(*n);
            // Negative literals bind like unary minus.
            if *n < 0.0 && parent > 5 {
                format!("({s})")
            } else {
                s
            }
        }
        Expr::Str(s) => quote(s),
        Expr::Bool(b) => b.to_string(),
        Expr::Var(v) => v.clone(),
        Expr::List(items) => format!("[{}]", print_args(items)),
        Expr::Call(n, args) => format!("{n}({})", print_args(args)),
        Expr::Un(UnOp::Neg, inner) => format!("-{}", expr_prec(inner, 6)),
        Expr::Un(UnOp::Not, inner) => format!("not {}", expr_prec(inner, 6)),
        Expr::Bin(op, l, r) => {
            let p = op.precedence();
            // Left-associative: right child needs parens on equal precedence.
            let s = format!("{} {} {}", expr_prec(l, p), op.symbol(), expr_prec(r, p + 1));
            if p < parent {
                format!("({s})")
            } else {
                s
            }
        }
    }
}
