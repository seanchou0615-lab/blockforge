//! Engine core shared by every frontend.
//!
//! [`World`] implements the VM [`Host`]: it owns entity transforms/looks,
//! input state, collisions, camera and visual-novel dialogue state. It does no
//! rendering, so it runs identically in the headless CLI and the windowed
//! player. [`Game`] bundles a [`Vm`] with a [`World`].

use forge_lang::api::STD_API;
use forge_lang::bytecode::Program;
use forge_vm::{Ctx, Host, InstanceId, Value, Vm};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Rect,
    Circle,
}

#[derive(Debug, Clone)]
pub struct Entity {
    pub sprite: usize,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub vx: f32,
    pub vy: f32,
    pub w: f32,
    pub h: f32,
    pub color: [u8; 3],
    pub alpha: f32,
    pub shape: Shape,
    pub costume: Option<String>,
    pub text: Option<String>,
    pub layer: i32,
    pub visible: bool,
}

impl Entity {
    fn new(sprite: usize) -> Entity {
        // Distinct default color per sprite so prototypes are readable.
        const PALETTE: [[u8; 3]; 8] = [
            [66, 135, 245], [245, 87, 66], [76, 200, 120], [245, 196, 66],
            [170, 102, 230], [66, 214, 214], [240, 120, 190], [150, 150, 150],
        ];
        Entity {
            sprite,
            x: 0.0,
            y: 0.0,
            angle: 0.0,
            vx: 0.0,
            vy: 0.0,
            w: 40.0,
            h: 40.0,
            color: PALETTE[sprite % PALETTE.len()],
            alpha: 1.0,
            shape: Shape::Rect,
            costume: None,
            text: None,
            layer: 0,
            visible: true,
        }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        match self.shape {
            Shape::Circle => {
                let r = self.w.min(self.h) / 2.0;
                (px - self.x).powi(2) + (py - self.y).powi(2) <= r * r
            }
            Shape::Rect => (px - self.x).abs() <= self.w / 2.0 && (py - self.y).abs() <= self.h / 2.0,
        }
    }

    pub fn overlaps(&self, o: &Entity) -> bool {
        if self.shape == Shape::Circle && o.shape == Shape::Circle {
            let r = self.w.min(self.h) / 2.0 + o.w.min(o.h) / 2.0;
            return (self.x - o.x).powi(2) + (self.y - o.y).powi(2) <= r * r;
        }
        (self.x - o.x).abs() * 2.0 < self.w + o.w && (self.y - o.y).abs() * 2.0 < self.h + o.h
    }
}

#[derive(Debug, Default, Clone)]
pub struct Input {
    pub keys_down: HashSet<String>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_down: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub speaker: String,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Novel {
    pub dialog: Option<Dialog>,
    pub dialog_done: bool,
    pub choices: Option<Vec<String>>,
    pub choice_result: i32,
    /// (character image, position)
    pub portraits: Vec<(String, String)>,
}

/// Side effects the frontend should perform (play audio, ...).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    PlaySound(String),
    StopSounds,
}

#[derive(Clone, Copy)]
enum Api {
    Goto, Move, Forward, SetX, SetY, X, Y, Turn, SetAngle, Angle, SetVelocity, Vx, Vy, BounceOnEdge,
    Show, Hide, SetSize, SetColor, SetAlpha, SetShape, SetCostume, SetLayer, SetText, SetBackground,
    KeyDown, MouseX, MouseY, MouseDown, Touching, TouchingEdge, DistanceTo, ScreenWidth, ScreenHeight,
    PlaySound, StopSounds, CameraGoto, CameraFollow,
    Say, DialogDone, Choice, ChoiceResult, ShowPortrait, HidePortrait,
    LoadScene, Save, Load, Print,
}

