mod simulation;

use glow::HasContext;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, Version};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::{SurfaceAttributesBuilder, WindowSurface};
use glutin_winit::DisplayBuilder;
use imgui_winit_support::WinitPlatform;
use raw_window_handle::HasWindowHandle;
use simulation::*;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes};

struct SharedState {
    pixels: Vec<u8>,
    tex_size: u32,
    lim: i64,
    dirty: bool,
    dirty_full: bool,
    dirty_min_x: u32,
    dirty_min_y: u32,
    dirty_max_x: u32,
    dirty_max_y: u32,
    positions: Vec<(i64, i64)>,
}

struct SimConfig {
    num_players: usize,
    movements: Vec<(i64, i64)>,
    colors: Vec<(u8, u8, u8)>,
}

struct SimControl {
    shared: Arc<Mutex<SharedState>>,
    running: Arc<AtomicBool>,
    reset: Arc<AtomicBool>,
    turn_count: Arc<AtomicU64>,
    target_tps: Arc<AtomicU32>,
    config: Arc<Mutex<SimConfig>>,
}

const DEFAULT_COLORS: &[(u8, u8, u8)] = &[
    (0x00, 0x00, 0x00),
    (0xff, 0x00, 0x00),
    (0x00, 0xff, 0x00),
    (0x00, 0x00, 0xff),
    (0xff, 0xff, 0x00),
    (0xff, 0x00, 0xff),
    (0x00, 0xff, 0xff),
];

fn default_color(i: usize) -> [f32; 3] {
    let (r, g, b) = DEFAULT_COLORS[i % DEFAULT_COLORS.len()];
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

fn next_power_of_2(n: u32) -> u32 {
    if n == 0 {
        return 1;
    }
    n.next_power_of_two()
}

fn spawn_sim_thread(ctrl: &SimControl) {
    let shared = Arc::clone(&ctrl.shared);
    let running = Arc::clone(&ctrl.running);
    let reset_flag = Arc::clone(&ctrl.reset);
    let turn_count = Arc::clone(&ctrl.turn_count);
    let target_tps = Arc::clone(&ctrl.target_tps);
    let config = Arc::clone(&ctrl.config);

    thread::spawn(move || {
        let mut board: Option<Board> = None;
        let mut players: Vec<Player> = Vec::new();
        let mut color_map: HashMap<u64, (u8, u8, u8)> = HashMap::new();
        let mut prev_tex_size: u32 = 0;
        let mut new_pieces: Vec<(i64, u64)> = Vec::new();

        loop {
            if reset_flag.load(Ordering::Acquire) || board.is_none() {
                reset_flag.store(false, Ordering::Relaxed);
                turn_count.store(0, Ordering::Relaxed);

                let cfg = config.lock().unwrap();
                let num_players = cfg.num_players;
                let movements = cfg.movements.clone();
                let player_colors = cfg.colors.clone();
                drop(cfg);

                board = Some(Board::new());
                players = (0..num_players)
                    .map(|i| Player {
                        movement: knight_style_movement(&[movements[i]]),
                        player_id: 1u64 << i,
                        position: 0,
                    })
                    .collect();

                color_map.clear();
                color_map.insert(0, (255, 255, 255));
                for (i, &c) in player_colors.iter().enumerate() {
                    color_map.insert(1u64 << i, c);
                }

                prev_tex_size = 64;

                let mut s = shared.lock().unwrap();
                s.lim = 0;
                s.tex_size = 64;
                s.pixels = vec![255; (64 * 64 * 3) as usize];
                s.dirty = true;
                s.dirty_full = true;
                s.positions = Vec::new();
            }

            if !running.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(10));
                continue;
            }

            let tps = target_tps.load(Ordering::Relaxed).max(1) as f64;
            let batch_size = (tps / 60.0).ceil().max(1.0) as usize;
            let b = board.as_mut().unwrap();

            new_pieces.clear();
            let tick_start = Instant::now();
            for _ in 0..batch_size {
                if reset_flag.load(Ordering::Relaxed) {
                    break;
                }
                for player in &mut players {
                    place_next_piece(player, b);
                    new_pieces.push((player.position, player.player_id));
                }
                turn_count.fetch_add(1, Ordering::Relaxed);
            }

            let lim = b.lim + 1;
            let board_size = (2 * lim + 1) as u32;
            let tex_size = next_power_of_2(board_size);

            let mut s = shared.lock().unwrap();
            let needs_full_redraw = tex_size != prev_tex_size;
            if needs_full_redraw {
                s.tex_size = tex_size;
                s.pixels = vec![255; (tex_size * tex_size * 3) as usize];
                prev_tex_size = tex_size;
            }
            s.lim = lim;

            let center = (tex_size / 2) as i64;
            if needs_full_redraw {
                for (idx, &player_id) in b.pieces.iter().enumerate() {
                    if player_id == 0 {
                        continue;
                    }
                    let (x, y) = index_to_coord(idx as i64);
                    let px = (x + center) as u32;
                    let py = (center - y) as u32;
                    if px < tex_size && py < tex_size {
                        let (r, g, bb) = color_map[&player_id];
                        let offset = ((py * tex_size + px) * 3) as usize;
                        s.pixels[offset] = r;
                        s.pixels[offset + 1] = g;
                        s.pixels[offset + 2] = bb;
                    }
                }
                s.dirty_full = true;
            } else if !new_pieces.is_empty() {
                let mut min_x = u32::MAX;
                let mut min_y = u32::MAX;
                let mut max_x = 0u32;
                let mut max_y = 0u32;
                for &(pos, player_id) in &new_pieces {
                    let (x, y) = index_to_coord(pos);
                    let px = (x + center) as u32;
                    let py = (center - y) as u32;
                    if px < tex_size && py < tex_size {
                        let (r, g, bb) = color_map[&player_id];
                        let offset = ((py * tex_size + px) * 3) as usize;
                        s.pixels[offset] = r;
                        s.pixels[offset + 1] = g;
                        s.pixels[offset + 2] = bb;
                        min_x = min_x.min(px);
                        min_y = min_y.min(py);
                        max_x = max_x.max(px);
                        max_y = max_y.max(py);
                    }
                }
                s.dirty_full = false;
                s.dirty_min_x = min_x;
                s.dirty_min_y = min_y;
                s.dirty_max_x = max_x;
                s.dirty_max_y = max_y;
            }
            s.positions = players.iter().map(|p| index_to_coord(p.position)).collect();
            s.dirty = true;
            drop(s);

            let target_dur = Duration::from_secs_f64(batch_size as f64 / tps);
            let elapsed = tick_start.elapsed();
            if elapsed < target_dur {
                thread::sleep(target_dur - elapsed);
            }
        }
    });
}

