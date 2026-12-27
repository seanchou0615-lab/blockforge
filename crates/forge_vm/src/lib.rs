//! BlockForge virtual machine.
//!
//! * Every running script is a lightweight coroutine ([`Thread`]) with its own
//!   value stack; `forever` loops and `wait` yield back to the scheduler.
//! * Sprites can have many instances (clones); each has its own variables.
//! * The engine is abstracted behind [`Host`], so the same VM drives the
//!   headless test world and the windowed player.

pub mod value;

use forge_lang::api::bi;
use forge_lang::ast::Event;
use forge_lang::bytecode::{Const, Op, Program};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
pub use value::Value;

pub type InstanceId = u32;

/// Information about the instance a host call is made on behalf of.
pub struct Ctx<'a> {
    pub inst: InstanceId,
    pub sprite: usize,
    pub sprite_name: &'a str,
    pub time: f64,
    pub dt: f64,
}

/// The engine side. `id` indexes [`forge_lang::api::STD_API`].
pub trait Host {
    fn call(&mut self, id: u16, ctx: &Ctx, args: &[Value]) -> Value;
    fn spawned(&mut self, _inst: InstanceId, _sprite: usize, _parent: Option<InstanceId>) {}
    fn despawned(&mut self, _inst: InstanceId) {}
    fn log(&mut self, msg: &str) {
        eprintln!("[forge] {msg}");
    }
}

/// A host that ignores every engine call (useful for pure-logic tests).
pub struct NullHost;

impl Host for NullHost {
    fn call(&mut self, _: u16, _: &Ctx, _: &[Value]) -> Value {
        Value::Nil
    }
}

const MAX_CALL_DEPTH: usize = 512;
const MAX_INSTANCES: usize = 50_000;
/// Backward jumps a single thread may take per frame before it is forced to
/// yield, so a runaway `while` loop can never freeze the game.
const LOOP_BUDGET: u32 = 2_000_000;

struct LChunk {
    code: Box<[Op]>,
    consts: Box<[Value]>,
    n_locals: u16,
}

impl LChunk {
    fn load(c: &forge_lang::bytecode::Chunk) -> Rc<LChunk> {
        Rc::new(LChunk {
            code: c.code.clone().into_boxed_slice(),
            consts: c.consts.iter().map(Value::from_const).collect(),
            n_locals: c.n_locals,
        })
    }
}

struct LSprite {
    name: String,
    var_names: Vec<String>,
    var_init: Vec<Const>,
    procs: Vec<Rc<LChunk>>,
    scripts: Vec<Rc<LChunk>>,
    /// Script indices by event kind.
    on_start: Vec<usize>,
    on_tick: Vec<usize>,
    on_clicked: Vec<usize>,
    on_cloned: Vec<usize>,
    on_key: HashMap<String, Vec<usize>>,
    on_message: HashMap<String, Vec<usize>>,
}

struct Instance {
    sprite: usize,
    vars: Vec<Value>,
    is_clone: bool,
}

struct Frame {
    chunk: Rc<LChunk>,
    pc: usize,
    base: usize,
}

#[derive(Default)]
struct Thread {
    inst: InstanceId,
    sprite: usize,
    script: usize,
    frames: Vec<Frame>,
    stack: Vec<Value>,
    wake_at: f64,
    done: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Stats {
    pub threads: usize,
    pub instances: usize,
    pub frames: u64,
}

pub struct Vm {
    sprites: Vec<LSprite>,
    global_names: Vec<String>,
    globals: Vec<Value>,
    instances: Vec<Option<Instance>>,
    free_ids: Vec<InstanceId>,
    live_instances: usize,
    threads: Vec<Thread>,
    time: f64,
    dt: f64,
    rng: u64,
    frames: u64,
    /// Set by builtins that must end the currently running thread.
    kill_current: bool,
    stop_all: bool,
    started: bool,
}

impl Vm {
    pub fn new(program: &Program) -> Vm {
        let sprites = program
            .sprites
            .iter()
            .map(|s| {
                let mut ls = LSprite {
                    name: s.name.clone(),
                    var_names: s.vars.iter().map(|(n, _)| n.clone()).collect(),
                    var_init: s.vars.iter().map(|(_, c)| c.clone()).collect(),
                    procs: s.procs.iter().map(LChunk::load).collect(),
                    scripts: s.scripts.iter().map(|(_, c)| LChunk::load(c)).collect(),
                    on_start: vec![],
                    on_tick: vec![],
                    on_clicked: vec![],
                    on_cloned: vec![],
                    on_key: HashMap::new(),
                    on_message: HashMap::new(),
                };
                for (i, (ev, _)) in s.scripts.iter().enumerate() {
                    match ev {
                        Event::Start => ls.on_start.push(i),
                        Event::Tick => ls.on_tick.push(i),
                        Event::Clicked => ls.on_clicked.push(i),
                        Event::Cloned => ls.on_cloned.push(i),
                        Event::Key(k) => ls.on_key.entry(k.to_lowercase()).or_default().push(i),
                        Event::Message(m) => ls.on_message.entry(m.clone()).or_default().push(i),
                    }
                }
                ls
            })
            .collect();
        Vm {
            sprites,
            global_names: program.globals.iter().map(|(n, _)| n.clone()).collect(),
            globals: program.globals.iter().map(|(_, c)| Value::from_const(c)).collect(),
            instances: Vec::new(),
            free_ids: Vec::new(),
            live_instances: 0,
            threads: Vec::new(),
            time: 0.0,
            dt: 0.0,
            rng: 0x9E37_79B9_7F4A_7C15,
            frames: 0,
            kill_current: false,
            stop_all: false,
            started: false,
        }
    }