fn api_table() -> Vec<Api> {
    use Api::*;
    STD_API
        .iter()
        .map(|a| match a.name {
            "goto" => Goto, "move" => Move, "forward" => Forward, "set_x" => SetX, "set_y" => SetY,
            "x" => X, "y" => Y, "turn" => Turn, "set_angle" => SetAngle, "angle" => Angle,
            "set_velocity" => SetVelocity, "vx" => Vx, "vy" => Vy, "bounce_on_edge" => BounceOnEdge,
            "show" => Show, "hide" => Hide, "set_size" => SetSize, "set_color" => SetColor,
            "set_alpha" => SetAlpha, "set_shape" => SetShape, "set_costume" => SetCostume,
            "set_layer" => SetLayer, "set_text" => SetText, "set_background" => SetBackground,
            "key_down" => KeyDown, "mouse_x" => MouseX, "mouse_y" => MouseY, "mouse_down" => MouseDown,
            "touching" => Touching, "touching_edge" => TouchingEdge, "distance_to" => DistanceTo,
            "screen_width" => ScreenWidth, "screen_height" => ScreenHeight,
            "play_sound" => PlaySound, "stop_sounds" => StopSounds,
            "camera_goto" => CameraGoto, "camera_follow" => CameraFollow,
            "say" => Say, "dialog_done" => DialogDone, "choice" => Choice, "choice_result" => ChoiceResult,
            "show_portrait" => ShowPortrait, "hide_portrait" => HidePortrait,
            "load_scene" => LoadScene, "save" => Save, "load" => Load, "print" => Print,
            other => panic!("forge_world does not implement API `{other}`"),
        })
        .collect()
}

pub struct World {
    pub entities: Vec<Option<Entity>>,
    pub sprite_names: Vec<String>,
    pub input: Input,
    /// Logical screen size in world units. Origin is the center, +y is up.
    pub width: f32,
    pub height: f32,
    pub background: [u8; 3],
    pub camera: (f32, f32),
    pub novel: Novel,
    pub effects: Vec<Effect>,
    pub pending_broadcasts: Vec<String>,
    pub saves: HashMap<String, String>,
    pub log: Vec<String>,
    pub echo_log: bool,
    api: Vec<Api>,
}

impl World {
    pub fn new(sprite_names: Vec<String>) -> World {
        World {
            entities: Vec::new(),
            sprite_names,
            input: Input::default(),
            width: 960.0,
            height: 540.0,
            background: [24, 26, 33],
            camera: (0.0, 0.0),
            novel: Novel { choice_result: -1, ..Default::default() },
            effects: Vec::new(),
            pending_broadcasts: Vec::new(),
            saves: HashMap::new(),
            log: Vec::new(),
            echo_log: true,
            api: api_table(),
        }
    }

    pub fn entity(&self, id: InstanceId) -> Option<&Entity> {
        self.entities.get(id as usize).and_then(|e| e.as_ref())
    }

    /// Integrate velocities. Call once per frame after the VM.
    pub fn integrate(&mut self, dt: f32) {
        for e in self.entities.iter_mut().flatten() {
            e.x += e.vx * dt;
            e.y += e.vy * dt;
        }
    }

    /// Visible entities sorted back-to-front (stable within a layer).
    pub fn draw_order(&self) -> Vec<(InstanceId, &Entity)> {
        let mut v: Vec<_> = self
            .entities
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.as_ref().filter(|e| e.visible).map(|e| (i as InstanceId, e)))
            .collect();
        v.sort_by_key(|(_, e)| e.layer);
        v
    }

    /// Topmost visible entity under a world-space point.
    pub fn pick(&self, x: f32, y: f32) -> Option<InstanceId> {
        self.draw_order().into_iter().rev().find(|(_, e)| e.contains(x, y)).map(|(i, _)| i)
    }

    /// Player advanced the dialogue (click / enter / space).
    pub fn advance_dialog(&mut self) -> bool {
        if self.novel.dialog.take().is_some() {
            self.novel.dialog_done = true;
            true
        } else {
            false
        }
    }

    pub fn pick_choice(&mut self, index: usize) -> bool {
        match &self.novel.choices {
            Some(c) if index < c.len() => {
                self.novel.choices = None;
                self.novel.choice_result = index as i32;
                true
            }
            _ => false,
        }
    }

    fn edges(&self) -> (f32, f32, f32, f32) {
        let (cx, cy) = self.camera;
        (cx - self.width / 2.0, cx + self.width / 2.0, cy - self.height / 2.0, cy + self.height / 2.0)
    }

    fn touching_edge(&self, e: &Entity) -> bool {
        let (l, r, b, t) = self.edges();
        e.x - e.w / 2.0 <= l || e.x + e.w / 2.0 >= r || e.y - e.h / 2.0 <= b || e.y + e.h / 2.0 >= t
    }

    fn sprite_index(&self, name: &str) -> Option<usize> {
        self.sprite_names.iter().position(|n| n == name)
    }

    fn say_log(&mut self, s: String) {
        if self.echo_log {
            println!("{s}");
        }
        self.log.push(s);
    }
}