const VERTEX_SHADER: &str = r#"
#version 330 core
layout (location = 0) in vec2 aPos;
layout (location = 1) in vec2 aTexCoord;
uniform mat4 uTransform;
out vec2 TexCoord;
void main() {
    gl_Position = uTransform * vec4(aPos, 0.0, 1.0);
    TexCoord = aTexCoord;
}
"#;

const FRAGMENT_SHADER: &str = r#"
#version 330 core
in vec2 TexCoord;
out vec4 FragColor;
uniform sampler2D uTexture;
void main() {
    FragColor = texture(uTexture, TexCoord);
}
"#;

fn bytemuck_cast_slice<T: Copy>(data: &[T]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            data.as_ptr() as *const u8,
            data.len() * std::mem::size_of::<T>(),
        )
    }
}

fn screen_to_uv(mouse_x: f32, mouse_y: f32, w: f32, h: f32, zoom: f32, offset: [f32; 2]) -> (f32, f32) {
    let aspect = w / h;
    let sx = zoom / aspect.max(1.0);
    let sy = zoom * aspect.min(1.0);
    let ndc_x = 2.0 * mouse_x / w - 1.0;
    let ndc_y = 1.0 - 2.0 * mouse_y / h;
    let quad_x = (ndc_x - offset[0] * zoom) / sx;
    let quad_y = (ndc_y - offset[1] * zoom) / sy;
    ((quad_x + 1.0) / 2.0, (1.0 - quad_y) / 2.0)
}

// Returns the board cell (integer coords) under the given screen position.
// Works by flooring in texel space first, then converting to board coords,
// so the Y-axis flip doesn't break rounding.
fn screen_to_board(mouse_x: f32, mouse_y: f32, w: f32, h: f32, zoom: f32, offset: [f32; 2], tex_size: u32) -> (i64, i64) {
    let (uv_x, uv_y) = screen_to_uv(mouse_x, mouse_y, w, h, zoom, offset);
    let texel_x = (uv_x * tex_size as f32).floor() as i64;
    let texel_y = (uv_y * tex_size as f32).floor() as i64;
    let center = (tex_size / 2) as i64;
    (texel_x - center, center - texel_y)
}

