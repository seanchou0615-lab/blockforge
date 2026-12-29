//! Names the compiler knows about besides user-defined blocks.
//!
//! * [`BUILTINS`] are implemented inside the VM (math, lists, strings, clones).
//! * [`STD_API`] is the engine API implemented by the host (world/renderer).
//!   The id of an API function is its index in this table, so the compiler,
//!   the headless world and the windowed player all agree.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Motion,
    Looks,
    Sensing,
    Input,
    Sound,
    Camera,
    ThreeD,
    Novel,
    Ai,
    Net,
    Scene,
    Debug,
}

#[derive(Debug, Clone, Copy)]
pub struct ApiFn {
    pub name: &'static str,
    pub arity: u8,
    /// True if this block reports a value (reporter), false for commands.
    pub returns: bool,
    pub category: Category,
    pub doc: &'static str,
}

const fn f(name: &'static str, arity: u8, returns: bool, category: Category, doc: &'static str) -> ApiFn {
    ApiFn { name, arity, returns, category, doc }
}

use Category::*;

pub const STD_API: &[ApiFn] = &[
    // --- motion ---
    f("goto", 2, false, Motion, "Move to position (x, y)."),
    f("move", 2, false, Motion, "Move by (dx, dy)."),
    f("forward", 1, false, Motion, "Move n units in the facing direction."),
    f("set_x", 1, false, Motion, "Set x position."),
    f("set_y", 1, false, Motion, "Set y position."),
    f("x", 0, true, Motion, "Current x position."),
    f("y", 0, true, Motion, "Current y position."),
    f("turn", 1, false, Motion, "Rotate by degrees (counter-clockwise)."),
    f("set_angle", 1, false, Motion, "Set rotation in degrees."),
    f("angle", 0, true, Motion, "Current rotation in degrees."),
    f("set_velocity", 2, false, Motion, "Set velocity (units per second), integrated each frame."),
    f("vx", 0, true, Motion, "Velocity x."),
    f("vy", 0, true, Motion, "Velocity y."),
    f("bounce_on_edge", 0, false, Motion, "Reflect velocity if touching the screen edge."),
    // --- looks ---
    f("show", 0, false, Looks, "Make visible."),
    f("hide", 0, false, Looks, "Make invisible."),
    f("set_size", 2, false, Looks, "Set width and height."),
    f("set_color", 3, false, Looks, "Set tint color (r, g, b in 0..255)."),
    f("set_alpha", 1, false, Looks, "Set opacity 0..1."),
    f("set_shape", 1, false, Looks, "\"rect\" or \"circle\"."),
    f("set_costume", 1, false, Looks, "Set image file (path relative to project)."),
    f("set_layer", 1, false, Looks, "Draw order; higher is in front."),
    f("set_text", 1, false, Looks, "Show a text label on this sprite."),
    f("set_background", 3, false, Looks, "Set background color (r, g, b)."),
    // --- sensing & unified input ---
    f("key_down", 1, true, Sensing, "Is the key held? e.g. \"left\", \"space\", \"a\"."),
    f("mouse_x", 0, true, Sensing, "Mouse x in world units."),
    f("mouse_y", 0, true, Sensing, "Mouse y in world units."),
    f("mouse_down", 0, true, Sensing, "Is the left mouse button held?"),
    f("touching", 1, true, Sensing, "Touching any instance of the named sprite?"),
    f("touching_edge", 0, true, Sensing, "Touching the edge of the screen?"),
    f("distance_to", 1, true, Sensing, "Distance to the named sprite (nearest instance)."),
    f("screen_width", 0, true, Sensing, "Logical screen width."),
    f("screen_height", 0, true, Sensing, "Logical screen height."),
    f("axis", 1, true, Input, "Unified analog axis (-1..1): \"move_x\", \"move_y\", \"look_x\", \"look_y\", \"lx\", \"ly\", \"rx\", \"ry\", \"wheel\"."),
    f("action_down", 1, true, Input, "Logical action pressed across keyboard/gamepad/touch: \"jump\", \"fire\", \"interact\", \"sprint\"."),
    f("gamepad_button", 1, true, Input, "Is gamepad button index/name held? (e.g. 0 / \"a\", \"b\", \"x\", \"y\")."),
    f("mouse_dx", 0, true, Input, "Relative pointer delta X (for FPS look / orbit)."),
    f("mouse_dy", 0, true, Input, "Relative pointer delta Y (for FPS look / orbit)."),
    f("set_input_mode", 1, false, Input, "Switch input profile: \"standard\", \"orbit\", \"fps\", \"gamepad\", \"touch\"."),
    // --- sound ---
    f("play_sound", 1, false, Sound, "Play a sound file."),
    f("stop_sounds", 0, false, Sound, "Stop all sounds."),
    // --- camera ---
    f("camera_goto", 2, false, Camera, "Center the camera on (x, y)."),
    f("camera_follow", 0, false, Camera, "Center the camera on this sprite."),
    // --- 3D engine & render modes ---
    f("set_pos3d", 3, false, ThreeD, "Set 3D position (x, y, z)."),
    f("move3d", 3, false, ThreeD, "Translate in 3D by (dx, dy, dz)."),
    f("x3d", 0, true, ThreeD, "Current 3D x position."),
    f("y3d", 0, true, ThreeD, "Current 3D y position."),
    f("z3d", 0, true, ThreeD, "Current 3D z position."),
    f("set_rot3d", 3, false, ThreeD, "Set 3D Euler rotation (rx, ry, rz) in degrees."),
    f("rotate3d", 3, false, ThreeD, "Rotate in 3D by (drx, dry, drz) degrees."),
    f("set_scale3d", 3, false, ThreeD, "Set 3D scale (sx, sy, sz)."),
    f("set_mesh", 1, false, ThreeD, "Set 3D mesh: \"cube\", \"sphere\", \"pyramid\", \"plane\", \"torus\", \"cylinder\", or imported Blender model name."),
    f("set_render_mode", 1, false, ThreeD, "Set 3D renderer mode: \"lit\", \"toon\", \"wireframe\", \"flat\", \"normal\", \"unlit\", \"points\"."),
    f("camera3d_pos", 3, false, ThreeD, "Set 3D camera eye position (x, y, z)."),
    f("camera3d_look", 3, false, ThreeD, "Set 3D camera look-at target (x, y, z)."),
    f("camera3d_fov", 1, false, ThreeD, "Set 3D camera vertical FOV in degrees."),
    f("light3d", 4, false, ThreeD, "Set 3D directional light position (x, y, z) and intensity."),
    // --- visual novel ---
    f("say", 2, false, Novel, "Show dialogue: speaker, text. Pair with `wait until dialog_done()`."),
    f("dialog_done", 0, true, Novel, "True once the player has advanced past the current dialogue."),
    f("choice", 1, false, Novel, "Show a list of choices."),
    f("choice_result", 0, true, Novel, "Index of the picked choice, or -1 while waiting."),
    f("show_portrait", 2, false, Novel, "Show character image: name, position (\"left\"/\"center\"/\"right\")."),
    f("hide_portrait", 1, false, Novel, "Hide a character image."),
    // --- AI interface ---
    f("ai_ask", 2, false, Ai, "Send async prompt to configured AI provider: system_prompt, user_prompt."),
    f("ai_done", 0, true, Ai, "True once the latest `ai_ask` response has arrived."),
    f("ai_result", 0, true, Ai, "Latest text reply returned by the AI provider."),
    f("ai_clear", 0, false, Ai, "Clear conversation memory / latest AI result."),
    // --- P2P multiplayer gallery & networking ---
    f("net_join", 1, false, Net, "Join or host a P2P lobby room by room ID."),
    f("net_leave", 0, false, Net, "Leave the current P2P lobby room."),
    f("net_send", 2, false, Net, "Broadcast a custom P2P message: channel, payload."),
    f("net_sync_pos", 0, false, Net, "Broadcast this entity's 2D/3D transform to P2P peers."),
    f("net_peer_count", 0, true, Net, "Number of remote peers currently in the P2P lobby."),
    f("net_my_id", 0, true, Net, "Local P2P peer ID."),
    f("net_chat", 1, false, Net, "Send a lobby chat message / floating speech bubble."),
    f("net_emote", 1, false, Net, "Broadcast a floating emote reaction (e.g. \"👏\", \"🔥\")."),
    f("net_last_msg", 0, true, Net, "Latest custom P2P payload received via `net_send`."),
    // --- scene ---
    f("load_scene", 1, false, Scene, "Switch to another scene (broadcasts \"scene:<name>\")."),
    f("save", 2, false, Scene, "Persist a value: key, value."),
    f("load", 1, true, Scene, "Load a persisted value, or empty string."),
    // --- debug ---
    f("print", 1, false, Debug, "Print to the console."),
];