fn color_arg(v: &Value) -> u8 {
    v.num().clamp(0.0, 255.0) as u8
}

impl Host for World {
    fn call(&mut self, id: u16, ctx: &Ctx, a: &[Value]) -> Value {
        let n = |i: usize| a[i].num() as f32;
        let me = ctx.inst as usize;
        let api = self.api[id as usize];

        // Calls that don't need this entity.
        match api {
            Api::KeyDown => return self.input.keys_down.contains(&a[0].to_string().to_lowercase()).into(),
            Api::MouseX => return (self.input.mouse_x as f64).into(),
            Api::MouseY => return (self.input.mouse_y as f64).into(),
            Api::MouseDown => return self.input.mouse_down.into(),
            Api::ScreenWidth => return (self.width as f64).into(),
            Api::ScreenHeight => return (self.height as f64).into(),
            Api::SetBackground => {
                self.background = [color_arg(&a[0]), color_arg(&a[1]), color_arg(&a[2])];
                return Value::Nil;
            }
            Api::PlaySound => {
                self.effects.push(Effect::PlaySound(a[0].to_string()));
                return Value::Nil;
            }
            Api::StopSounds => {
                self.effects.push(Effect::StopSounds);
                return Value::Nil;
            }
            Api::CameraGoto => {
                self.camera = (n(0), n(1));
                return Value::Nil;
            }
            Api::Say => {
                let d = Dialog { speaker: a[0].to_string(), text: a[1].to_string() };
                self.say_log(if d.speaker.is_empty() { d.text.clone() } else { format!("{}: {}", d.speaker, d.text) });
                self.novel.dialog = Some(d);
                self.novel.dialog_done = false;
                return Value::Nil;
            }
            Api::DialogDone => return self.novel.dialog_done.into(),
            Api::Choice => {
                let items: Vec<String> = match &a[0] {
                    Value::List(l) => l.borrow().iter().map(|v| v.to_string()).collect(),
                    v => vec![v.to_string()],
                };
                self.say_log(format!("[choice] {}", items.join(" | ")));
                self.novel.choices = Some(items);
                self.novel.choice_result = -1;
                return Value::Nil;
            }
            Api::ChoiceResult => return (self.novel.choice_result as f64).into(),
            Api::ShowPortrait => {
                let (img, pos) = (a[0].to_string(), a[1].to_string());
                self.novel.portraits.retain(|(i, _)| *i != img);
                self.novel.portraits.push((img, pos));
                return Value::Nil;
            }
            Api::HidePortrait => {
                let img = a[0].to_string();
                self.novel.portraits.retain(|(i, _)| *i != img);
                return Value::Nil;
            }
            Api::LoadScene => {
                self.pending_broadcasts.push(format!("scene:{}", a[0]));
                return Value::Nil;
            }
            Api::Save => {
                self.saves.insert(a[0].to_string(), a[1].to_string());
                return Value::Nil;
            }
            Api::Load => return Value::str(self.saves.get(&a[0].to_string()).map(String::as_str).unwrap_or("")),
            Api::Print => {
                self.say_log(a[0].to_string());
                return Value::Nil;
            }
            _ => {}
        }

        // Read-only queries that compare against other entities.
        match api {
            Api::Touching | Api::DistanceTo => {
                let Some(target) = self.sprite_index(&a[0].to_string()) else {
                    return if matches!(api, Api::Touching) { false.into() } else { Value::Num(f64::INFINITY) };
                };
                let Some(Some(e)) = self.entities.get(me) else { return Value::Nil };
                let others = self
                    .entities
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| o.as_ref().filter(|o| i != me && o.sprite == target && o.visible));
                return if matches!(api, Api::Touching) {
                    others.into_iter().any(|o| e.overlaps(o)).into()
                } else {
                    let d = others.map(|o| ((o.x - e.x).powi(2) + (o.y - e.y).powi(2)).sqrt()).fold(f32::INFINITY, f32::min);
                    (d as f64).into()
                };
            }
            Api::TouchingEdge => {
                let Some(Some(e)) = self.entities.get(me) else { return Value::Nil };
                return self.touching_edge(e).into();
            }
            Api::BounceOnEdge => {
                let (l, r, b, t) = self.edges();
                let Some(Some(e)) = self.entities.get_mut(me) else { return Value::Nil };
                if e.x - e.w / 2.0 <= l && e.vx < 0.0 || e.x + e.w / 2.0 >= r && e.vx > 0.0 {
                    e.vx = -e.vx;
                }
                if e.y - e.h / 2.0 <= b && e.vy < 0.0 || e.y + e.h / 2.0 >= t && e.vy > 0.0 {
                    e.vy = -e.vy;
                }
                return Value::Nil;
            }
            Api::CameraFollow => {
                if let Some(Some(e)) = self.entities.get(me) {
                    self.camera = (e.x, e.y);
                }
                return Value::Nil;
            }
            _ => {}
        }

