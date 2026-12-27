//! Text script syntax: lexer + recursive-descent parser producing the block AST.
//!
//! ```text
//! global score = 0
//!
//! sprite Player {
//!     var speed = 4
//!
//!     fn clamp(v, lo, hi) {
//!         if v < lo { return lo }
//!         if v > hi { return hi }
//!         return v
//!     }
//!
//!     when start {
//!         goto(0, 0)
//!         forever {
//!             if key_down("right") { move(speed, 0) }
//!         }
//!     }
//!
//!     when message "hit" { score += 1 }
//! }
//! ```

use crate::ast::*;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    pub line: u32,
    pub col: u32,
    pub msg: String,
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)
    }
}

impl std::error::Error for SyntaxError {}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    Sym(&'static str),
    Eof,
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    line: u32,
    col: u32,
}

const SYMBOLS: &[&str] = &[
    "+=", "-=", "==", "!=", "<=", ">=", "&&", "||", "{", "}", "(", ")", "[", "]", ",", "=", "<",
    ">", "+", "-", "*", "/", "%", "!",
];

fn lex(src: &str) -> Result<Vec<Token>, SyntaxError> {
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    let err = |line, col, msg: String| SyntaxError { line, col, msg };

    while i < chars.len() {
        let c = chars[i];
        let (tl, tc) = (line, col);
        // whitespace
        if c == '\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c.is_whitespace() || c == ';' {
            i += 1;
            col += 1;
            continue;
        }
        // comments: `//` or `#`
        if c == '#' || (c == '/' && chars.get(i + 1) == Some(&'/')) {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().filter(|&&c| c != '_').collect();
            let n = text
                .parse::<f64>()
                .map_err(|_| err(tl, tc, format!("invalid number `{text}`")))?;
            col += (i - start) as u32;
            toks.push(Token { tok: Tok::Num(n), line: tl, col: tc });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            col += (i - start) as u32;
            toks.push(Token { tok: Tok::Ident(chars[start..i].iter().collect()), line: tl, col: tc });
            continue;
        }
        if c == '"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            loop {
                match chars.get(i) {
                    None | Some('\n') => return Err(err(tl, tc, "unterminated string".into())),
                    Some('"') => {
                        i += 1;
                        col += 1;
                        break;
                    }
                    Some('\\') => {
                        let e = chars.get(i + 1).copied().unwrap_or(' ');
                        s.push(match e {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                        i += 2;
                        col += 2;
                    }
                    Some(&ch) => {
                        s.push(ch);
                        i += 1;
                        col += 1;
                    }
                }
            }
            toks.push(Token { tok: Tok::Str(s), line: tl, col: tc });
            continue;
        }
        let mut matched = false;
        for sym in SYMBOLS {
            let n = sym.len();
            if i + n <= chars.len() && chars[i..i + n].iter().copied().eq(sym.chars()) {
                toks.push(Token { tok: Tok::Sym(sym), line: tl, col: tc });
                i += n;
                col += n as u32;
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(err(tl, tc, format!("unexpected character `{c}`")));
        }
    }
    toks.push(Token { tok: Tok::Eof, line, col });
    Ok(toks)
}

pub fn parse(src: &str) -> Result<Project, SyntaxError> {
    let toks = lex(src)?;
    Parser { toks, pos: 0 }.project()
}

/// Parse a single expression (used by the editor for inline inputs).
pub fn parse_expr(src: &str) -> Result<Expr, SyntaxError> {
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0 };
    let e = p.expr()?;
    p.expect_eof()?;
    Ok(e)
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

