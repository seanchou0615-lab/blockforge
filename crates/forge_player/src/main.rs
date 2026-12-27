//! BlockForge 2D / Visual-Novel desktop player (`winit` + `wgpu`).
//!
//! Optimization design:
//! * Single GPU draw call per frame (`draw(0..6, 0..instances)`).
//! * CPU instance scratch buffer is preallocated and reused every frame with
//!   zero per-frame heap allocations in steady state.
//! * GPU instance buffer grows by powers of two only when capacity is exceeded.
//! * Fixed-timestep simulation accumulator (60 Hz) decoupled from display refresh.

mod font;

use bytemuck::{Pod, Zeroable};
use forge_lang::build;
use forge_world::{Game, Shape};
use std::env;
use std::fs;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuInstance {
    pub pos_size: [f32; 4],
    pub color: [f32; 4],
    pub angle_shape: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    cam_half: [f32; 4],
}

/// Pack the current [`Game`] state + optional HUD into `out` without reallocating.
pub fn pack_scene(game: &Game, fps: f32, show_hud: bool, out: &mut Vec<GpuInstance>) {
    out.clear();
    let w = &game.world;

    // 1. Entities sorted by layer
    for (_, e) in w.draw_order() {
        let color = [
            e.color[0] as f32 / 255.0,
            e.color[1] as f32 / 255.0,
            e.color[2] as f32 / 255.0,
            e.alpha,
        ];
        out.push(GpuInstance {
            pos_size: [e.x, e.y, e.w, e.h],
            color,
            angle_shape: [
                e.angle.to_radians(),
                if e.shape == Shape::Circle { 1.0 } else { 0.0 },
            ],
        });
        if let Some(txt) = &e.text {
            let px = 2.2;
            let text_w = txt.chars().count() as f32 * px * 6.0;
            font::push_text(
                txt,
                e.x - text_w * 0.5,
                e.y + e.h * 0.5 + 18.0,
                px,
                [0.95, 0.96, 0.98, 1.0],
                |x, y, qw, qh, col| {
                    out.push(GpuInstance {
                        pos_size: [x, y, qw, qh],
                        color: col,
                        angle_shape: [0.0, 0.0],
                    });
                },
            );
        }
    }

    let (cx, cy) = w.camera;
    let hw = w.width * 0.5;
    let hh = w.height * 0.5;

    // 2. Visual Novel portraits (placeholder stylized cards if no texture loaded yet)
    for (name, pos) in &w.novel.portraits {
        let px_x = match pos.as_str() {
            "left" => cx - hw * 0.5,
            "right" => cx + hw * 0.5,
            _ => cx,
        };
        out.push(GpuInstance {
            pos_size: [px_x, cy + 20.0, 180.0, 260.0],
            color: [0.28, 0.34, 0.52, 0.92],
            angle_shape: [0.0, 0.0],
        });
        font::push_text(
            name,
            px_x - (name.chars().count() as f32 * 6.0),
            cy + 28.0,
            2.0,
            [1.0, 1.0, 1.0, 1.0],
            |x, y, qw, qh, col| {
                out.push(GpuInstance {
                    pos_size: [x, y, qw, qh],
                    color: col,
                    angle_shape: [0.0, 0.0],
                });
            },
        );
    }

    // 3. Visual Novel dialogue box
    if let Some(d) = &w.novel.dialog {
        let box_w = w.width - 60.0;
        let box_h = 130.0;
        let box_y = cy - hh + 85.0;
        out.push(GpuInstance {
            pos_size: [cx, box_y, box_w, box_h],
            color: [0.07, 0.08, 0.12, 0.92],
            angle_shape: [0.0, 0.0],
        });
        let header = if d.speaker.is_empty() {
            d.text.clone()
        } else {
            format!("[{}]\n{}", d.speaker, d.text)
        };
        font::push_text(
            &header,
            cx - box_w * 0.5 + 20.0,
            box_y + box_h * 0.5 - 18.0,
            2.4,
            [0.95, 0.95, 1.0, 1.0],
            |x, y, qw, qh, col| {
                out.push(GpuInstance {
                    pos_size: [x, y, qw, qh],
                    color: col,
                    angle_shape: [0.0, 0.0],
                });
            },
        );
    }

    // 4. Visual Novel choices
    if let Some(choices) = &w.novel.choices {
        for (i, label) in choices.iter().enumerate() {
            let by = cy + 60.0 - i as f32 * 52.0;
            out.push(GpuInstance {
                pos_size: [cx, by, 420.0, 40.0],
                color: [0.16, 0.24, 0.38, 0.95],
                angle_shape: [0.0, 0.0],
            });
            let line = format!("{}: {}", i + 1, label);
            font::push_text(
                &line,
                cx - 190.0,
                by + 8.0,
                2.2,
                [1.0, 0.96, 0.84, 1.0],
                |x, y, qw, qh, col| {
                    out.push(GpuInstance {
                        pos_size: [x, y, qw, qh],
                        color: col,
                        angle_shape: [0.0, 0.0],
                    });
                },
            );
        }
    }

    // 5. Optional F3 performance HUD
    if show_hud {
        let st = game.vm.stats();
        let hud = format!(
            "FPS {:.0}  INST {}  THR {}  QUADS {}",
            fps,
            st.instances,
            st.threads,
            out.len()
        );
        font::push_text(
            &hud,
            cx - hw + 14.0,
            cy + hh - 12.0,
            2.0,
            [0.45, 0.95, 0.60, 0.9],
            |x, y, qw, qh, col| {
                out.push(GpuInstance {
                    pos_size: [x, y, qw, qh],
                    color: col,
                    angle_shape: [0.0, 0.0],
                });
            },
        );
    }
}