    /// Deterministic random seed (replays and tests).
    pub fn seed(&mut self, seed: u64) {
        self.rng = seed.max(1);
    }

    /// Create the original instance of every sprite and fire `when start`.
    pub fn start(&mut self, host: &mut dyn Host) {
        assert!(!self.started, "Vm::start called twice");
        self.started = true;
        for s in 0..self.sprites.len() {
            let vars = self.sprites[s].var_init.iter().map(Value::from_const).collect();
            let id = self.alloc_instance(Instance { sprite: s, vars, is_clone: false });
            host.spawned(id, s, None);
        }
        for (id, inst) in self.instances.iter().enumerate() {
            let inst = inst.as_ref().unwrap();
            for &sc in &self.sprites[inst.sprite].on_start {
                self.threads.push(new_thread(&self.sprites, id as InstanceId, inst.sprite, sc));
            }
        }
    }

    pub fn key_pressed(&mut self, key: &str) {
        let key = key.to_lowercase();
        self.fire(|s| s.on_key.get(&key).map(|v| v.as_slice()).unwrap_or(&[]));
    }

    pub fn broadcast(&mut self, msg: &str) {
        self.fire(|s| s.on_message.get(msg).map(|v| v.as_slice()).unwrap_or(&[]));
    }

    pub fn clicked(&mut self, inst: InstanceId) {
        let Some(Some(i)) = self.instances.get(inst as usize) else { return };
        let sprite = i.sprite;
        for sc in self.sprites[sprite].on_clicked.clone() {
            self.spawn_or_restart(inst, sprite, sc);
        }
    }

    /// Run one frame: advance time, fire `when tick`, then resume every
    /// thread whose wait has elapsed until it yields.
    pub fn frame(&mut self, host: &mut dyn Host, dt: f64) {
        self.dt = dt;
        self.time += dt;
        self.frames += 1;

        // `when tick` scripts: only start if the previous run has finished.
        if self.sprites.iter().any(|s| !s.on_tick.is_empty()) {
            let running: HashSet<(InstanceId, usize)> =
                self.threads.iter().filter(|t| !t.done).map(|t| (t.inst, t.script)).collect();
            for id in 0..self.instances.len() {
                let Some(inst) = &self.instances[id] else { continue };
                let sprite = inst.sprite;
                for &sc in &self.sprites[sprite].on_tick {
                    if !running.contains(&(id as InstanceId, sc)) {
                        self.threads.push(new_thread(&self.sprites, id as InstanceId, sprite, sc));
                    }
                }
            }
        }

        let mut i = 0;
        while i < self.threads.len() {
            if self.threads[i].done || self.threads[i].wake_at > self.time + 1e-9 {
                i += 1;
                continue;
            }
            let mut t = std::mem::take(&mut self.threads[i]);
            self.run(&mut t, host);
            if self.kill_current {
                t.done = true;
                self.kill_current = false;
            }
            if self.stop_all {
                self.stop_all = false;
                self.threads.clear();
                return;
            }
            self.threads[i] = t;
            i += 1;
        }
        self.threads.retain(|t| !t.done);
    }