// Returns continuous board coordinates for range queries (ruler bounds).
fn screen_to_board_f(mouse_x: f32, mouse_y: f32, w: f32, h: f32, zoom: f32, offset: [f32; 2], tex_size: u32) -> (f32, f32) {
    let (uv_x, uv_y) = screen_to_uv(mouse_x, mouse_y, w, h, zoom, offset);
    let center = tex_size as f32 / 2.0;
    (uv_x * tex_size as f32 - center, center - uv_y * tex_size as f32)
}

// Maps a board cell to the screen position of its pixel center.
// px = board_x + center, py = center - board_y (matching the sim thread).
// Pixel center is at texel + 0.5.
fn board_to_screen(board_x: i64, board_y: i64, w: f32, h: f32, zoom: f32, offset: [f32; 2], tex_size: u32) -> (f32, f32) {
    let aspect = w / h;
    let sx = zoom / aspect.max(1.0);
    let sy = zoom * aspect.min(1.0);
    let center = (tex_size / 2) as i64;
    let uv_x = (board_x + center) as f32 + 0.5;
    let uv_y = (center - board_y) as f32 + 0.5;
    let quad_x = 2.0 * uv_x / tex_size as f32 - 1.0;
    let quad_y = 1.0 - 2.0 * uv_y / tex_size as f32;
    let ndc_x = quad_x * sx + offset[0] * zoom;
    let ndc_y = quad_y * sy + offset[1] * zoom;
    ((ndc_x + 1.0) / 2.0 * w, (1.0 - ndc_y) / 2.0 * h)
}

struct App {
    surface: Option<glutin::surface::Surface<WindowSurface>>,
    gl_context: Option<glutin::context::PossiblyCurrentContext>,
    window: Option<Window>,
    imgui: imgui::Context,
    platform: Option<WinitPlatform>,
    renderer: Option<imgui_glow_renderer::AutoRenderer>,
    texture: Option<glow::Texture>,
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    transform_loc: Option<glow::UniformLocation>,
    ctrl: SimControl,
    zoom: f32,
    offset: [f32; 2],
    dragging: bool,
    did_drag: bool,
    last_mouse: [f32; 2],
    current_tex_size: u32,
    ui_num_players: i32,
    ui_moves: Vec<[i32; 2]>,
    ui_colors: Vec<[f32; 3]>,
    following: Option<usize>,
    ui_steps_power: i32,
    sim_started: bool,
    warning_accepted: bool,
    last_frame_time: Instant,
    fps: f32,
    initialized: bool,
}

impl App {
    fn new() -> Self {
        let shared = Arc::new(Mutex::new(SharedState {
            pixels: vec![255; 64 * 64 * 3],
            tex_size: 64,
            lim: 0,
            dirty: true,
            dirty_full: true,
            dirty_min_x: 0,
            dirty_min_y: 0,
            dirty_max_x: 63,
            dirty_max_y: 63,
            positions: Vec::new(),
        }));

        let ctrl = SimControl {
            shared,
            running: Arc::new(AtomicBool::new(false)),
            reset: Arc::new(AtomicBool::new(true)),
            turn_count: Arc::new(AtomicU64::new(0)),
            target_tps: Arc::new(AtomicU32::new(10)),
            config: Arc::new(Mutex::new(SimConfig {
                num_players: 2,
                movements: vec![(1, 2); 2],
                colors: (0..2).map(|i| DEFAULT_COLORS[i % DEFAULT_COLORS.len()]).collect(),
            })),
        };

        let mut imgui = imgui::Context::create();
        imgui.set_ini_filename(None);

        App {
            surface: None,
            gl_context: None,
            window: None,
            imgui,
            platform: None,
            renderer: None,
            texture: None,
            program: None,
            vao: None,
            transform_loc: None,
            ctrl,
            zoom: 1.0,
            offset: [0.0, 0.0],
            dragging: false,
            did_drag: false,
            last_mouse: [0.0, 0.0],
            current_tex_size: 0,
            ui_num_players: 2,
            ui_moves: vec![[1, 2]; 2],
            ui_colors: (0..2).map(default_color).collect(),
            following: None,
            ui_steps_power: 1,
            sim_started: false,
            warning_accepted: false,
            last_frame_time: Instant::now(),
            fps: 0.0,
            initialized: false,
        }
    }