struct Renderer {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    inst_buf: wgpu::Buffer,
    inst_cap: usize,
}

impl Renderer {
    async fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("create_surface failed: {e}"))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or("no compatible GPU adapter found")?;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default(), None)
            .await
            .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forge_2d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let globals_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("globals_buf"),
            contents: bytemuck::bytes_of(&Globals {
                cam_half: [0.0, 0.0, 480.0, 270.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forge_2d_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let inst_attrs = wgpu::vertex_attr_array![
            0 => Float32x4,
            1 => Float32x4,
            2 => Float32x2,
        ];

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forge_2d_pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GpuInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &inst_attrs,
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let inst_cap = 4096;
        let inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instance_buf"),
            size: (inst_cap * std::mem::size_of::<GpuInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            globals_buf,
            globals_bg,
            inst_buf,
            inst_cap,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width > 0 && size.height > 0 {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn render(&mut self, game: &Game, instances: &[GpuInstance]) {
        if instances.len() > self.inst_cap {
            self.inst_cap = instances.len().next_power_of_two();
            self.inst_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instance_buf"),
                size: (self.inst_cap * std::mem::size_of::<GpuInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }

        let w = &game.world;
        let globals = Globals {
            cam_half: [w.camera.0, w.camera.1, w.width * 0.5, w.height * 0.5],
        };
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));
        if !instances.is_empty() {
            self.queue
                .write_buffer(&self.inst_buf, 0, bytemuck::cast_slice(instances));
        }

        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bg = w.background;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg[0] as f64 / 255.0,
                            g: bg[1] as f64 / 255.0,
                            b: bg[2] as f64 / 255.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !instances.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.globals_bg, &[]);
                pass.set_vertex_buffer(0, self.inst_buf.slice(..));
                pass.draw(0..6, 0..instances.len() as u32);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
    }
}

struct App {
    title: String,
    game: Game,
    renderer: Option<Renderer>,
    scratch: Vec<GpuInstance>,
    last_tick: Instant,
    accum: f64,
    fps_ema: f32,
    show_hud: bool,
    cursor_px: (f32, f32),
}

impl App {
    fn screen_to_world(&self, px: f32, py: f32) -> (f32, f32) {
        let Some(r) = &self.renderer else {
            return (0.0, 0.0);
        };
        let sw = r.config.width.max(1) as f32;
        let sh = r.config.height.max(1) as f32;
        let nx = (px / sw) * 2.0 - 1.0;
        let ny = 1.0 - (py / sh) * 2.0;
        let w = &self.game.world;
        (
            w.camera.0 + nx * w.width * 0.5,
            w.camera.1 + ny * w.height * 0.5,
        )
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.renderer.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(PhysicalSize::new(960, 540));
        match event_loop.create_window(attrs) {
            Ok(win) => {
                let win = Arc::new(win);
                match pollster::block_on(Renderer::new(win)) {
                    Ok(r) => {
                        self.last_tick = Instant::now();
                        self.renderer = Some(r);
                    }
                    Err(e) => {
                        eprintln!("Failed to initialize GPU renderer: {e}");
                        event_loop.exit();
                    }
                }
            }
            Err(e) => {
                eprintln!("Failed to open window: {e}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_px = (position.x as f32, position.y as f32);
                let (wx, wy) = self.screen_to_world(self.cursor_px.0, self.cursor_px.1);
                self.game.world.input.mouse_x = wx;
                self.game.world.input.mouse_y = wy;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (wx, wy) = self.screen_to_world(self.cursor_px.0, self.cursor_px.1);
                if state == ElementState::Pressed {
                    // Check Visual Novel choice buttons first
                    if let Some(choices) = &self.game.world.novel.choices {
                        let (cx, cy) = self.game.world.camera;
                        for i in 0..choices.len() {
                            let by = cy + 60.0 - i as f32 * 52.0;
                            if (wx - cx).abs() <= 210.0 && (wy - by).abs() <= 20.0 {
                                self.game.world.pick_choice(i);
                                return;
                            }
                        }
                    }
                    self.game.click(wx, wy);
                } else {
                    self.game.release();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        if code == KeyCode::Escape {
                            event_loop.exit();
                            return;
                        }
                        if code == KeyCode::F3 {
                            self.show_hud = !self.show_hud;
                            return;
                        }
                        // Number keys 1..=9 can pick VN choices directly
                        if let Some(idx) = choice_digit(code) {
                            if self.game.world.pick_choice(idx) {
                                return;
                            }
                        }
                    }
                    if let Some(name) = key_name(code) {
                        if event.state == ElementState::Pressed {
                            self.game.key_down(name);
                        } else {
                            self.game.key_up(name);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let elapsed = (now - self.last_tick).as_secs_f64().min(0.1);
                self.last_tick = now;
                if elapsed > 0.0 {
                    let inst_fps = (1.0 / elapsed) as f32;
                    self.fps_ema = self.fps_ema * 0.9 + inst_fps * 0.1;
                }

                const STEP: f64 = 1.0 / 60.0;
                self.accum += elapsed;
                while self.accum >= STEP {
                    self.game.frame(STEP);
                    self.accum -= STEP;
                }

                pack_scene(&self.game, self.fps_ema, self.show_hud, &mut self.scratch);
                if let Some(r) = &mut self.renderer {
                    r.render(&self.game, &self.scratch);
                    r.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn choice_digit(code: KeyCode) -> Option<usize> {
    Some(match code {
        KeyCode::Digit1 => 0,
        KeyCode::Digit2 => 1,
        KeyCode::Digit3 => 2,
        KeyCode::Digit4 => 3,
        KeyCode::Digit5 => 4,
        KeyCode::Digit6 => 5,
        KeyCode::Digit7 => 6,
        KeyCode::Digit8 => 7,
        KeyCode::Digit9 => 8,
        _ => return None,
    })
}

fn key_name(code: KeyCode) -> Option<&'static str> {
    Some(match code {
        KeyCode::ArrowLeft => "left",
        KeyCode::ArrowRight => "right",
        KeyCode::ArrowUp => "up",
        KeyCode::ArrowDown => "down",
        KeyCode::Space => "space",
        KeyCode::Enter => "enter",
        KeyCode::ShiftLeft | KeyCode::ShiftRight => "shift",
        KeyCode::KeyA => "a",
        KeyCode::KeyB => "b",
        KeyCode::KeyC => "c",
        KeyCode::KeyD => "d",
        KeyCode::KeyE => "e",
        KeyCode::KeyF => "f",
        KeyCode::KeyG => "g",
        KeyCode::KeyH => "h",
        KeyCode::KeyI => "i",
        KeyCode::KeyJ => "j",
        KeyCode::KeyK => "k",
        KeyCode::KeyL => "l",
        KeyCode::KeyM => "m",
        KeyCode::KeyN => "n",
        KeyCode::KeyO => "o",
        KeyCode::KeyP => "p",
        KeyCode::KeyQ => "q",
        KeyCode::KeyR => "r",
        KeyCode::KeyS => "s",
        KeyCode::KeyT => "t",
        KeyCode::KeyU => "u",
        KeyCode::KeyV => "v",
        KeyCode::KeyW => "w",
        KeyCode::KeyX => "x",
        KeyCode::KeyY => "y",
        KeyCode::KeyZ => "z",
        KeyCode::Digit0 => "0",
        KeyCode::Digit1 => "1",
        KeyCode::Digit2 => "2",
        KeyCode::Digit3 => "3",
        KeyCode::Digit4 => "4",
        KeyCode::Digit5 => "5",
        KeyCode::Digit6 => "6",
        KeyCode::Digit7 => "7",
        KeyCode::Digit8 => "8",
        KeyCode::Digit9 => "9",
        _ => return None,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut path = "examples/breakout.bf".to_string();
    let mut headless_frames: Option<usize> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--headless-frames" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse().ok()) else {
                    eprintln!("--headless-frames requires an integer");
                    return ExitCode::from(2);
                };
                headless_frames = Some(v);
            }
            "-h" | "--help" => {
                eprintln!("Usage: forge_player [project.bf|project.bfproj] [--headless-frames N]");
                return ExitCode::SUCCESS;
            }
            p => path = p.to_string(),
        }
        i += 1;
    }

    let src = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("failed to read `{path}`: {e}");
            return ExitCode::FAILURE;
        }
    };
    let prog = match build(&src) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let mut game = Game::new(&prog);
    let mut scratch = Vec::with_capacity(4096);

    if let Some(frames) = headless_frames {
        for _ in 0..frames {
            game.frame(1.0 / 60.0);
            pack_scene(&game, 60.0, true, &mut scratch);
        }
        let ptr_before = scratch.as_ptr();
        let cap_before = scratch.capacity();
        game.frame(1.0 / 60.0);
        pack_scene(&game, 60.0, true, &mut scratch);
        println!(
            "[forge_player] headless ok: {} frames, {} instanced quads packed, steady_alloc_reuse={}",
            frames + 1,
            scratch.len(),
            scratch.as_ptr() == ptr_before && scratch.capacity() == cap_before
        );
        return ExitCode::SUCCESS;
    }

    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("failed to create window event loop (no display server?): {e}");
            return ExitCode::FAILURE;
        }
    };
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = App {
        title: format!("BlockForge — {path}"),
        game,
        renderer: None,
        scratch,
        last_tick: Instant::now(),
        accum: 0.0,
        fps_ema: 60.0,
        show_hud: true,
        cursor_px: (0.0, 0.0),
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("event loop error: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