    // ----- inspection -----

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn stats(&self) -> Stats {
        Stats { threads: self.threads.len(), instances: self.live_instances, frames: self.frames }
    }

    pub fn is_idle(&self) -> bool {
        self.threads.iter().all(|t| t.done)
    }

    pub fn global(&self, name: &str) -> Option<&Value> {
        let i = self.global_names.iter().position(|n| n == name)?;
        self.globals.get(i)
    }

    pub fn sprite_name(&self, sprite: usize) -> &str {
        &self.sprites[sprite].name
    }

    pub fn sprite_count(&self) -> usize {
        self.sprites.len()
    }

    /// Live instance ids with their sprite index.
    pub fn instances(&self) -> impl Iterator<Item = (InstanceId, usize)> + '_ {
        self.instances
            .iter()
            .enumerate()
            .filter_map(|(i, x)| x.as_ref().map(|inst| (i as InstanceId, inst.sprite)))
    }

    /// Read a sprite variable of an instance.
    pub fn var(&self, inst: InstanceId, name: &str) -> Option<&Value> {
        let i = self.instances.get(inst as usize)?.as_ref()?;
        let idx = self.sprites[i.sprite].var_names.iter().position(|n| n == name)?;
        i.vars.get(idx)
    }

    // ----- internals -----

    fn alloc_instance(&mut self, inst: Instance) -> InstanceId {
        self.live_instances += 1;
        if let Some(id) = self.free_ids.pop() {
            self.instances[id as usize] = Some(inst);
            id
        } else {
            self.instances.push(Some(inst));
            (self.instances.len() - 1) as InstanceId
        }
    }

    fn fire(&mut self, scripts_of: impl Fn(&LSprite) -> &[usize]) {
        let mut todo = Vec::new();
        for (id, inst) in self.instances.iter().enumerate() {
            let Some(inst) = inst else { continue };
            for &sc in scripts_of(&self.sprites[inst.sprite]) {
                todo.push((id as InstanceId, inst.sprite, sc));
            }
        }
        for (id, sprite, sc) in todo {
            self.spawn_or_restart(id, sprite, sc);
        }
    }

    /// Like Scratch: re-triggering a hat block restarts its running script.
    fn spawn_or_restart(&mut self, inst: InstanceId, sprite: usize, script: usize) {
        let fresh = new_thread(&self.sprites, inst, sprite, script);
        if let Some(t) = self.threads.iter_mut().find(|t| !t.done && t.inst == inst && t.script == script && t.sprite == sprite) {
            *t = fresh;
        } else {
            self.threads.push(fresh);
        }
    }

    fn next_random(&mut self) -> f64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn kill_instance_threads(&mut self, inst: InstanceId) {
        for t in &mut self.threads {
            if t.inst == inst {
                t.done = true;
            }
        }
    }