type PResult<T> = Result<T, SyntaxError>;

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }
    fn peek_at(&self, n: usize) -> &Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].tok
    }
    fn line(&self) -> u32 {
        self.toks[self.pos].line
    }
    fn next(&mut self) -> Tok {
        let t = self.toks[self.pos].tok.clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn error<T>(&self, msg: impl Into<String>) -> PResult<T> {
        let t = &self.toks[self.pos];
        Err(SyntaxError { line: t.line, col: t.col, msg: msg.into() })
    }
    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Ident(x) if x == k)
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        if self.is_sym(s) {
            self.next();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.next();
            true
        } else {
            false
        }
    }
    fn expect_sym(&mut self, s: &str) -> PResult<()> {
        if self.eat_sym(s) {
            Ok(())
        } else {
            self.error(format!("expected `{s}`, found {}", describe(self.peek())))
        }
    }
    fn expect_eof(&self) -> PResult<()> {
        if *self.peek() == Tok::Eof {
            Ok(())
        } else {
            self.error(format!("unexpected {}", describe(self.peek())))
        }
    }
    fn ident(&mut self) -> PResult<String> {
        match self.peek().clone() {
            Tok::Ident(s) if !is_keyword(&s) => {
                self.next();
                Ok(s)
            }
            other => self.error(format!("expected a name, found {}", describe(&other))),
        }
    }
    fn string(&mut self) -> PResult<String> {
        match self.peek().clone() {
            Tok::Str(s) => {
                self.next();
                Ok(s)
            }
            other => self.error(format!("expected a string, found {}", describe(&other))),
        }
    }

    fn project(&mut self) -> PResult<Project> {
        let mut p = Project::default();
        loop {
            if *self.peek() == Tok::Eof {
                return Ok(p);
            }
            if self.eat_kw("global") {
                p.globals.push(self.var_decl()?);
            } else if self.eat_kw("sprite") {
                p.sprites.push(self.sprite()?);
            } else {
                return self.error(format!("expected `global` or `sprite`, found {}", describe(self.peek())));
            }
        }
    }

    fn var_decl(&mut self) -> PResult<VarDecl> {
        let name = self.ident()?;
        self.expect_sym("=")?;
        let init = self.expr()?;
        Ok(VarDecl { name, init })
    }

    fn sprite(&mut self) -> PResult<Sprite> {
        let name = self.ident()?;
        let mut s = Sprite { name, ..Default::default() };
        self.expect_sym("{")?;
        while !self.eat_sym("}") {
            if self.eat_kw("var") {
                s.vars.push(self.var_decl()?);
            } else if self.eat_kw("fn") {
                let name = self.ident()?;
                self.expect_sym("(")?;
                let mut params = Vec::new();
                if !self.eat_sym(")") {
                    loop {
                        params.push(self.ident()?);
                        if self.eat_sym(")") {
                            break;
                        }
                        self.expect_sym(",")?;
                    }
                }
                let body = self.block()?;
                s.procs.push(Proc { name, params, body });
            } else if self.eat_kw("when") {
                let event = self.event()?;
                let body = self.block()?;
                s.scripts.push(Script { event, body });
            } else {
                return self.error(format!(
                    "expected `var`, `fn` or `when` inside sprite, found {}",
                    describe(self.peek())
                ));
            }
        }
        Ok(s)
    }

    fn event(&mut self) -> PResult<Event> {
        let kw = match self.peek().clone() {
            Tok::Ident(k) => k,
            other => return self.error(format!("expected an event, found {}", describe(&other))),
        };
        self.next();
        Ok(match kw.as_str() {
            "start" => Event::Start,
            "tick" => Event::Tick,
            "clicked" => Event::Clicked,
            "cloned" => Event::Cloned,
            "key" => Event::Key(self.string()?),
            "message" => Event::Message(self.string()?),
            _ => {
                self.pos -= 1;
                return self.error(format!(
                    "unknown event `{kw}` (expected start, tick, key, message, clicked, cloned)"
                ));
            }
        })
    }

    fn block(&mut self) -> PResult<Vec<Stmt>> {
        self.expect_sym("{")?;
        let mut body = Vec::new();
        while !self.eat_sym("}") {
            if *self.peek() == Tok::Eof {
                return self.error("unclosed `{`");
            }
            body.push(self.stmt()?);
        }
        Ok(body)
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        if self.eat_kw("var") {
            let d = self.var_decl()?;
            return Ok(Stmt::Local(d.name, d.init));
        }
        if self.eat_kw("if") {
            return self.if_rest();
        }
        if self.eat_kw("repeat") {
            let n = self.expr()?;
            return Ok(Stmt::Repeat(n, self.block()?));
        }
        if self.eat_kw("forever") {
            return Ok(Stmt::Forever(self.block()?));
        }
        if self.eat_kw("while") {
            let c = self.expr()?;
            return Ok(Stmt::While(c, self.block()?));
        }
        if self.eat_kw("wait") {
            if self.eat_kw("until") {
                return Ok(Stmt::WaitUntil(self.expr()?));
            }
            return Ok(Stmt::Wait(self.expr()?));
        }
        if self.eat_kw("broadcast") {
            return Ok(Stmt::Broadcast(self.expr()?));
        }
        if self.eat_kw("stop") {
            return Ok(Stmt::Stop);
        }
        if self.is_kw("return") {
            let line = self.line();
            self.next();
            // A return value must start on the same line.
            if self.line() == line && !self.is_sym("}") && *self.peek() != Tok::Eof {
                return Ok(Stmt::Return(Some(self.expr()?)));
            }
            return Ok(Stmt::Return(None));
        }
        let name = self.ident()?;
        if self.eat_sym("=") {
            return Ok(Stmt::Set(name, self.expr()?));
        }
        if self.eat_sym("+=") {
            return Ok(Stmt::Change(name, self.expr()?));
        }
        if self.eat_sym("-=") {
            let e = self.expr()?;
            return Ok(Stmt::Change(name, negate(e)));
        }
        if self.is_sym("(") {
            let args = self.args()?;
            return Ok(Stmt::Call(name, args));
        }
        self.error(format!("expected `=`, `+=`, `-=` or `(` after `{name}`"))
    }

    fn if_rest(&mut self) -> PResult<Stmt> {
        let cond = self.expr()?;
        let then = self.block()?;
        let mut els = Vec::new();
        if self.eat_kw("else") {
            if self.eat_kw("if") {
                els.push(self.if_rest()?);
            } else {
                els = self.block()?;
            }
        }
        Ok(Stmt::If(cond, then, els))
    }

    fn args(&mut self) -> PResult<Vec<Expr>> {
        self.expect_sym("(")?;
        let mut args = Vec::new();
        if self.eat_sym(")") {
            return Ok(args);
        }
        loop {
            args.push(self.expr()?);
            if self.eat_sym(")") {
                return Ok(args);
            }
            self.expect_sym(",")?;
        }
    }

    pub fn expr(&mut self) -> PResult<Expr> {
        self.binary(1)
    }

    fn bin_op(&self) -> Option<BinOp> {
        Some(match self.peek() {
            Tok::Sym("+") => BinOp::Add,
            Tok::Sym("-") => BinOp::Sub,
            Tok::Sym("*") => BinOp::Mul,
            Tok::Sym("/") => BinOp::Div,
            Tok::Sym("%") => BinOp::Mod,
            Tok::Sym("==") => BinOp::Eq,
            Tok::Sym("!=") => BinOp::Ne,
            Tok::Sym("<") => BinOp::Lt,
            Tok::Sym("<=") => BinOp::Le,
            Tok::Sym(">") => BinOp::Gt,
            Tok::Sym(">=") => BinOp::Ge,
            Tok::Sym("&&") => BinOp::And,
            Tok::Sym("||") => BinOp::Or,
            Tok::Ident(k) if k == "and" => BinOp::And,
            Tok::Ident(k) if k == "or" => BinOp::Or,
            _ => return None,
        })
    }

    fn binary(&mut self, min_prec: u8) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        while let Some(op) = self.bin_op() {
            let prec = op.precedence();
            if prec < min_prec {
                break;
            }
            self.next();
            let rhs = self.binary(prec + 1)?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        if self.eat_sym("-") {
            let e = self.unary()?;
            return Ok(match e {
                Expr::Num(n) => Expr::Num(-n),
                e => Expr::Un(UnOp::Neg, Box::new(e)),
            });
        }
        if self.eat_sym("!") || self.eat_kw("not") {
            return Ok(Expr::Un(UnOp::Not, Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> PResult<Expr> {
        match self.peek().clone() {
            Tok::Num(n) => {
                self.next();
                Ok(Expr::Num(n))
            }
            Tok::Str(s) => {
                self.next();
                Ok(Expr::Str(s))
            }
            Tok::Sym("(") => {
                self.next();
                let e = self.expr()?;
                self.expect_sym(")")?;
                Ok(e)
            }
            Tok::Sym("[") => {
                self.next();
                let mut items = Vec::new();
                if !self.eat_sym("]") {
                    loop {
                        items.push(self.expr()?);
                        if self.eat_sym("]") {
                            break;
                        }
                        self.expect_sym(",")?;
                    }
                }
                Ok(Expr::List(items))
            }
            Tok::Ident(k) if k == "true" => {
                self.next();
                Ok(Expr::Bool(true))
            }
            Tok::Ident(k) if k == "false" => {
                self.next();
                Ok(Expr::Bool(false))
            }
            Tok::Ident(_) => {
                let name = self.ident()?;
                if matches!(self.peek_at(0), Tok::Sym("(")) {
                    Ok(Expr::Call(name, self.args()?))
                } else {
                    Ok(Expr::Var(name))
                }
            }
            other => self.error(format!("expected a value, found {}", describe(&other))),
        }
    }
}

fn negate(e: Expr) -> Expr {
    match e {
        Expr::Num(n) => Expr::Num(-n),
        e => Expr::Un(UnOp::Neg, Box::new(e)),
    }
}

pub const KEYWORDS: &[&str] = &[
    "global", "sprite", "var", "fn", "when", "if", "else", "repeat", "forever", "while", "wait",
    "until", "broadcast", "stop", "return", "true", "false", "and", "or", "not",
];

pub fn is_keyword(s: &str) -> bool {
    KEYWORDS.contains(&s)
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Ident(s) => format!("`{s}`"),
        Tok::Num(n) => format!("number {n}"),
        Tok::Str(s) => format!("string \"{s}\""),
        Tok::Sym(s) => format!("`{s}`"),
        Tok::Eof => "end of file".into(),
    }
}
