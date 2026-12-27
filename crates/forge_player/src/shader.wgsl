struct Globals {
    // xy = camera center, zw = half logical screen size (width/2, height/2)
    cam_half: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

struct InstanceIn {
    @location(0) pos_size: vec4<f32>,   // x, y, w, h in world units
    @location(1) color: vec4<f32>,      // r, g, b, a (linear/srgb 0..1)
    @location(2) angle_shape: vec2<f32> // angle_rad, shape (0 = rect, 1 = circle)
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) shape: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceIn) -> VsOut {
    // Two triangles forming a unit quad [-0.5, 0.5]^2
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5,  0.5),
    );
    let local = corners[vid];
    let scaled = local * inst.pos_size.zw;
    let c = cos(inst.angle_shape.x);
    let s = sin(inst.angle_shape.x);
    let rotated = vec2<f32>(scaled.x * c - scaled.y * s, scaled.x * s + scaled.y * c);
    let world = inst.pos_size.xy + rotated;
    let ndc = (world - globals.cam_half.xy) / globals.cam_half.zw;

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc.x, ndc.y, 0.0, 1.0);
    out.uv = local * 2.0; // [-1, 1]
    out.color = inst.color;
    out.shape = inst.angle_shape.y;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if in.shape > 0.5 {
        let d = length(in.uv);
        let aa = fwidth(d);
        let alpha = 1.0 - smoothstep(1.0 - aa, 1.0 + aa, d);
        if alpha <= 0.001 {
            discard;
        }
        return vec4<f32>(in.color.rgb, in.color.a * alpha);
    }
    return in.color;
}