    fn run(&mut self, t: &mut Thread, host: &mut dyn Host) {
        let mut back_edges: u32 = 0;
        'frames: loop {
            let Some(frame) = t.frames.last() else {
                t.done = true;
                return;
            };
            let chunk = frame.chunk.clone();
            let base = frame.base;
            let mut pc = frame.pc;
            let code = &chunk.code;

            macro_rules! save_pc {
                () => {
                    t.frames.last_mut().unwrap().pc = pc
                };
            }
            macro_rules! pop {
                () => {
                    t.stack.pop().unwrap_or_default()
                };
            }
            macro_rules! num_bin {
                ($f:expr) => {{
                    let b = pop!();
                    let a = t.stack.last_mut().unwrap();
                    *a = Value::Num($f(a.num(), b.num()));
                }};
            }
            macro_rules! cmp_bin {
                ($f:expr) => {{
                    let b = pop!();
                    let a = t.stack.last_mut().unwrap();
                    *a = Value::Bool($f(a.compare(&b)));
                }};
            }

            loop {
                let op = code[pc];
                pc += 1;
                match op {
                    Op::Const(k) => t.stack.push(chunk.consts[k as usize].clone()),
                    Op::Nil => t.stack.push(Value::Nil),
                    Op::True => t.stack.push(Value::Bool(true)),
                    Op::False => t.stack.push(Value::Bool(false)),
                    Op::LoadLocal(s) => {
                        let v = t.stack[base + s as usize].clone();
                        t.stack.push(v);
                    }
                    Op::StoreLocal(s) => {
                        let v = pop!();
                        t.stack[base + s as usize] = v;
                    }
                    Op::LoadVar(s) => {
                        let v = match &self.instances[t.inst as usize] {
                            Some(i) => i.vars[s as usize].clone(),
                            None => Value::Nil,
                        };
                        t.stack.push(v);
                    }
                    Op::StoreVar(s) => {
                        let v = pop!();
                        if let Some(i) = &mut self.instances[t.inst as usize] {
                            i.vars[s as usize] = v;
                        }
                    }
                    Op::LoadGlobal(s) => t.stack.push(self.globals[s as usize].clone()),
                    Op::StoreGlobal(s) => self.globals[s as usize] = pop!(),
                    Op::Add => {
                        let b = pop!();
                        let a = t.stack.last_mut().unwrap();
                        *a = match (&*a, &b) {
                            (Value::Num(x), Value::Num(y)) => Value::Num(x + y),
                            (Value::Str(_), _) | (_, Value::Str(_)) => Value::str(&format!("{a}{b}")),
                            _ => Value::Num(a.num() + b.num()),
                        };
                    }
                    Op::Sub => num_bin!(|a: f64, b: f64| a - b),
                    Op::Mul => num_bin!(|a: f64, b: f64| a * b),
                    Op::Div => num_bin!(|a: f64, b: f64| a / b),
                    Op::Mod => num_bin!(|a: f64, b: f64| a - b * (a / b).floor()),
                    Op::Neg => {
                        let a = t.stack.last_mut().unwrap();
                        *a = Value::Num(-a.num());
                    }
                    Op::Not => {
                        let a = t.stack.last_mut().unwrap();
                        *a = Value::Bool(!a.truthy());
                    }
                    Op::Eq => {
                        let b = pop!();
                        let a = t.stack.last_mut().unwrap();
                        *a = Value::Bool(a.loose_eq(&b));
                    }
                    Op::Ne => {
                        let b = pop!();
                        let a = t.stack.last_mut().unwrap();
                        *a = Value::Bool(!a.loose_eq(&b));
                    }
                    Op::Lt => cmp_bin!(|o: std::cmp::Ordering| o.is_lt()),
                    Op::Le => cmp_bin!(|o: std::cmp::Ordering| o.is_le()),
                    Op::Gt => cmp_bin!(|o: std::cmp::Ordering| o.is_gt()),
                    Op::Ge => cmp_bin!(|o: std::cmp::Ordering| o.is_ge()),
                    Op::MakeList(n) => {
                        let start = t.stack.len() - n as usize;
                        let items = t.stack.split_off(start);
                        t.stack.push(Value::list(items));
                    }
                    Op::Jump(to) => pc = to as usize,
                    Op::JumpIfFalse(to) => {
                        if !pop!().truthy() {
                            pc = to as usize;
                        }
                    }
                    Op::JumpIfTrue(to) => {
                        if pop!().truthy() {
                            pc = to as usize;
                        }
                    }
                    Op::AndJump(to) => {
                        if !t.stack.last().unwrap().truthy() {
                            pc = to as usize;
                        } else {
                            t.stack.pop();
                        }
                    }
                    Op::OrJump(to) => {
                        if t.stack.last().unwrap().truthy() {
                            pc = to as usize;
                        } else {
                            t.stack.pop();
                        }
                    }
                    Op::Loop(to) => {
                        pc = to as usize;
                        back_edges += 1;
                        if back_edges >= LOOP_BUDGET {
                            save_pc!();
                            t.wake_at = self.time;
                            return;
                        }
                    }
                    Op::RepeatNext(slot, end) => {
                        let c = &mut t.stack[base + slot as usize];
                        let n = c.num();
                        if n < 0.5 {
                            pc = end as usize;
                        } else {
                            *c = Value::Num(n - 1.0);
                        }
                    }
                    Op::Pop => {
                        t.stack.pop();
                    }
                    Op::Yield => {
                        save_pc!();
                        t.wake_at = self.time;
                        return;
                    }
                    Op::Wait => {
                        let secs = pop!().num().max(0.0);
                        save_pc!();
                        t.wake_at = self.time + secs;
                        return;
                    }
                    Op::Broadcast => {
                        let msg = pop!().to_string();
                        self.broadcast(&msg);
                    }
                    Op::CallProc(id, argc) => {
                        save_pc!();
                        if t.frames.len() >= MAX_CALL_DEPTH {
                            host.log(&format!(
                                "{}: too much recursion (more than {MAX_CALL_DEPTH} nested calls); script stopped",
                                self.sprites[t.sprite].name
                            ));
                            t.done = true;
                            return;
                        }
                        let callee = self.sprites[t.sprite].procs[id as usize].clone();
                        let new_base = t.stack.len() - argc as usize;
                        for _ in argc as u16..callee.n_locals {
                            t.stack.push(Value::Nil);
                        }
                        t.frames.push(Frame { chunk: callee, pc: 0, base: new_base });
                        continue 'frames;
                    }
                    Op::Return => {
                        let v = pop!();
                        let f = t.frames.pop().unwrap();
                        if t.frames.is_empty() {
                            t.done = true;
                            return;
                        }
                        t.stack.truncate(f.base);
                        t.stack.push(v);
                        continue 'frames;
                    }
                    Op::Stop => {
                        t.done = true;
                        return;
                    }
                    Op::CallBuiltin(id, argc) => {
                        let start = t.stack.len() - argc as usize;
                        let r = self.builtin(id, t.inst, &t.stack[start..], host);
                        t.stack.truncate(start);
                        t.stack.push(r);
                        if self.kill_current || self.stop_all {
                            save_pc!();
                            return;
                        }
                    }
                    Op::CallHost(id, argc) => {
                        let start = t.stack.len() - argc as usize;
                        let ctx = Ctx {
                            inst: t.inst,
                            sprite: t.sprite,
                            sprite_name: &self.sprites[t.sprite].name,
                            time: self.time,
                            dt: self.dt,
                        };
                        let r = host.call(id, &ctx, &t.stack[start..]);
                        t.stack.truncate(start);
                        t.stack.push(r);
                    }
                }
            }
        }
    }

    fn builtin(&mut self, id: u16, me: InstanceId, a: &[Value], host: &mut dyn Host) -> Value {
        let n = |i: usize| a[i].num();
        let deg = std::f64::consts::PI / 180.0;
        let list_op = |v: &Value, f: &mut dyn FnMut(&mut Vec<Value>) -> Value| match v {
            Value::List(l) => f(&mut l.borrow_mut()),
            _ => Value::Nil,
        };
        let index = |v: &Value, len: usize| -> Option<usize> {
            let i = v.num();
            if i >= 0.0 && (i as usize) < len {
                Some(i as usize)
            } else {
                None
            }
        };
        match id {
            bi::ABS => n(0).abs().into(),
            bi::SQRT => n(0).sqrt().into(),
            bi::SIN => round_trig((n(0) * deg).sin()).into(),
            bi::COS => round_trig((n(0) * deg).cos()).into(),
            bi::TAN => round_trig((n(0) * deg).tan()).into(),
            bi::ATAN2 => (n(0).atan2(n(1)) / deg).into(),
            bi::FLOOR => n(0).floor().into(),
            bi::CEIL => n(0).ceil().into(),
            bi::ROUND => n(0).round().into(),
            bi::MIN => n(0).min(n(1)).into(),
            bi::MAX => n(0).max(n(1)).into(),
            bi::POW => n(0).powf(n(1)).into(),
            bi::CLAMP => n(0).max(n(1)).min(n(2)).into(),
            bi::RANDOM => {
                let (lo, hi) = (n(0).min(n(1)), n(0).max(n(1)));
                let r = self.next_random();
                if lo.fract() == 0.0 && hi.fract() == 0.0 {
                    (lo + (r * (hi - lo + 1.0)).floor()).min(hi).into()
                } else {
                    (lo + r * (hi - lo)).into()
                }
            }
            bi::TIME => self.time.into(),
            bi::DT => self.dt.into(),
            bi::STR => Value::str(&a[0].to_string()),
            bi::NUM => n(0).into(),
            bi::LEN => match &a[0] {
                Value::List(l) => (l.borrow().len() as f64).into(),
                v => (v.to_string().chars().count() as f64).into(),
            },
            bi::GET => match &a[0] {
                Value::List(l) => {
                    let l = l.borrow();
                    index(&a[1], l.len()).map(|i| l[i].clone()).unwrap_or_default()
                }
                v => {
                    let s = v.to_string();
                    let chars: Vec<char> = s.chars().collect();
                    index(&a[1], chars.len()).map(|i| Value::str(&chars[i].to_string())).unwrap_or_default()
                }
            },
            bi::PUT => list_op(&a[0], &mut |l| {
                if let Some(i) = index(&a[1], l.len()) {
                    l[i] = a[2].clone();
                }
                Value::Nil
            }),
            bi::PUSH => list_op(&a[0], &mut |l| {
                l.push(a[1].clone());
                Value::Nil
            }),
            bi::POP => list_op(&a[0], &mut |l| l.pop().unwrap_or_default()),
            bi::INSERT => list_op(&a[0], &mut |l| {
                let i = (a[1].num().max(0.0) as usize).min(l.len());
                l.insert(i, a[2].clone());
                Value::Nil
            }),
            bi::REMOVE => list_op(&a[0], &mut |l| match index(&a[1], l.len()) {
                Some(i) => l.remove(i),
                None => Value::Nil,
            }),
            bi::CONTAINS => match &a[0] {
                Value::List(l) => l.borrow().iter().any(|v| v.loose_eq(&a[1])).into(),
                v => v.to_string().to_lowercase().contains(&a[1].to_string().to_lowercase()).into(),
            },
            bi::INDEX_OF => match &a[0] {
                Value::List(l) => {
                    (l.borrow().iter().position(|v| v.loose_eq(&a[1])).map(|i| i as f64).unwrap_or(-1.0)).into()
                }
                _ => (-1.0).into(),
            },
            bi::JOIN => match &a[0] {
                Value::List(l) => {
                    let sep = a[1].to_string();
                    Value::str(&l.borrow().iter().map(|v| v.to_string()).collect::<Vec<_>>().join(&sep))
                }
                v => Value::str(&format!("{v}{}", a[1])),
            },
            bi::SUBSTR => {
                let s = a[0].to_string();
                let start = n(1).max(0.0) as usize;
                let len = n(2).max(0.0) as usize;
                Value::str(&s.chars().skip(start).take(len).collect::<String>())
            }
            bi::SPLIT => {
                let s = a[0].to_string();
                let sep = a[1].to_string();
                let parts: Vec<Value> = if sep.is_empty() {
                    s.chars().map(|c| Value::str(&c.to_string())).collect()
                } else {
                    s.split(sep.as_str()).map(Value::str).collect()
                };
                Value::list(parts)
            }
            bi::COPY => match &a[0] {
                Value::List(l) => Value::list(l.borrow().clone()),
                v => v.clone(),
            },
            bi::CLONE => {
                if self.live_instances >= MAX_INSTANCES {
                    host.log("clone limit reached");
                    return Value::Num(-1.0);
                }
                let Some(Some(src)) = self.instances.get(me as usize) else { return Value::Nil };
                let sprite = src.sprite;
                let vars = src.vars.iter().map(Value::deep_copy).collect();
                let id = self.alloc_instance(Instance { sprite, vars, is_clone: true });
                host.spawned(id, sprite, Some(me));
                for sc in self.sprites[sprite].on_cloned.clone() {
                    self.threads.push(new_thread(&self.sprites, id, sprite, sc));
                }
                (id as f64).into()
            }
            bi::DELETE_CLONE => {
                if let Some(Some(inst)) = self.instances.get(me as usize) {
                    if inst.is_clone {
                        self.instances[me as usize] = None;
                        self.free_ids.push(me);
                        self.live_instances -= 1;
                        self.kill_instance_threads(me);
                        host.despawned(me);
                        self.kill_current = true;
                    }
                }
                Value::Nil
            }
            bi::MY_ID => (me as f64).into(),
            bi::IS_CLONE => {
                matches!(self.instances.get(me as usize), Some(Some(i)) if i.is_clone).into()
            }
            bi::STOP_ALL => {
                self.stop_all = true;
                Value::Nil
            }
            _ => Value::Nil,
        }
    }
}

/// Snap values like sin(180°) = 1.2e-16 to exactly 0, as users expect.
fn round_trig(v: f64) -> f64 {
    let r = (v * 1e10).round() / 1e10;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn new_thread(sprites: &[LSprite], inst: InstanceId, sprite: usize, script: usize) -> Thread {
    let chunk = sprites[sprite].scripts[script].clone();
    let stack = vec![Value::Nil; chunk.n_locals as usize];
    Thread {
        inst,
        sprite,
        script,
        frames: vec![Frame { chunk, pc: 0, base: 0 }],
        stack,
        wake_at: 0.0,
        done: false,
    }
}

#[cfg(test)]
mod tests;