        let Some(Some(e)) = self.entities.get_mut(me) else { return Value::Nil };
        match api {
            Api::Goto => {
                e.x = n(0);
                e.y = n(1);
            }
            Api::Move => {
                e.x += n(0);
                e.y += n(1);
            }
            Api::Forward => {
                let r = e.angle.to_radians();
                e.x += r.cos() * n(0);
                e.y += r.sin() * n(0);
            }
            Api::SetX => e.x = n(0),
            Api::SetY => e.y = n(0),
            Api::X => return (e.x as f64).into(),
            Api::Y => return (e.y as f64).into(),
            Api::Turn => e.angle = (e.angle + n(0)).rem_euclid(360.0),
            Api::SetAngle => e.angle = n(0).rem_euclid(360.0),
            Api::Angle => return (e.angle as f64).into(),
            Api::SetVelocity => {
                e.vx = n(0);
                e.vy = n(1);
            }
            Api::Vx => return (e.vx as f64).into(),
            Api::Vy => return (e.vy as f64).into(),
            Api::Show => e.visible = true,
            Api::Hide => e.visible = false,
            Api::SetSize => {
                e.w = n(0).max(0.0);
                e.h = n(1).max(0.0);
            }
            Api::SetColor => e.color = [color_arg(&a[0]), color_arg(&a[1]), color_arg(&a[2])],
            Api::SetAlpha => e.alpha = n(0).clamp(0.0, 1.0),
            Api::SetShape => {
                e.shape = if a[0].to_string().eq_ignore_ascii_case("circle") { Shape::Circle } else { Shape::Rect }
            }
            Api::SetCostume => e.costume = Some(a[0].to_string()).filter(|s| !s.is_empty()),
            Api::SetLayer => e.layer = n(0) as i32,
            Api::SetText => e.text = Some(a[0].to_string()).filter(|s| !s.is_empty()),
            _ => unreachable!(),
        }
        Value::Nil
    }

    fn spawned(&mut self, inst: InstanceId, sprite: usize, parent: Option<InstanceId>) {
        let i = inst as usize;
        if self.entities.len() <= i {
            self.entities.resize(i + 1, None);
        }
        let e = match parent.and_then(|p| self.entity(p)) {
            Some(p) => p.clone(),
            None => Entity::new(sprite),
        };
        self.entities[i] = Some(e);
    }

    fn despawned(&mut self, inst: InstanceId) {
        if let Some(slot) = self.entities.get_mut(inst as usize) {
            *slot = None;
        }
    }

    fn log(&mut self, msg: &str) {
        self.say_log(format!("[warning] {msg}"));
    }
}

/// VM + world, the unit every frontend drives.
pub struct Game {
    pub vm: Vm,
    pub world: World,
}

impl Game {
    pub fn new(program: &Program) -> Game {
        let vm = Vm::new(program);
        let names = (0..vm.sprite_count()).map(|i| vm.sprite_name(i).to_string()).collect();
        let mut world = World::new(names);
        let mut vm = vm;
        vm.start(&mut world);
        Game { vm, world }
    }

    pub fn frame(&mut self, dt: f64) {
        for msg in std::mem::take(&mut self.world.pending_broadcasts) {
            self.vm.broadcast(&msg);
        }
        self.vm.frame(&mut self.world, dt);
        self.world.integrate(dt as f32);
    }