    fn init_gl(&mut self) {
        let gl = self.renderer.as_ref().unwrap().gl_context().clone();

        unsafe {
            gl.clear_color(0.2, 0.2, 0.2, 1.0);

            let vs = gl.create_shader(glow::VERTEX_SHADER).unwrap();
            gl.shader_source(vs, VERTEX_SHADER);
            gl.compile_shader(vs);
            assert!(
                gl.get_shader_compile_status(vs),
                "VS: {}",
                gl.get_shader_info_log(vs)
            );

            let fs = gl.create_shader(glow::FRAGMENT_SHADER).unwrap();
            gl.shader_source(fs, FRAGMENT_SHADER);
            gl.compile_shader(fs);
            assert!(
                gl.get_shader_compile_status(fs),
                "FS: {}",
                gl.get_shader_info_log(fs)
            );

            let program = gl.create_program().unwrap();
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            assert!(
                gl.get_program_link_status(program),
                "Link: {}",
                gl.get_program_info_log(program)
            );
            gl.delete_shader(vs);
            gl.delete_shader(fs);

            self.transform_loc = gl.get_uniform_location(program, "uTransform");
            self.program = Some(program);

            #[rustfmt::skip]
            let vertices: [f32; 16] = [
                -1.0, -1.0,  0.0, 1.0,
                 1.0, -1.0,  1.0, 1.0,
                 1.0,  1.0,  1.0, 0.0,
                -1.0,  1.0,  0.0, 0.0,
            ];
            let indices: [u32; 6] = [0, 1, 2, 2, 3, 0];

            let vao = gl.create_vertex_array().unwrap();
            gl.bind_vertex_array(Some(vao));

            let vbo = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck_cast_slice(&vertices),
                glow::STATIC_DRAW,
            );

            let ebo = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck_cast_slice(&indices),
                glow::STATIC_DRAW,
            );

            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);

            gl.bind_vertex_array(None);
            self.vao = Some(vao);

            let texture = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            self.texture = Some(texture);
        }
    }

    fn render(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame_time).as_secs_f32();
        self.last_frame_time = now;
        self.fps = self.fps * 0.95 + (1.0 / dt) * 0.05;

        let window = self.window.as_ref().unwrap();
        let surface = self.surface.as_ref().unwrap();
        let gl_context = self.gl_context.as_ref().unwrap();
        let gl = self.renderer.as_ref().unwrap().gl_context().clone();

        let size = window.inner_size();

        unsafe {
            gl.viewport(0, 0, size.width as i32, size.height as i32);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }

        // Upload texture if dirty
        {
            let mut s = self.ctrl.shared.lock().unwrap();
            if s.dirty {
                let tex_size = s.tex_size;
                unsafe {
                    gl.bind_texture(glow::TEXTURE_2D, self.texture);
                    if tex_size != self.current_tex_size {
                        if self.current_tex_size > 0 {
                            let ratio = tex_size as f32 / self.current_tex_size as f32;
                            self.zoom *= ratio;
                            self.offset[0] /= ratio;
                            self.offset[1] /= ratio;
                        }
                        gl.tex_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            glow::RGB as i32,
                            tex_size as i32,
                            tex_size as i32,
                            0,
                            glow::RGB,
                            glow::UNSIGNED_BYTE,
                            Some(&s.pixels),
                        );
                        self.current_tex_size = tex_size;
                    } else if s.dirty_full {
                        gl.tex_sub_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            0,
                            0,
                            tex_size as i32,
                            tex_size as i32,
                            glow::RGB,
                            glow::UNSIGNED_BYTE,
                            glow::PixelUnpackData::Slice(&s.pixels),
                        );
                    } else if s.dirty_min_x <= s.dirty_max_x {
                        let w = s.dirty_max_x - s.dirty_min_x + 1;
                        let h = s.dirty_max_y - s.dirty_min_y + 1;
                        let start = ((s.dirty_min_y * tex_size + s.dirty_min_x) * 3) as usize;
                        gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, tex_size as i32);
                        gl.tex_sub_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            s.dirty_min_x as i32,
                            s.dirty_min_y as i32,
                            w as i32,
                            h as i32,
                            glow::RGB,
                            glow::UNSIGNED_BYTE,
                            glow::PixelUnpackData::Slice(&s.pixels[start..]),
                        );
                        gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
                    }
                }
                s.dirty = false;
            }
        }

        // Draw board quad
        let w = size.width as f32;
        let h = size.height as f32;
        let aspect = w / h;
        let sx = self.zoom / aspect.max(1.0);
        let sy = self.zoom * aspect.min(1.0);

        // Camera follow
        if let Some(i) = self.following {
            let s = self.ctrl.shared.lock().unwrap();
            if i < s.positions.len() && self.current_tex_size > 0 {
                let (bx, by) = s.positions[i];
                let ts = self.current_tex_size as f32;
                let center = (self.current_tex_size / 2) as f32;
                let quad_x = 2.0 * (bx as f32 + center + 0.5) / ts - 1.0;
                let quad_y = 1.0 - 2.0 * (center - by as f32 + 0.5) / ts;
                self.offset[0] = -quad_x * sx / self.zoom;
                self.offset[1] = -quad_y * sy / self.zoom;
            }
        }

        #[rustfmt::skip]
        let transform: [f32; 16] = [
            sx,   0.0,  0.0, 0.0,
            0.0,  sy,   0.0, 0.0,
            0.0,  0.0,  1.0, 0.0,
            self.offset[0] * self.zoom, self.offset[1] * self.zoom, 0.0, 1.0,
        ];

        unsafe {
            gl.use_program(self.program);
            gl.uniform_matrix_4_f32_slice(self.transform_loc.as_ref(), false, &transform);
            gl.bind_texture(glow::TEXTURE_2D, self.texture);
            gl.bind_vertex_array(self.vao);
            gl.draw_elements(glow::TRIANGLES, 6, glow::UNSIGNED_INT, 0);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }

        // imgui
        let platform = self.platform.as_mut().unwrap();
        platform.prepare_frame(self.imgui.io_mut(), window).unwrap();
        let ui = self.imgui.new_frame();

        if self.did_drag && !ui.io().want_capture_mouse {
            self.following = None;
        }
        self.did_drag = false;

        if !self.warning_accepted {
            let display_size = ui.io().display_size;
            let win_size = [420.0f32, 180.0];
            ui.window("Warning")
                .size(win_size, imgui::Condition::Always)
                .position(
                    [(display_size[0] - win_size[0]) / 2.0, (display_size[1] - win_size[1]) / 2.0],
                    imgui::Condition::Always,
                )
                .no_decoration()
                .movable(false)
                .build(|| {
                    ui.text("Photosensitivity Warning");
                    ui.separator();
                    ui.text_wrapped(
                        "This application displays rapidly changing patterns and \
                         flashing colors that may cause discomfort or trigger \
                         seizures in people with photosensitive epilepsy.",
                    );
                    ui.spacing();
                    ui.text_wrapped(
                        "Viewer discretion is advised. If you experience any \
                         discomfort, close the application immediately.",
                    );
                    ui.spacing();
                    let button_width = 120.0;
                    ui.set_cursor_pos([(win_size[0] - button_width) / 2.0, ui.cursor_pos()[1]]);
                    if ui.button_with_size("I Understand", [button_width, 30.0]) {
                        self.warning_accepted = true;
                    }
                });

            let draw_data = self.imgui.render();
            let renderer = self.renderer.as_mut().unwrap();
            renderer.render(draw_data).unwrap();
            surface.swap_buffers(gl_context).unwrap();
            return;
        }

        let turn_count = self.ctrl.turn_count.load(Ordering::Relaxed);
        let is_running = self.ctrl.running.load(Ordering::Relaxed);

        ui.window("Controls")
            .size([400.0, 400.0], imgui::Condition::FirstUseEver)
            .build(|| {
                if ui.small_button("Support me on Ko-fi!") {
                    let _ = open::that("https://ko-fi.com/jonahsussman");
                }
                ui.separator();
                if self.sim_started {
                    if is_running {
                        if ui.button("Pause") {
                            self.ctrl.running.store(false, Ordering::Relaxed);
                        }
                    } else if ui.button("Play") {
                        self.ctrl.running.store(true, Ordering::Relaxed);
                    }
                } else if ui.button("Start") {
                    let mut cfg = self.ctrl.config.lock().unwrap();
                    cfg.num_players = self.ui_num_players as usize;
                    cfg.movements = self.ui_moves.iter().map(|m| (m[0] as i64, m[1] as i64)).collect();
                    cfg.colors = self.ui_colors.iter()
                        .map(|c| ((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8))
                        .collect();
                    drop(cfg);
                    self.ctrl.reset.store(true, Ordering::Release);
                    self.ctrl.running.store(true, Ordering::Relaxed);
                    self.sim_started = true;
                }

                ui.same_line();
                if ui.button("Reset") {
                    self.ctrl.running.store(false, Ordering::Relaxed);
                    self.ctrl.reset.store(true, Ordering::Release);
                    self.sim_started = false;
                }

                ui.text(format!("Zoom: {:.3}  FPS: {:.3}", self.zoom, self.fps));
                if ui.button("Reset Camera") {
                    self.zoom = 1.0;
                    self.offset = [0.0, 0.0];
                    self.following = None;
                }

                ui.separator();
                ui.text(format!("Turn: {}", turn_count));

                ui.slider_config("Speed (10^n)", 0, 6).build(&mut self.ui_steps_power);
                let tps = 10u32.pow(self.ui_steps_power as u32);
                self.ctrl.target_tps.store(tps, Ordering::Relaxed);
                if self.ui_steps_power >= 6 {
                    ui.text("Turns/sec: unlimited");
                } else {
                    ui.text(format!("Turns/sec: {}", tps));
                }

                ui.separator();
                ui.text("Parameters:");
                {
                    let _disabled = ui.begin_disabled(self.sim_started);
                    ui.input_int("Players", &mut self.ui_num_players).build();
                    self.ui_num_players = self.ui_num_players.clamp(1, 16);
                    ui.text_wrapped("X and Y define the knight-style move shape (e.g. 1,2 = chess knight, 2,2 = alfil/elephant).");
                }
                let n = self.ui_num_players as usize;
                self.ui_moves.resize(n, [1, 2]);
                while self.ui_colors.len() < n {
                    self.ui_colors.push(default_color(self.ui_colors.len()));
                }
                self.ui_colors.truncate(n);
                let positions = self.ctrl.shared.lock().unwrap().positions.clone();
                for i in 0..n {
                    let id = ui.push_id_usize(i);
                    {
                        let _dis = ui.begin_disabled(self.sim_started);
                        ui.color_edit3_config("##color", &mut self.ui_colors[i])
                            .flags(imgui::ColorEditFlags::NO_INPUTS | imgui::ColorEditFlags::NO_LABEL)
                            .build();
                        ui.same_line();
                        ui.text(format!("P{}", i + 1));
                        ui.same_line();
                        ui.set_next_item_width(100.0);
                        ui.input_int("##x", &mut self.ui_moves[i][0]).build();
                        ui.same_line();
                        ui.set_next_item_width(100.0);
                        ui.input_int("##y", &mut self.ui_moves[i][1]).build();
                    }
                    ui.same_line();
                    let is_following = self.following == Some(i);
                    let clicked = if is_following {
                        let active = ui.style_color(imgui::StyleColor::ButtonActive);
                        let _c1 = ui.push_style_color(imgui::StyleColor::Button, active);
                        let _c2 = ui.push_style_color(imgui::StyleColor::ButtonHovered, active);
                        ui.button("Follow")
                    } else {
                        ui.button("Follow")
                    };
                    if clicked {
                        if is_following {
                            self.following = None;
                        } else {
                            self.following = Some(i);
                        }
                    }
                    if i < positions.len() {
                        let (px, py) = positions[i];
                        ui.same_line();
                        ui.text(format!("({}, {})", px, py));
                    }
                    drop(id);
                }
            });

        // Tooltip
        let tex_size = self.current_tex_size;
        let zoom = self.zoom;
        let pan_offset = self.offset;
        let mouse = self.last_mouse;
        if !ui.io().want_capture_mouse && tex_size > 0 {
            let (bxi, byi) = screen_to_board(mouse[0], mouse[1], w, h, zoom, pan_offset, tex_size);

            let center = (tex_size / 2) as i64;
            let px = (bxi + center) as u32;
            let py = (center - byi) as u32;

            let mut owner = String::from("Empty");
            let mut swatch_color = [1.0f32, 1.0, 1.0];

            if px < tex_size && py < tex_size {
                let s = self.ctrl.shared.lock().unwrap();
                let pix_off = ((py * tex_size + px) * 3) as usize;
                if pix_off + 2 < s.pixels.len() {
                    let r = s.pixels[pix_off] as f32 / 255.0;
                    let g = s.pixels[pix_off + 1] as f32 / 255.0;
                    let b = s.pixels[pix_off + 2] as f32 / 255.0;
                    swatch_color = [r, g, b];

                    if !(r > 0.99 && g > 0.99 && b > 0.99) {
                        let pr = s.pixels[pix_off];
                        let pg = s.pixels[pix_off + 1];
                        let pb = s.pixels[pix_off + 2];
                        for (i, c) in self.ui_colors.iter().enumerate() {
                            let cr = (c[0] * 255.0) as u8;
                            let cg = (c[1] * 255.0) as u8;
                            let cb = (c[2] * 255.0) as u8;
                            if pr == cr && pg == cg && pb == cb {
                                owner = format!("Player {}", i + 1);
                                break;
                            }
                        }
                        if owner == "Empty" {
                            owner = String::from("Occupied");
                        }
                    }
                }
            }

            ui.tooltip(|| {
                ui.text(format!("({}, {})", bxi, byi));
                ui.color_button_config("##swatch", [swatch_color[0], swatch_color[1], swatch_color[2], 1.0])
                    .size([14.0, 14.0])
                    .build();
                ui.same_line();
                ui.text(&owner);
            });
        }

        // Rulers
        let ruler_top = 20.0f32;
        let ruler_left = 40.0f32;
        if tex_size > 0 {
            let draw_list = ui.get_foreground_draw_list();
            let ruler_bg: u32 = 0xCC333333;
            let ruler_fg: u32 = 0xFFCCCCCC;

            draw_list.add_rect_filled_multicolor(
                [0.0, 0.0], [w, ruler_top],
                ruler_bg, ruler_bg, ruler_bg, ruler_bg,
            );
            draw_list.add_rect_filled_multicolor(
                [0.0, ruler_top], [ruler_left, h],
                ruler_bg, ruler_bg, ruler_bg, ruler_bg,
            );

            let pixels_per_unit = sx * w / (2.0 * tex_size as f32);
            let tick_candidates = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000];
            let tick_spacing = *tick_candidates
                .iter()
                .find(|&&s| s as f32 * pixels_per_unit >= 50.0)
                .unwrap_or(&10000);

            // Horizontal ruler (X axis)
            let (board_left, _) = screen_to_board_f(0.0, 0.0, w, h, zoom, pan_offset, tex_size);
            let (board_right, _) = screen_to_board_f(w, 0.0, w, h, zoom, pan_offset, tex_size);
            let start_x = ((board_left / tick_spacing as f32).floor() as i64) * tick_spacing as i64;
            let end_x = ((board_right / tick_spacing as f32).ceil() as i64) * tick_spacing as i64;
            let mut bx = start_x;
            while bx <= end_x {
                let (screen_x, _) = board_to_screen(bx, 0, w, h, zoom, pan_offset, tex_size);
                if screen_x >= ruler_left && screen_x <= w {
                    draw_list.add_line([screen_x, 0.0], [screen_x, ruler_top], ruler_fg).build();
                    draw_list.add_text([screen_x + 2.0, 2.0], ruler_fg, format!("{}", bx));
                }
                bx += tick_spacing as i64;
            }

            // Vertical ruler (Y axis)
            let (_, board_top) = screen_to_board_f(0.0, 0.0, w, h, zoom, pan_offset, tex_size);
            let (_, board_bottom) = screen_to_board_f(0.0, h, w, h, zoom, pan_offset, tex_size);
            let start_y = ((board_bottom / tick_spacing as f32).floor() as i64) * tick_spacing as i64;
            let end_y = ((board_top / tick_spacing as f32).ceil() as i64) * tick_spacing as i64;
            let mut by = start_y;
            while by <= end_y {
                let (_, screen_y) = board_to_screen(0, by, w, h, zoom, pan_offset, tex_size);
                if screen_y >= ruler_top && screen_y <= h {
                    draw_list.add_line([0.0, screen_y], [ruler_left, screen_y], ruler_fg).build();
                    draw_list.add_text([2.0, screen_y + 2.0], ruler_fg, format!("{}", by));
                }
                by += tick_spacing as i64;
            }
        }

        let draw_data = self.imgui.render();
        let renderer = self.renderer.as_mut().unwrap();
        renderer.render(draw_data).unwrap();

        surface.swap_buffers(gl_context).unwrap();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.initialized {
            return;
        }

        let window_attrs = WindowAttributes::default()
            .with_title("Red & Black Knights")
            .with_inner_size(LogicalSize::new(1024, 768));

        let template = ConfigTemplateBuilder::new().with_alpha_size(8);
        let display_builder = DisplayBuilder::new().with_window_attributes(Some(window_attrs));

        let (window, gl_config) = display_builder
            .build(event_loop, template, |configs| {
                configs
                    .reduce(|accum, config| {
                        if config.num_samples() > accum.num_samples() {
                            config
                        } else {
                            accum
                        }
                    })
                    .unwrap()
            })
            .unwrap();

        let window = window.unwrap();
        let raw_window_handle = window.window_handle().unwrap().as_raw();

        let context_attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(Some(raw_window_handle));

        let gl_display = gl_config.display();

        let gl_context = unsafe {
            gl_display
                .create_context(&gl_config, &context_attributes)
                .unwrap()
        };

        let size = window.inner_size();
        let surface_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            raw_window_handle,
            NonZeroU32::new(size.width.max(1)).unwrap(),
            NonZeroU32::new(size.height.max(1)).unwrap(),
        );

        let surface = unsafe {
            gl_display
                .create_window_surface(&gl_config, &surface_attrs)
                .unwrap()
        };

        let gl_context = gl_context.make_current(&surface).unwrap();

        let gl = unsafe {
            glow::Context::from_loader_function_cstr(|s| gl_display.get_proc_address(s))
        };

        let mut platform = WinitPlatform::new(&mut self.imgui);
        platform.attach_window(
            self.imgui.io_mut(),
            &window,
            imgui_winit_support::HiDpiMode::Default,
        );

        let renderer =
            imgui_glow_renderer::AutoRenderer::new(gl, &mut self.imgui).unwrap();

        self.surface = Some(surface);
        self.gl_context = Some(gl_context);
        self.platform = Some(platform);
        self.renderer = Some(renderer);

        self.init_gl();
        spawn_sim_thread(&self.ctrl);

        self.window = Some(window);
        self.initialized = true;
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let window = self.window.as_ref().unwrap();
        let platform = self.platform.as_mut().unwrap();

        platform.handle_event::<()>(
            self.imgui.io_mut(),
            window,
            &winit::event::Event::WindowEvent {
                window_id: window.id(),
                event: event.clone(),
            },
        );

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    let surface = self.surface.as_ref().unwrap();
                    let gl_context = self.gl_context.as_ref().unwrap();
                    surface.resize(
                        gl_context,
                        NonZeroU32::new(size.width).unwrap(),
                        NonZeroU32::new(size.height).unwrap(),
                    );
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    if state == ElementState::Pressed {
                        if !self.imgui.io().want_capture_mouse {
                            self.dragging = true;
                        }
                    } else {
                        self.dragging = false;
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32;
                let y = position.y as f32;
                if self.dragging {
                    let dx = x - self.last_mouse[0];
                    let dy = y - self.last_mouse[1];
                    if dx != 0.0 || dy != 0.0 {
                        self.did_drag = true;
                    }
                    if self.following.is_none() {
                        let size = window.inner_size();
                        self.offset[0] += 2.0 * dx / (size.width as f32 * self.zoom);
                        self.offset[1] -= 2.0 * dy / (size.height as f32 * self.zoom);
                    }
                }
                self.last_mouse = [x, y];
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if !self.imgui.io().want_capture_mouse {
                    let scroll = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(pos) => pos.y as f32 / 100.0,
                    };
                    let size = window.inner_size();
                    let ndc_x = 2.0 * self.last_mouse[0] / size.width as f32 - 1.0;
                    let ndc_y = 1.0 - 2.0 * self.last_mouse[1] / size.height as f32;

                    let old_zoom = self.zoom;
                    self.zoom *= 1.1f32.powf(scroll);
                    self.zoom = self.zoom.clamp(0.001, 1000.0);

                    self.offset[0] += ndc_x * (1.0 / self.zoom - 1.0 / old_zoom);
                    self.offset[1] += ndc_y * (1.0 / self.zoom - 1.0 / old_zoom);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
}
