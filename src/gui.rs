mod simulation;

use eframe::egui;
use simulation::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

struct SharedState {
    pixels: Vec<u8>,
    tex_size: u32,
    lim: i64,
    dirty: bool,
    positions: Vec<(i64, i64)>,
}

struct SimConfig {
    num_players: usize,
    movements: Vec<Vec<(TermOp, MoveTerm)>>,
    colors: Vec<(u8, u8, u8)>,
    ignored_threats: Vec<u64>,
}

#[derive(Clone)]
struct SimControl {
    shared: Arc<Mutex<SharedState>>,
    running: Arc<AtomicBool>,
    reset: Arc<AtomicBool>,
    step_once: Arc<AtomicBool>,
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

struct SimState {
    board: Option<Board>,
    players: Vec<Player>,
    color_map: HashMap<u64, (u8, u8, u8)>,
    prev_tex_size: u32,
    new_pieces: Vec<(i64, u64)>,
}

impl SimState {
    fn new() -> Self {
        SimState {
            board: None,
            players: Vec::new(),
            color_map: HashMap::new(),
            prev_tex_size: 0,
            new_pieces: Vec::new(),
        }
    }

    fn check_reset(&mut self, ctrl: &SimControl) {
        if ctrl.reset.load(Ordering::Acquire) || self.board.is_none() {
            ctrl.reset.store(false, Ordering::Relaxed);
            ctrl.turn_count.store(0, Ordering::Relaxed);

            let cfg = ctrl.config.lock().unwrap();
            let num_players = cfg.num_players;
            let movements = cfg.movements.clone();
            let player_colors = cfg.colors.clone();
            let ignored_threats = cfg.ignored_threats.clone();
            drop(cfg);

            self.board = Some(Board::new());
            self.players = (0..num_players)
                .map(|i| Player {
                    movement: compound_movement(&movements[i]),
                    player_id: 1u64 << i,
                    ignored_threats: ignored_threats.get(i).copied().unwrap_or(1u64 << i),
                    position: 0,
                })
                .collect();

            self.color_map.clear();
            self.color_map.insert(0, (255, 255, 255));
            for (i, &c) in player_colors.iter().enumerate() {
                self.color_map.insert(1u64 << i, c);
            }

            self.prev_tex_size = 64;

            let mut s = ctrl.shared.lock().unwrap();
            s.lim = 0;
            s.tex_size = 64;
            s.pixels = vec![255; (64 * 64 * 3) as usize];
            s.dirty = true;
            s.positions = Vec::new();
        }
    }