pub fn find_api(name: &str) -> Option<(u16, &'static ApiFn)> {
    STD_API.iter().enumerate().find(|(_, a)| a.name == name).map(|(i, a)| (i as u16, a))
}

/// VM-implemented functions. Ids are indices.
#[derive(Debug, Clone, Copy)]
pub struct Builtin {
    pub name: &'static str,
    pub arity: u8,
    pub doc: &'static str,
}

const fn b(name: &'static str, arity: u8, doc: &'static str) -> Builtin {
    Builtin { name, arity, doc }
}

pub const BUILTINS: &[Builtin] = &[
    b("abs", 1, "Absolute value."),
    b("sqrt", 1, "Square root."),
    b("sin", 1, "Sine (degrees)."),
    b("cos", 1, "Cosine (degrees)."),
    b("tan", 1, "Tangent (degrees)."),
    b("atan2", 2, "atan2(y, x) in degrees."),
    b("floor", 1, "Round down."),
    b("ceil", 1, "Round up."),
    b("round", 1, "Round to nearest."),
    b("min", 2, "Smaller of two."),
    b("max", 2, "Larger of two."),
    b("pow", 2, "a to the power b."),
    b("clamp", 3, "Clamp v into [lo, hi]."),
    b("random", 2, "Random in [a, b]; integer if both are integers."),
    b("time", 0, "Seconds since the game started."),
    b("dt", 0, "Seconds since the last frame."),
    b("str", 1, "Convert to text."),
    b("num", 1, "Convert to number."),
    b("len", 1, "Length of a list or text."),
    b("get", 2, "get(list, i) — 0-based; empty if out of range."),
    b("put", 3, "put(list, i, v) — replace item i."),
    b("push", 2, "push(list, v) — append."),
    b("pop", 1, "Remove and return the last item."),
    b("insert", 3, "insert(list, i, v)."),
    b("remove", 2, "remove(list, i) — returns the removed item."),
    b("contains", 2, "Is v in the list (or substring of text)?"),
    b("index_of", 2, "Index of v in the list, or -1."),
    b("join", 2, "Join two texts (or join list items with a separator)."),
    b("substr", 3, "substr(text, start, length)."),
    b("split", 2, "split(text, separator) -> list."),
    b("copy", 1, "Shallow copy of a list."),
    b("clone", 0, "Create a clone of this sprite; returns its id."),
    b("delete_clone", 0, "Delete this clone (no-op on the original)."),
    b("my_id", 0, "This instance's id."),
    b("is_clone", 0, "Is this instance a clone?"),
    b("stop_all", 0, "Stop every script."),
];