    pub fn key_down(&mut self, key: &str) {
        let key = key.to_lowercase();
        if self.world.input.keys_down.insert(key.clone()) {
            if (key == "space" || key == "enter") && self.world.advance_dialog() {
                return;
            }
            self.vm.key_pressed(&key);
        }
    }

    pub fn key_up(&mut self, key: &str) {
        self.world.input.keys_down.remove(&key.to_lowercase());
    }

    /// Mouse press at a world-space position.
    pub fn click(&mut self, x: f32, y: f32) {
        self.world.input.mouse_x = x;
        self.world.input.mouse_y = y;
        self.world.input.mouse_down = true;
        if self.world.novel.choices.is_some() {
            return; // the frontend resolves choice clicks itself
        }
        if self.world.advance_dialog() {
            return;
        }
        if let Some(id) = self.world.pick(x, y) {
            self.vm.clicked(id);
        }
    }

    pub fn release(&mut self) {
        self.world.input.mouse_down = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(src: &str) -> Game {
        let prog = forge_lang::build(src).unwrap_or_else(|e| panic!("{e}"));
        let mut g = Game::new(&prog);
        g.world.echo_log = false;
        g
    }

    #[test]
    fn every_api_is_implemented() {
        assert_eq!(api_table().len(), STD_API.len());
    }

    #[test]
    fn movement_input_and_velocity() {
        let mut g = game(
            r#"sprite P {
                when start { goto(10, 20)  set_velocity(60, 0) }
                when tick { if key_down("up") { move(0, 5) } }
            }"#,
        );
        g.frame(1.0 / 60.0);
        g.key_down("Up");
        g.frame(1.0 / 60.0);
        g.frame(1.0 / 60.0);
        let e = g.world.entity(0).unwrap();
        assert!((e.x - 13.0).abs() < 1e-4, "{}", e.x);
        assert_eq!(e.y, 30.0);
    }

    #[test]
    fn collision_and_clones_inherit_transform() {
        let mut g = game(
            r#"global hits = 0
            sprite Player { when start { goto(0, 0) } when tick { if touching("Coin") { hits += 1 } } }
            sprite Coin { when start { goto(500, 0)  clone() } when cloned { goto(10, 0) } }"#,
        );
        g.frame(0.016);
        g.frame(0.016);
        assert_eq!(g.vm.global("hits").unwrap().num(), 1.0);
        assert_eq!(g.world.entities.iter().flatten().count(), 3);
    }

    #[test]
    fn visual_novel_flow() {
        let mut g = game(
            r#"global picked = -1
            sprite Story { when start {
                say("Alice", "Hello!")
                wait until dialog_done()
                choice(["Tea", "Coffee"])
                wait until choice_result() >= 0
                picked = choice_result()
                say("Alice", "Good choice.")
            } }"#,
        );
        g.frame(0.016);
        assert_eq!(g.world.novel.dialog.as_ref().unwrap().text, "Hello!");
        g.frame(0.016);
        g.key_down("space");
        g.frame(0.016);
        assert_eq!(g.world.novel.choices.as_ref().unwrap(), &vec!["Tea".to_string(), "Coffee".to_string()]);
        assert!(g.world.pick_choice(1));
        g.frame(0.016);
        assert_eq!(g.vm.global("picked").unwrap().num(), 1.0);
        assert_eq!(g.world.novel.dialog.as_ref().unwrap().text, "Good choice.");
    }

    #[test]
    fn click_picks_topmost() {
        let mut g = game(
            r#"global who = ""
            sprite Back { when start { set_layer(0) } when clicked { who = "back" } }
            sprite Front { when start { set_layer(1) } when clicked { who = "front" } }"#,
        );
        g.frame(0.016);
        g.click(5.0, 5.0);
        g.frame(0.016);
        assert_eq!(g.vm.global("who").unwrap().to_string(), "front");
    }

    #[test]
    fn scene_switch_broadcasts() {
        let mut g = game(
            r#"global s = ""
            sprite M { when start { load_scene("level2") } when message "scene:level2" { s = "ok" } }"#,
        );
        g.frame(0.016);
        g.frame(0.016);
        assert_eq!(g.vm.global("s").unwrap().to_string(), "ok");
    }
}