    fn tick_batch(&mut self, ctrl: &SimControl) {
        let tps = ctrl.target_tps.load(Ordering::Relaxed).max(1) as f64;
        let batch_size = (tps / 60.0).ceil().max(1.0).min(10000.0) as usize;
        let b = self.board.as_mut().unwrap();

        self.new_pieces.clear();
        for _ in 0..batch_size {
            if ctrl.reset.load(Ordering::Relaxed) {
                break;
            }
            for player in &mut self.players {
                place_next_piece(player, b);
                self.new_pieces.push((player.position, player.player_id));
            }
            ctrl.turn_count.fetch_add(1, Ordering::Relaxed);
        }

        let lim = b.lim + 1;
        let board_size = (2 * lim + 1) as u32;
        let tex_size = next_power_of_2(board_size);

        let mut s = ctrl.shared.lock().unwrap();
        let needs_full_redraw = tex_size != self.prev_tex_size;
        if needs_full_redraw {
            s.tex_size = tex_size;
            s.pixels = vec![255; (tex_size * tex_size * 3) as usize];
            self.prev_tex_size = tex_size;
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
                    let (r, g, bb) = self.color_map[&player_id];
                    let offset = ((py * tex_size + px) * 3) as usize;
                    s.pixels[offset] = r;
                    s.pixels[offset + 1] = g;
                    s.pixels[offset + 2] = bb;
                }
            }
        } else {
            for &(pos, player_id) in &self.new_pieces {
                let (x, y) = index_to_coord(pos);
                let px = (x + center) as u32;
                let py = (center - y) as u32;
                if px < tex_size && py < tex_size {
                    let (r, g, bb) = self.color_map[&player_id];
                    let offset = ((py * tex_size + px) * 3) as usize;
                    s.pixels[offset] = r;
                    s.pixels[offset + 1] = g;
                    s.pixels[offset + 2] = bb;
                }
            }
        }
        s.positions = self.players.iter().map(|p| index_to_coord(p.position)).collect();
        s.dirty = true;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_sim_thread(ctrl: &SimControl) {
    let ctrl = ctrl.clone();

    thread::spawn(move || {
        let mut sim = SimState::new();

        loop {
            sim.check_reset(&ctrl);

            let stepping = ctrl.step_once.load(Ordering::Relaxed);
            if !ctrl.running.load(Ordering::Relaxed) && !stepping {
                thread::sleep(Duration::from_millis(10));
                continue;
            }

            let tps = ctrl.target_tps.load(Ordering::Relaxed).max(1) as f64;
            let batch_size = (tps / 60.0).ceil().max(1.0) as usize;

            let tick_start = Instant::now();
            sim.tick_batch(&ctrl);

            if stepping {
                ctrl.step_once.store(false, Ordering::Relaxed);
            }

            let target_dur = Duration::from_secs_f64(batch_size as f64 / tps);
            let elapsed = tick_start.elapsed();
            if elapsed < target_dur {
                thread::sleep(target_dur - elapsed);
            }
        }
    });
}

fn encode_board_png(ctrl: &SimControl) -> Option<Vec<u8>> {
    let s = ctrl.shared.lock().unwrap();
    let tex_size = s.tex_size;
    let lim = s.lim;
    if tex_size == 0 || lim == 0 {
        return None;
    }
    let board_size = (2 * lim + 1) as u32;
    let center = (tex_size / 2) as u32;
    let x0 = center.saturating_sub(lim as u32);
    let y0 = center.saturating_sub(lim as u32);

    let mut cropped = Vec::with_capacity((board_size * board_size * 3) as usize);
    for y in y0..y0 + board_size {
        for x in x0..x0 + board_size {
            let off = ((y * tex_size + x) * 3) as usize;
            cropped.push(s.pixels[off]);
            cropped.push(s.pixels[off + 1]);
            cropped.push(s.pixels[off + 2]);
        }
    }
    drop(s);

    let img = image::RgbImage::from_raw(board_size, board_size, cropped)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

#[cfg(not(target_arch = "wasm32"))]
fn save_board_image(ctrl: &SimControl) {
    let Some(png_data) = encode_board_png(ctrl) else { return };
    let path = rfd::FileDialog::new()
        .set_file_name("board.png")
        .add_filter("PNG Image", &["png"])
        .save_file();
    if let Some(path) = path {
        let _ = std::fs::write(path, png_data);
    }
}

#[cfg(target_arch = "wasm32")]
fn save_board_image(ctrl: &SimControl) {
    let Some(png_data) = encode_board_png(ctrl) else { return };
    let array = js_sys::Uint8Array::from(png_data.as_slice());
    let parts = js_sys::Array::new();
    parts.push(&array.buffer());
    let mut opts = web_sys::BlobPropertyBag::new();
    opts.type_("image/png");
    let blob = web_sys::Blob::new_with_buffer_source_sequence_and_options(&parts, &opts).unwrap();
    let url = web_sys::Url::create_object_url_with_blob(&blob).unwrap();
    let document = web_sys::window().unwrap().document().unwrap();
    let a = document.create_element("a").unwrap();
    a.set_attribute("href", &url).unwrap();
    a.set_attribute("download", "board.png").unwrap();
    let a: web_sys::HtmlAnchorElement = a.unchecked_into();
    a.click();
    web_sys::Url::revoke_object_url(&url).unwrap();
}

struct App {
    ctrl: SimControl,
    #[cfg(target_arch = "wasm32")]
    sim_state: SimState,
    #[cfg(target_arch = "wasm32")]
    turn_accumulator: f64,
    sim_thread_started: bool,
    texture: Option<egui::TextureHandle>,
    current_tex_size: u32,
    zoom: f32,
    offset: egui::Vec2,
    did_drag: bool,
    ui_num_players: i32,
    ui_move_texts: Vec<String>,
    ui_move_zoom: Vec<f32>,
    ui_colors: Vec<[f32; 3]>,
    ui_ignored_threats: Vec<Vec<bool>>,
    following: Option<usize>,
    ui_steps_power: i32,
    sim_started: bool,
    warning_accepted: bool,
    reset_confirm: bool,
    show_help: bool,
    fps: f32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(30, 30, 30);
        visuals.window_fill = egui::Color32::from_rgb(40, 40, 40);
        visuals.extreme_bg_color = egui::Color32::from_rgb(20, 20, 20);
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(50, 50, 50);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 220, 220));
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(60, 60, 65);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(200, 200, 200));
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(80, 80, 90);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5, egui::Color32::WHITE);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(100, 100, 110);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(2.0, egui::Color32::WHITE);
        visuals.selection.bg_fill = egui::Color32::from_rgb(50, 90, 160);
        visuals.override_text_color = Some(egui::Color32::from_rgb(230, 230, 230));
        cc.egui_ctx.set_visuals(visuals);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.interaction.tooltip_delay = 0.0;
        cc.egui_ctx.set_style(style);
        cc.egui_ctx.set_pixels_per_point(1.2);
        let shared = Arc::new(Mutex::new(SharedState {
            pixels: vec![255; 64 * 64 * 3],
            tex_size: 64,
            lim: 0,
            dirty: true,
            positions: Vec::new(),
        }));

        let ctrl = SimControl {
            shared,
            running: Arc::new(AtomicBool::new(false)),
            reset: Arc::new(AtomicBool::new(true)),
            step_once: Arc::new(AtomicBool::new(false)),
            turn_count: Arc::new(AtomicU64::new(0)),
            target_tps: Arc::new(AtomicU32::new(10)),
            config: Arc::new(Mutex::new(SimConfig {
                num_players: 2,
                movements: vec![vec![(TermOp::Compose, MoveTerm::KnightStyle(1, 2))]; 2],
                colors: (0..2).map(|i| DEFAULT_COLORS[i % DEFAULT_COLORS.len()]).collect(),
                ignored_threats: (0..2).map(|i| 1u64 << i).collect(),
            })),
        };

        App {
            ctrl,
            #[cfg(target_arch = "wasm32")]
            sim_state: SimState::new(),
            #[cfg(target_arch = "wasm32")]
            turn_accumulator: 0.0,
            sim_thread_started: false,
            texture: None,
            current_tex_size: 0,
            zoom: 1.0,
            offset: egui::Vec2::ZERO,
            did_drag: false,
            ui_num_players: 2,
            ui_move_texts: vec!["1,2".to_string(); 2],
            ui_move_zoom: vec![8.0; 2],
            ui_colors: (0..2).map(default_color).collect(),
            ui_ignored_threats: (0..2).map(|i| (0..2).map(|j| i == j).collect()).collect(),
            following: None,
            ui_steps_power: 2,
            sim_started: false,
            warning_accepted: false,
            reset_confirm: false,
            show_help: false,
            fps: 0.0,
        }
    }

    fn board_rect(&self, panel_rect: egui::Rect) -> egui::Rect {
        let w = panel_rect.width();
        let h = panel_rect.height();
        let size = w.min(h) * self.zoom;
        let center = panel_rect.center() + self.offset * self.zoom;
        egui::Rect::from_center_size(center, egui::vec2(size, size))
    }

    fn screen_to_board(&self, screen_pos: egui::Pos2, panel_rect: egui::Rect, tex_size: u32) -> (i64, i64) {
        let board_rect = self.board_rect(panel_rect);
        let rel_x = (screen_pos.x - board_rect.left()) / board_rect.width();
        let rel_y = (screen_pos.y - board_rect.top()) / board_rect.height();
        let texel_x = (rel_x * tex_size as f32).floor() as i64;
        let texel_y = (rel_y * tex_size as f32).floor() as i64;
        let center = (tex_size / 2) as i64;
        (texel_x.wrapping_sub(center), center.wrapping_sub(texel_y))
    }

    fn screen_to_board_f(&self, screen_pos: egui::Pos2, panel_rect: egui::Rect, tex_size: u32) -> (f32, f32) {
        let board_rect = self.board_rect(panel_rect);
        let rel_x = (screen_pos.x - board_rect.left()) / board_rect.width();
        let rel_y = (screen_pos.y - board_rect.top()) / board_rect.height();
        let center = tex_size as f32 / 2.0;
        (rel_x * tex_size as f32 - center, center - rel_y * tex_size as f32)
    }

    fn board_to_screen(&self, board_x: i64, board_y: i64, panel_rect: egui::Rect, tex_size: u32) -> egui::Pos2 {
        let board_rect = self.board_rect(panel_rect);
        let center = (tex_size / 2) as f32;
        let rel_x = (board_x as f32 + center + 0.5) / tex_size as f32;
        let rel_y = (center - board_y as f32 + 0.5) / tex_size as f32;
        egui::pos2(
            board_rect.left() + rel_x * board_rect.width(),
            board_rect.top() + rel_y * board_rect.height(),
        )
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();

        #[cfg(not(target_arch = "wasm32"))]
        if !self.sim_thread_started {
            spawn_sim_thread(&self.ctrl);
            self.sim_thread_started = true;
        }

        let dt = ctx.input(|i| i.stable_dt);

        #[cfg(target_arch = "wasm32")]
        {
            self.sim_state.check_reset(&self.ctrl);
            let stepping = self.ctrl.step_once.load(Ordering::Relaxed);
            if stepping {
                self.sim_state.tick_batch(&self.ctrl);
                self.ctrl.step_once.store(false, Ordering::Relaxed);
            } else if self.ctrl.running.load(Ordering::Relaxed) {
                let tps = self.ctrl.target_tps.load(Ordering::Relaxed).max(1) as f64;
                if tps as u32 == u32::MAX {
                    self.sim_state.tick_batch(&self.ctrl);
                } else {
                    self.turn_accumulator += dt as f64 * tps;
                    self.turn_accumulator = self.turn_accumulator.min(tps.max(1.0));
                    let mut ticks = 0u32;
                    while self.turn_accumulator >= 1.0 && ticks < 100 {
                        self.sim_state.tick_batch(&self.ctrl);
                        self.turn_accumulator -= 1.0;
                        ticks += 1;
                        if self.ctrl.reset.load(Ordering::Relaxed) {
                            self.turn_accumulator = 0.0;
                            break;
                        }
                    }
                }
            }
        }
        self.fps = self.fps * 0.95 + (1.0 / dt) * 0.05;

        // Upload texture if dirty
        {
            let mut s = self.ctrl.shared.lock().unwrap();
            if s.dirty {
                let tex_size = s.tex_size;
                if tex_size != self.current_tex_size && self.current_tex_size > 0 {
                    let ratio = tex_size as f32 / self.current_tex_size as f32;
                    self.zoom *= ratio;
                    self.offset /= ratio;
                }
                self.current_tex_size = tex_size;

                let image = egui::ColorImage::from_rgb(
                    [tex_size as usize, tex_size as usize],
                    &s.pixels,
                );
                match &mut self.texture {
                    Some(handle) => handle.set(image, egui::TextureOptions::NEAREST),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            "board",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                }
                s.dirty = false;
            }
        }

        // Epilepsy warning modal
        if !self.warning_accepted {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(egui::Color32::from_rgb(51, 51, 51)))
                .show(ctx, |_ui| {});

            egui::Window::new("Warning")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .fixed_size(egui::vec2(400.0, 0.0))
                .show(ctx, |ui| {
                    ui.heading("Photosensitivity Warning");
                    ui.separator();
                    ui.label(
                        "This application displays rapidly changing patterns and \
                         flashing colors that may cause discomfort or trigger \
                         seizures in people with photosensitive epilepsy.",
                    );
                    ui.add_space(4.0);
                    ui.label(
                        "Viewer discretion is advised. If you experience any \
                         discomfort, close the application immediately.",
                    );
                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        if ui.button("I Understand").clicked() {
                            self.warning_accepted = true;
                        }
                    });
                });
            return;
        }

        let turn_count = self.ctrl.turn_count.load(Ordering::Relaxed);
        let is_running = self.ctrl.running.load(Ordering::Relaxed);

        // Controls window
        let mut any_clicked = false;
        egui::Window::new("Controls")
            .default_size(egui::vec2(400.0, 400.0))
            .show(ctx, |ui| {
                let n = self.ui_num_players as usize;
                let all_valid = (0..n).all(|i| {
                    self.ui_move_texts.get(i).map(|t| parse_compound_move(t).is_ok()).unwrap_or(false)
                });

                // --- Playback ---
                ui.horizontal(|ui| {
                    if self.sim_started {
                        if is_running {
                            if ui.button("Pause").clicked() {
                                self.ctrl.running.store(false, Ordering::Relaxed);
                                any_clicked = true;
                            }
                        } else if ui.button("Play").clicked() {
                            self.ctrl.running.store(true, Ordering::Relaxed);
                            any_clicked = true;
                        }
                    } else {
                        if ui.add_enabled(all_valid, egui::Button::new("Start")).clicked() {
                            let mut cfg = self.ctrl.config.lock().unwrap();
                            cfg.num_players = n;
                            cfg.movements = self.ui_move_texts.iter()
                                .map(|t| parse_compound_move(t).unwrap_or_else(|_| vec![(TermOp::Compose, MoveTerm::KnightStyle(1, 2))]))
                                .collect();
                            cfg.colors = self.ui_colors.iter()
                                .map(|c| ((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8))
                                .collect();
                            cfg.ignored_threats = (0..n).map(|i| {
                                self.ui_ignored_threats.get(i).map_or(1u64 << i, |row| {
                                    row.iter().enumerate().filter(|&(_, &v)| v).fold(0u64, |acc, (j, _)| acc | (1u64 << j))
                                })
                            }).collect();
                            drop(cfg);
                            self.ctrl.reset.store(true, Ordering::Release);
                            self.ctrl.running.store(true, Ordering::Relaxed);
                            self.sim_started = true;
                            any_clicked = true;
                        }
                    }

                    if ui.add_enabled(self.sim_started || all_valid, egui::Button::new("Step")).clicked() {
                        if !self.sim_started {
                            let mut cfg = self.ctrl.config.lock().unwrap();
                            cfg.num_players = n;
                            cfg.movements = self.ui_move_texts.iter()
                                .map(|t| parse_compound_move(t).unwrap_or_else(|_| vec![(TermOp::Compose, MoveTerm::KnightStyle(1, 2))]))
                                .collect();
                            cfg.colors = self.ui_colors.iter()
                                .map(|c| ((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8))
                                .collect();
                            cfg.ignored_threats = (0..n).map(|i| {
                                self.ui_ignored_threats.get(i).map_or(1u64 << i, |row| {
                                    row.iter().enumerate().filter(|&(_, &v)| v).fold(0u64, |acc, (j, _)| acc | (1u64 << j))
                                })
                            }).collect();
                            drop(cfg);
                            self.ctrl.reset.store(true, Ordering::Release);
                            self.sim_started = true;
                        }
                        self.ctrl.step_once.store(true, Ordering::Relaxed);
                        any_clicked = true;
                    }

                    let reset_label = if self.reset_confirm { "Are you sure?" } else { "Reset" };
                    if ui.button(reset_label).clicked() {
                        if self.reset_confirm {
                            self.ctrl.running.store(false, Ordering::Relaxed);
                            self.ctrl.reset.store(true, Ordering::Release);
                            self.sim_started = false;
                            self.reset_confirm = false;
                        } else {
                            self.reset_confirm = true;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Help").clicked() {
                            self.show_help = !self.show_help;
                        }
                    });
                });

                // --- Turns & Speed ---
                ui.horizontal(|ui| {
                    ui.label(format!("Turn: {}", turn_count));
                });
                const TPS_STEPS: [u32; 12] = [1, 5, 10, 50, 100, 500, 1000, 5000, 10000, 50000, 100000, u32::MAX];
                let idx = (self.ui_steps_power as usize).min(TPS_STEPS.len() - 1);
                let tps = TPS_STEPS[idx];
                let tps_label = if tps == u32::MAX { "Turns/sec: unlimited".to_string() } else { format!("Turns/sec: {}", tps) };
                let max_label_width = ui.painter().layout_no_wrap("Turns/sec: unlimited".to_string(), egui::FontId::default(), egui::Color32::WHITE).size().x;
                ui.spacing_mut().slider_width = (ui.available_width() - ui.spacing().item_spacing.x - max_label_width).max(20.0);
                ui.add(egui::Slider::new(&mut self.ui_steps_power, 0..=11).text(tps_label).show_value(false));
                self.ctrl.target_tps.store(tps, Ordering::Relaxed);

                ui.separator();

                // --- Camera ---
                ui.label(format!("Zoom: {:.3}  FPS: {:.3}", self.zoom, self.fps));
                ui.horizontal(|ui| {
                    if ui.button("Reset Camera").clicked() {
                        self.zoom = 1.0;
                        self.offset = egui::Vec2::ZERO;
                        self.following = None;
                        any_clicked = true;
                    }
                    if ui.button("Save Image").clicked() {
                        save_board_image(&self.ctrl);
                        any_clicked = true;
                    }
                });

                ui.separator();

                ui.add_enabled_ui(!self.sim_started, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Players:");
                        if ui.button("-").clicked() && self.ui_num_players > 1 {
                            self.ui_num_players -= 1;
                        }
                        ui.label(format!("{}", self.ui_num_players));
                        if ui.button("+").clicked() && self.ui_num_players < 16 {
                            self.ui_num_players += 1;
                        }
                    });
                });
                self.ui_move_texts.resize(n, "1,2".to_string());
                self.ui_move_zoom.resize(n, 8.0);
                while self.ui_colors.len() < n {
                    self.ui_colors.push(default_color(self.ui_colors.len()));
                }
                self.ui_colors.truncate(n);
                while self.ui_ignored_threats.len() < n {
                    let i = self.ui_ignored_threats.len();
                    self.ui_ignored_threats.push((0..n).map(|j| i == j).collect());
                }
                self.ui_ignored_threats.truncate(n);
                for row in &mut self.ui_ignored_threats {
                    row.resize(n, false);
                }
                let positions = self.ctrl.shared.lock().unwrap().positions.clone();
                for i in 0..n {
                    ui.push_id(i, |ui| {
                        let parse_result = parse_compound_move(&self.ui_move_texts[i]);
                        let has_error = parse_result.is_err();

                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(!self.sim_started, |ui| {
                                ui.color_edit_button_rgb(&mut self.ui_colors[i]);
                                ui.label(format!("P{}", i + 1));
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.ui_move_texts[i])
                                        .desired_width(120.0)
                                );
                                let resp_rect = resp.rect;
                                resp.on_hover_text("Knight-style: dx,dy expands to 8 symmetric variants (e.g. \"1,2\").\nExact single square: @dx,dy (e.g. \"@3,1\", \"@-2,3\").\nCombine with + (union) or * (compose): \"1,2+@3,1\".");
                                if has_error {
                                    ui.painter().rect_stroke(
                                        resp_rect,
                                        2.0,
                                        egui::Stroke::new(2.0, egui::Color32::RED),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                            });

                            let is_following = self.following == Some(i);
                            let btn = if is_following {
                                egui::Button::new("Follow").fill(ui.visuals().selection.bg_fill)
                            } else {
                                egui::Button::new("Follow")
                            };
                            if ui.add(btn).clicked() {
                                if is_following {
                                    self.following = None;
                                } else {
                                    self.following = Some(i);
                                }
                                any_clicked = true;
                            }

                            if i < positions.len() {
                                let (px, py) = positions[i];
                                ui.label(format!("({}, {})", px, py));
                            }
                        });

                        if let Err(ref err) = parse_result {
                            ui.colored_label(egui::Color32::from_rgb(255, 100, 100), err);
                        }

                        // Attack pattern preview
                        let (movement, exact_squares) = match parse_result {
                            Ok(ref sub_moves) => compound_movement_with_exact(sub_moves),
                            Err(_) => (std::collections::HashSet::new(), std::collections::HashSet::new()),
                        };
                        let zoom = self.ui_move_zoom[i];
                        let preview_size = 120.0f32;
                        let (preview_rect, _preview_resp) = ui.allocate_exact_size(
                            egui::vec2(preview_size, preview_size),
                            egui::Sense::hover(),
                        );

                        let preview_hovered = ui.input(|inp| {
                            inp.pointer.hover_pos()
                                .map(|p| preview_rect.contains(p))
                                .unwrap_or(false)
                        });
                        if preview_hovered {
                            let scroll = ui.input(|inp| inp.raw_scroll_delta.y);
                            if scroll != 0.0 {
                                self.ui_move_zoom[i] = (zoom * 1.1f32.powf(scroll / 50.0)).clamp(2.0, 40.0);
                            }
                        }

                        let painter = ui.painter_at(preview_rect);
                        painter.rect_filled(preview_rect, 0.0, egui::Color32::from_rgb(30, 30, 30));
                        painter.rect_stroke(
                            preview_rect,
                            0.0,
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(70, 70, 70)),
                            egui::StrokeKind::Outside,
                        );

                        let center = preview_rect.center();
                        let grid_color = egui::Color32::from_rgb(55, 55, 55);
                        let half = preview_size / 2.0;
                        let start_gx = -(half / zoom).ceil() as i32;
                        let end_gx = (half / zoom).ceil() as i32;
                        for gx in start_gx..=end_gx {
                            let sx = center.x + gx as f32 * zoom;
                            painter.line_segment(
                                [egui::pos2(sx, preview_rect.top()), egui::pos2(sx, preview_rect.bottom())],
                                egui::Stroke::new(1.0, grid_color),
                            );
                        }
                        for gy in start_gx..=end_gx {
                            let sy = center.y + gy as f32 * zoom;
                            painter.line_segment(
                                [egui::pos2(preview_rect.left(), sy), egui::pos2(preview_rect.right(), sy)],
                                egui::Stroke::new(1.0, grid_color),
                            );
                        }

                        let player_color = {
                            let c = &self.ui_colors[i];
                            egui::Color32::from_rgb(
                                (c[0] * 255.0) as u8,
                                (c[1] * 255.0) as u8,
                                (c[2] * 255.0) as u8,
                            )
                        };
                        let dot_radius = (zoom * 0.35).clamp(1.5, 8.0);
                        for &(dx, dy) in &movement {
                            let sx = center.x + dx as f32 * zoom;
                            let sy = center.y - dy as f32 * zoom;
                            let dot_pos = egui::pos2(sx, sy);
                            if preview_rect.contains(dot_pos) {
                                painter.circle_filled(dot_pos, dot_radius, player_color);
                                if exact_squares.contains(&(dx, dy)) {
                                    painter.text(
                                        dot_pos,
                                        egui::Align2::CENTER_CENTER,
                                        "@",
                                        egui::FontId::proportional((zoom * 0.6).clamp(5.0, 14.0)),
                                        egui::Color32::WHITE,
                                    );
                                }
                            }
                        }
                        painter.circle_filled(center, dot_radius * 1.3, egui::Color32::WHITE);
                    });
                }

                egui::CollapsingHeader::new("Ignored threats").default_open(false).show(ui, |ui| {
                    ui.add_enabled_ui(!self.sim_started, |ui| {
                        if ui.small_button("Reset to defaults").clicked() {
                            for i in 0..n {
                                for j in 0..n {
                                    self.ui_ignored_threats[i][j] = i == j;
                                }
                            }
                        }
                        egui::Grid::new("threats_matrix").min_col_width(0.0).spacing(egui::vec2(6.0, 2.0)).show(ui, |ui| {
                            ui.label("");
                            for j in 0..n {
                                ui.label(format!("P{}", j + 1));
                            }
                            ui.end_row();
                            for i in 0..n {
                                ui.label(format!("P{} ignores", i + 1));
                                for j in 0..n {
                                    ui.checkbox(&mut self.ui_ignored_threats[i][j], "");
                                }
                                ui.end_row();
                            }
                        });
                    });
                });

                ui.separator();

                // --- Credits ---
                ui.label("Made with love by Jonah Sussman, 2026");
                if ui.small_button("Support me on Ko-fi!").clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab("https://ko-fi.com/jonahsussman"));
                }
                egui::CollapsingHeader::new("Credits").default_open(false).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label("Inspired by ");
                        if ui.small_button("Numberphile").clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab("https://www.youtube.com/watch?v=UiX4CFIiegM"));
                        }
                        ui.label(" (Brady Haran)");
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label("Feat. ");
                        if ui.small_button("Neil Sloane").clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab("https://oeis.org/"));
                        }
                        ui.label(" (OEIS)");
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label("Thanks to ");
                        if ui.small_button("Jonas Karlsson").clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab("https://jonka364.github.io/"));
                        }
                    });
                });
            });

        if any_clicked {
            self.reset_confirm = false;
        }

        // Help window
        egui::Window::new("Help")
            .open(&mut self.show_help)
            .resizable(true)
            .default_size(egui::vec2(400.0, 300.0))
            .show(ctx, |ui| {
                ui.heading("Red & Black Knights");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label("Inspired by ");
                    if ui.small_button("this Numberphile video").clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab("https://www.youtube.com/watch?v=UiX4CFIiegM"));
                    }
                    ui.label(". ");
                });
                ui.label("This simulator places non-attacking pieces on an infinite board using a spiral coordinate system. Each player takes turns placing a piece on the first available square (in spiral order) that isn't attacked by any non-ignored player.");
                ui.add_space(8.0);

                ui.heading("Controls");
                ui.label("Start/Pause/Play: Begin, pause, or resume the simulation.");
                ui.label("Step: Advance the simulation by one turn.");
                ui.label("Reset: Stop and clear the board (click twice to confirm).");
                ui.add_space(8.0);

                ui.heading("Players");
                ui.label("Each player has a color and a compound move formula.");
                ui.label("A single sub-move like '1,2' is a chess knight; '1,3' is a camel; '2,2' is an alfil. Each expands to all 8 symmetric variants.");
                ui.label("Use '+' to combine sub-moves: '0,1+1,1' is the union of orthogonal and diagonal steps (a king).");
                ui.label("Chain sub-moves with '*' for compound moves: '2,1*3,3' attacks all squares reachable by first a (2,1) then a (3,3) step (with 8-fold symmetry applied to each).");
                ui.label("Prefix a sub-move with '@' to specify an exact single square without symmetry expansion: '@3,1' attacks only the square 3 right and 1 up; '@-2,3' attacks only 2 left and 3 up. Contrast with '3,1' which expands to all 8 symmetric variants. '@' sub-moves can be combined with '+' and '*' like any other sub-move.");
                ui.label("Scroll the wheel over a player's preview grid to zoom in or out. Exact squares are marked with '@' in the preview.");
                ui.label("Follow: Lock the camera to track a player's latest piece.");
                ui.add_space(8.0);

                ui.heading("Ignored Threats");
                ui.label("By default, each player ignores only its own attacks. The threat matrix lets you configure which players' attacks each player ignores when placing pieces.");
                ui.add_space(8.0);

                ui.heading("Camera");
                ui.label("Drag to pan, scroll to zoom.");
                ui.label("Reset Camera: Return to the default view.");
                ui.label("Save Image: Export the current board as a PNG.");
                ui.add_space(8.0);

                ui.separator();
                ui.label(format!("Build: {} ({})", env!("BUILD_TIMESTAMP"), env!("GIT_COMMIT")));
            });

        // Central panel with board
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(egui::Color32::from_rgb(51, 51, 51)))
            .show(ctx, |ui| {
                let available = ui.available_size();
                let (mut response, painter) = ui.allocate_painter(available, egui::Sense::click_and_drag());
                let panel_rect = response.rect;
                let tex_size = self.current_tex_size;

                // Handle drag for pan
                if response.dragged_by(egui::PointerButton::Primary) {
                    let delta = response.drag_delta();
                    if delta != egui::Vec2::ZERO {
                        self.did_drag = true;
                        if self.following.is_none() {
                            self.offset += delta / self.zoom;
                        }
                    }
                }

                if self.did_drag && response.drag_stopped() {
                    self.following = None;
                    self.did_drag = false;
                }

                // Handle scroll for zoom
                if response.hovered() {
                    let scroll = ctx.input(|i| i.raw_scroll_delta.y);
                    if scroll != 0.0 {
                        let pointer_pos = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(panel_rect.center());
                        let old_zoom = self.zoom;
                        self.zoom *= 1.1f32.powf(scroll / 50.0);
                        self.zoom = self.zoom.clamp(0.001, 1000.0);

                        let rel = pointer_pos - panel_rect.center();
                        self.offset += rel * (1.0 / self.zoom - 1.0 / old_zoom);
                    }
                }

                // Camera follow — compute offset directly (zoom-independent)
                if let Some(i) = self.following {
                    let s = self.ctrl.shared.lock().unwrap();
                    if i < s.positions.len() && tex_size > 0 {
                        let (bx, by) = s.positions[i];
                        let center = (tex_size / 2) as f32;
                        let rel_x = (bx as f32 + center + 0.5) / tex_size as f32;
                        let rel_y = (center - by as f32 + 0.5) / tex_size as f32;
                        let base_size = panel_rect.width().min(panel_rect.height());
                        self.offset = egui::vec2(
                            -base_size * (rel_x - 0.5),
                            -base_size * (rel_y - 0.5),
                        );
                    }
                }

                // Draw board texture
                if let Some(texture) = &self.texture {
                    let board_rect = self.board_rect(panel_rect);
                    painter.image(
                        texture.id(),
                        board_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }

                // Tooltip
                if tex_size > 0 {
                    if let Some(pointer_pos) = ctx.input(|i| i.pointer.hover_pos()) {
                        if response.hovered() {
                            let (bxi, byi) = self.screen_to_board(pointer_pos, panel_rect, tex_size);
                            let center = (tex_size / 2) as i64;
                            let px = bxi.wrapping_add(center);
                            let py = center.wrapping_sub(byi);

                            let mut owner = String::from("Empty");
                            let mut swatch_color = egui::Color32::WHITE;

                            if px >= 0 && py >= 0 && (px as u32) < tex_size && (py as u32) < tex_size {
                                let px = px as u32;
                                let py = py as u32;
                                let s = self.ctrl.shared.lock().unwrap();
                                let pix_off = ((py * tex_size + px) * 3) as usize;
                                if pix_off + 2 < s.pixels.len() {
                                    let r = s.pixels[pix_off];
                                    let g = s.pixels[pix_off + 1];
                                    let b = s.pixels[pix_off + 2];
                                    swatch_color = egui::Color32::from_rgb(r, g, b);

                                    if !(r > 250 && g > 250 && b > 250) {
                                        for (i, c) in self.ui_colors.iter().enumerate() {
                                            let cr = (c[0] * 255.0) as u8;
                                            let cg = (c[1] * 255.0) as u8;
                                            let cb = (c[2] * 255.0) as u8;
                                            if r == cr && g == cg && b == cb {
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

                            response = response.on_hover_ui_at_pointer(|ui| {
                                ui.label(format!("({}, {})", bxi, byi));
                                ui.horizontal(|ui| {
                                    let (_size, resp) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        resp.rect,
                                        0.0,
                                        swatch_color,
                                    );
                                    ui.label(&owner);
                                });
                            });
                        }
                    }
                }

                // Rulers
                let ruler_top = 20.0f32;
                let ruler_left = 40.0f32;
                if tex_size > 0 {
                    let ruler_bg = egui::Color32::from_rgba_premultiplied(51, 51, 51, 204);
                    let ruler_fg = egui::Color32::from_rgb(204, 204, 204);
                    let font_id = egui::FontId::proportional(11.0);

                    let clip = painter.clip_rect();

                    // Horizontal ruler background
                    painter.rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(clip.left(), clip.top()),
                            egui::pos2(clip.right(), clip.top() + ruler_top),
                        ),
                        0.0,
                        ruler_bg,
                    );
                    // Vertical ruler background
                    painter.rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(clip.left(), clip.top() + ruler_top),
                            egui::pos2(clip.left() + ruler_left, clip.bottom()),
                        ),
                        0.0,
                        ruler_bg,
                    );

                    let board_rect = self.board_rect(panel_rect);
                    let pixels_per_unit = board_rect.width() / tex_size as f32;
                    let tick_candidates = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000];
                    let tick_spacing = *tick_candidates
                        .iter()
                        .find(|&&s| s as f32 * pixels_per_unit >= 50.0)
                        .unwrap_or(&10000);

                    // Horizontal ruler
                    let (board_left, _) = self.screen_to_board_f(
                        egui::pos2(panel_rect.left(), panel_rect.top()),
                        panel_rect,
                        tex_size,
                    );
                    let (board_right, _) = self.screen_to_board_f(
                        egui::pos2(panel_rect.right(), panel_rect.top()),
                        panel_rect,
                        tex_size,
                    );
                    let tick = tick_spacing as i64;
                    let clamp = |v: f32| v.clamp(i32::MIN as f32, i32::MAX as f32) as i64;

                    let start_x = clamp((board_left / tick_spacing as f32).floor()) .saturating_mul(tick);
                    let end_x = clamp((board_right / tick_spacing as f32).ceil()).saturating_mul(tick);
                    let mut bx = start_x;
                    for _ in 0..10000 {
                        if bx > end_x { break; }
                        let screen_pos = self.board_to_screen(bx, 0, panel_rect, tex_size);
                        let sx = screen_pos.x;
                        if sx >= panel_rect.left() + ruler_left && sx <= panel_rect.right() {
                            painter.line_segment(
                                [egui::pos2(sx, clip.top()), egui::pos2(sx, clip.top() + ruler_top)],
                                egui::Stroke::new(1.0, ruler_fg),
                            );
                            painter.text(
                                egui::pos2(sx + 2.0, clip.top() + 2.0),
                                egui::Align2::LEFT_TOP,
                                format!("{}", bx),
                                font_id.clone(),
                                ruler_fg,
                            );
                        }
                        bx = bx.saturating_add(tick);
                        if bx == i64::MAX { break; }
                    }

                    // Vertical ruler
                    let (_, board_top) = self.screen_to_board_f(
                        egui::pos2(panel_rect.left(), panel_rect.top()),
                        panel_rect,
                        tex_size,
                    );
                    let (_, board_bottom) = self.screen_to_board_f(
                        egui::pos2(panel_rect.left(), panel_rect.bottom()),
                        panel_rect,
                        tex_size,
                    );
                    let start_y = clamp((board_bottom / tick_spacing as f32).floor()).saturating_mul(tick);
                    let end_y = clamp((board_top / tick_spacing as f32).ceil()).saturating_mul(tick);
                    let mut by = start_y;
                    for _ in 0..10000 {
                        if by > end_y { break; }
                        let screen_pos = self.board_to_screen(0, by, panel_rect, tex_size);
                        let sy = screen_pos.y;
                        if sy >= panel_rect.top() + ruler_top && sy <= panel_rect.bottom() {
                            painter.line_segment(
                                [egui::pos2(clip.left(), sy), egui::pos2(clip.left() + ruler_left, sy)],
                                egui::Stroke::new(1.0, ruler_fg),
                            );
                            painter.text(
                                egui::pos2(clip.left() + 2.0, sy + 2.0),
                                egui::Align2::LEFT_TOP,
                                format!("{}", by),
                                font_id.clone(),
                                ruler_fg,
                            );
                        }
                        by = by.saturating_add(tick);
                        if by == i64::MAX { break; }
                    }
                }

            });
    }
}

fn main() -> eframe::Result {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let native_options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Red & Black Knights")
                .with_inner_size([1024.0, 768.0]),
            ..Default::default()
        };

        eframe::run_native(
            "Red & Black Knights",
            native_options,
            Box::new(|cc| Ok(Box::new(App::new(cc)))),
        )
    }

    #[cfg(target_arch = "wasm32")]
    {
        console_error_panic_hook::set_once();

        let web_options = eframe::WebOptions::default();

        let document = web_sys::window().unwrap().document().unwrap();
        let canvas = document
            .get_element_by_id("the_canvas_id")
            .unwrap()
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .unwrap();

        wasm_bindgen_futures::spawn_local(async {
            eframe::WebRunner::new()
                .start(
                    canvas,
                    web_options,
                    Box::new(|cc| Ok(Box::new(App::new(cc)))),
                )
                .await
                .expect("failed to start eframe");
        });

        Ok(())
    }
}