pub fn find_builtin(name: &str) -> Option<(u16, &'static Builtin)> {
    BUILTINS.iter().enumerate().find(|(_, a)| a.name == name).map(|(i, a)| (i as u16, a))
}

/// Builtin ids the VM matches on. Kept in sync with [`BUILTINS`] by a test.
pub mod bi {
    pub const ABS: u16 = 0;
    pub const SQRT: u16 = 1;
    pub const SIN: u16 = 2;
    pub const COS: u16 = 3;
    pub const TAN: u16 = 4;
    pub const ATAN2: u16 = 5;
    pub const FLOOR: u16 = 6;
    pub const CEIL: u16 = 7;
    pub const ROUND: u16 = 8;
    pub const MIN: u16 = 9;
    pub const MAX: u16 = 10;
    pub const POW: u16 = 11;
    pub const CLAMP: u16 = 12;
    pub const RANDOM: u16 = 13;
    pub const TIME: u16 = 14;
    pub const DT: u16 = 15;
    pub const STR: u16 = 16;
    pub const NUM: u16 = 17;
    pub const LEN: u16 = 18;
    pub const GET: u16 = 19;
    pub const PUT: u16 = 20;
    pub const PUSH: u16 = 21;
    pub const POP: u16 = 22;
    pub const INSERT: u16 = 23;
    pub const REMOVE: u16 = 24;
    pub const CONTAINS: u16 = 25;
    pub const INDEX_OF: u16 = 26;
    pub const JOIN: u16 = 27;
    pub const SUBSTR: u16 = 28;
    pub const SPLIT: u16 = 29;
    pub const COPY: u16 = 30;
    pub const CLONE: u16 = 31;
    pub const DELETE_CLONE: u16 = 32;
    pub const MY_ID: u16 = 33;
    pub const IS_CLONE: u16 = 34;
    pub const STOP_ALL: u16 = 35;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_ids_match_table() {
        let ids = [
            ("abs", bi::ABS), ("sqrt", bi::SQRT), ("sin", bi::SIN), ("cos", bi::COS),
            ("tan", bi::TAN), ("atan2", bi::ATAN2), ("floor", bi::FLOOR), ("ceil", bi::CEIL),
            ("round", bi::ROUND), ("min", bi::MIN), ("max", bi::MAX), ("pow", bi::POW),
            ("clamp", bi::CLAMP), ("random", bi::RANDOM), ("time", bi::TIME), ("dt", bi::DT),
            ("str", bi::STR), ("num", bi::NUM), ("len", bi::LEN), ("get", bi::GET),
            ("put", bi::PUT), ("push", bi::PUSH), ("pop", bi::POP), ("insert", bi::INSERT),
            ("remove", bi::REMOVE), ("contains", bi::CONTAINS), ("index_of", bi::INDEX_OF),
            ("join", bi::JOIN), ("substr", bi::SUBSTR), ("split", bi::SPLIT), ("copy", bi::COPY),
            ("clone", bi::CLONE), ("delete_clone", bi::DELETE_CLONE), ("my_id", bi::MY_ID),
            ("is_clone", bi::IS_CLONE), ("stop_all", bi::STOP_ALL),
        ];
        assert_eq!(ids.len(), BUILTINS.len());
        for (name, id) in ids {
            assert_eq!(find_builtin(name).unwrap().0, id, "{name}");
        }
    }

    #[test]
    fn no_name_collisions() {
        for a in STD_API {
            assert!(find_builtin(a.name).is_none(), "{} is both builtin and api", a.name);
        }
    }
}
