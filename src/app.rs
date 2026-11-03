use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Align2, Color32, FontId, RichText, Stroke, Vec2};
use event_horizon::{Particle, Simulation};

use crate::renderer::{RenderParams, Renderer};

const AMBER: Color32 = Color32::from_rgb(239, 177, 107);
const TEXT: Color32 = Color32::from_rgb(224, 229, 237);
const MUTED: Color32 = Color32::from_rgb(124, 136, 153);
const LINE: Color32 = Color32::from_rgb(38, 45, 56);
const BACKGROUND: Color32 = Color32::from_rgb(12, 16, 23);
const CYAN: Color32 = Color32::from_rgb(111, 206, 210);
const PROBE_COLORS: [Color32; 3] = [CYAN, AMBER, Color32::from_rgb(186, 144, 224)];

#[derive(Clone, Copy, PartialEq)]
enum Lab {
    Observe,
    Orbits,
}

#[derive(Clone, Copy)]
struct Camera {
    yaw: f32,
    pitch: f32,
    radius: f32,
    fov: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -0.7,
            pitch: 0.20,
            radius: 52.0,
            fov: 48.0_f32.to_radians(),
        }
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normalized(a: [f32; 3]) -> [f32; 3] {
    let length = dot(a, a).sqrt();
    a.map(|v| v / length)
}

impl Camera {
    fn basis(self) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
        let position = [
            self.radius * self.pitch.cos() * self.yaw.sin(),
            self.radius * self.pitch.sin(),
            self.radius * self.pitch.cos() * self.yaw.cos(),
        ];
        let forward = normalized(position.map(|v| -v));
        let right = normalized(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        (position, right, up, forward)
    }

    fn project(self, p: [f32; 3], rect: egui::Rect) -> Option<egui::Pos2> {
        let (position, right, up, forward) = self.basis();
        let v = [p[0] - position[0], p[1] - position[1], p[2] - position[2]];
        let z = dot(v, forward);
        if z < 0.1 {
            return None;
        }
        let scale = rect.height() * 0.5 / (self.fov * 0.5).tan();
        Some(rect.center() + Vec2::new(dot(v, right), -dot(v, up)) * (scale / z))
    }
}

pub struct Observatory {
    renderer: Arc<Mutex<Renderer>>,
    sim: Simulation,
    camera: Camera,
    lab: Lab,
    mass: f64,
    preset: usize,
    temperature: f32,
    outer: f32,
    exposure: f32,
    speed: f64,
    quality: usize,
    paused: bool,
    lensing: bool,
    disk: bool,
    redshift: bool,
    stars: bool,
    grid: bool,
    trails: bool,
    auto_orbit: bool,
    show_physics: bool,
    zen: bool,
    last_frame: Instant,
    fps: f32,
    status: String,
    screenshot_path: Option<std::path::PathBuf>,
    // Optional CLI smoke capture: --capture path.png renders, saves, and exits.
    capture_after: Option<(u64, std::path::PathBuf)>,
    frames: u64,
    validate_gpu: bool,
    launch_radius: f64,
    launch_speed: f64,
    launch_inclination: f64,
    custom_probe: bool,
}

impl Observatory {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let gl = cc.gl.as_ref().ok_or("An OpenGL 3.2+ context is required")?;
        let renderer = Renderer::new(gl).map_err(std::io::Error::other)?;
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.window_fill = Color32::from_rgb(17, 22, 31);
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.selection.bg_fill = Color32::from_rgb(91, 63, 38);
        style.visuals.selection.stroke = Stroke::new(1.0, AMBER);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(26, 33, 44);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(22, 29, 39);
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(43, 48, 57);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, AMBER.gamma_multiply(0.7));
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(74, 54, 36);
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, AMBER);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        style.visuals.slider_trailing_fill = true;
        style.spacing.item_spacing = Vec2::new(10.0, 10.0);
        style.spacing.button_padding = Vec2::new(12.0, 7.0);
        style.spacing.slider_width = 216.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.0));
        cc.egui_ctx.set_style(style);
        let args: Vec<_> = std::env::args().collect();
        let validate_gpu = args.iter().any(|a| a == "--validate-gpu");
        let capture_after = args
            .iter()
            .position(|a| a == "--capture")
            .and_then(|i| args.get(i + 1))
            .map(|p| (12, p.into()))
            .or_else(|| validate_gpu.then(|| (12, "artifacts/gpu-shadow.png".into())));
        let lab = if args.iter().any(|a| a == "--orbits") {
            Lab::Orbits
        } else {
            Lab::Observe
        };
        let mut sim = Simulation::new();
        if lab == Lab::Orbits && capture_after.is_some() {
            for _ in 0..10 {
                sim.step(40.0);
            }
        }
        sim.step(0.0);
        sim.update_metrics(4.3e6, 52.0);
        Ok(Self {
            renderer: Arc::new(Mutex::new(renderer)),
            sim,
            camera: Camera::default(),
            lab,
            mass: 4.3e6,
            preset: 0,
            temperature: 8200.0,
            outer: 24.0,
            exposure: 1.3,
            speed: 24.0,
            quality: 1,
            paused: false,
            lensing: !args.iter().any(|a| a == "--flat"),
            disk: lab == Lab::Observe && !validate_gpu,
            redshift: true,
            stars: !validate_gpu,
            grid: lab == Lab::Orbits,
            trails: lab == Lab::Orbits,
            auto_orbit: false,
            show_physics: false,
            zen: false,
            last_frame: Instant::now(),
            fps: 60.0,
            status: String::new(),
            screenshot_path: None,
            capture_after,
            frames: 0,
            validate_gpu,
            launch_radius: 14.0,
            launch_speed: 0.25,
            launch_inclination: 30.0,
            custom_probe: false,
        })
    }

    fn reset_simulation(&mut self) {
        self.sim = Simulation::new();
        self.sim.step(0.0);
        self.custom_probe = false;
    }

    fn capture(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        self.screenshot_path = Some(path);
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
    }

    fn screenshot_events(&mut self, ctx: &egui::Context) {
        let screenshot = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = screenshot {
            let Some(path) = self.screenshot_path.take() else {
                return;
            };
            let result = (|| -> Result<(), Box<dyn std::error::Error>> {
                if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                    std::fs::create_dir_all(parent)?;
                }
                let file = std::fs::File::create(&path)?;
                let mut encoder = png::Encoder::new(
                    std::io::BufWriter::new(file),
                    image.width() as u32,
                    image.height() as u32,
                );
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                encoder.write_header()?.write_image_data(&bytes)?;
                Ok(())
            })();
            self.status = match result {
                Ok(()) => format!("Saved {}", path.display()),
                Err(e) => format!("Capture failed: {e}"),
            };
            eprintln!("{}", self.status);
            if self.capture_after.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        // Only text editing owns letter keys. Buttons and sliders can retain
        // focus after a click; that must not disable global simulator shortcuts.
        if ctx.output(|o| o.ime.is_some()) {
            return;
        }
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Space) {
                self.paused = !self.paused;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::R) {
                self.camera = Camera::default();
                self.reset_simulation();
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::G) {
                self.grid = !self.grid;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::T) {
                self.trails = !self.trails;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::H) {
                self.zen = !self.zen;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::L) {
                self.lensing = !self.lensing;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                self.zen = false;
                self.show_physics = false;
            }
        });
    }

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .exact_height(73.0)
            .frame(
                egui::Frame::new()
                    .fill(BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(22, 15))
                    .stroke(Stroke::new(1.0, LINE)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
                    ui.painter()
                        .circle_stroke(rect.center(), 13.0, Stroke::new(1.3, AMBER));
                    ui.painter().circle_filled(rect.center(), 6.0, AMBER);
                    ui.painter().line_segment(
                        [
                            rect.center() + Vec2::new(-19.0, 5.0),
                            rect.center() + Vec2::new(19.0, -5.0),
                        ],
                        Stroke::new(1.0, AMBER),
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("EVENT HORIZON")
                                .size(17.0)
                                .strong()
                                .extra_letter_spacing(2.5),
                        );
                        ui.label(
                            RichText::new("A SCHWARZSCHILD OBSERVATORY")
                                .size(9.0)
                                .color(MUTED)
                                .extra_letter_spacing(1.9),
                        );
                    });
                    ui.add_space(42.0);
                    if ui
                        .selectable_label(self.lab == Lab::Observe, "Observation")
                        .clicked()
                    {
                        self.lab = Lab::Observe;
                        self.disk = true;
                        self.trails = false;
                        self.grid = false;
                    }
                    if ui
                        .selectable_label(self.lab == Lab::Orbits, "Orbit laboratory")
                        .clicked()
                    {
                        self.lab = Lab::Orbits;
                        self.disk = false;
                        self.trails = true;
                        self.grid = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Physics & model").clicked() {
                            self.show_physics = true;
                        }
                        if ui
                            .button("Save image")
                            .on_hover_text("Save a PNG of this window to captures/")
                            .clicked()
                        {
                            let timestamp = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs();
                            self.capture(
                                ctx,
                                format!("captures/event-horizon-{timestamp}.png").into(),
                            );
                        }
                    });
                });
            });
    }

    fn section(ui: &mut egui::Ui, number: &str, text: &str) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(number).monospace().size(10.0).color(AMBER));
            ui.label(
                RichText::new(text)
                    .size(10.0)
                    .strong()
                    .color(MUTED)
                    .extra_letter_spacing(1.7),
            );
        });
        ui.add_space(6.0);
    }

    fn value_header(ui: &mut egui::Ui, label: &str, value: String) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(value).color(AMBER).monospace().size(12.0));
            });
        });
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("controls")
            .exact_width(294.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(BACKGROUND)
                    .inner_margin(egui::Margin::symmetric(22, 12))
                    .stroke(Stroke::new(1.0, LINE)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    Self::section(ui, "01", "THE CENTRAL OBJECT");
                    let names = [
                        "Sagittarius A*",
                        "M87*",
                        "Stellar black hole",
                        "Custom mass",
                    ];
                    egui::ComboBox::from_id_salt("object")
                        .selected_text(names[self.preset])
                        .width(226.0)
                        .show_ui(ui, |ui| {
                            for (i, name) in names.iter().take(3).enumerate() {
                                if ui.selectable_value(&mut self.preset, i, *name).clicked() {
                                    self.mass = [4.3e6, 6.5e9, 10.0][i];
                                }
                            }
                        });
                    ui.label(
                        RichText::new(match self.preset {
                            0 => "Our galaxy's quiet supermassive heart.",
                            1 => "The giant at the heart of Messier 87.",
                            2 => "A ten-solar-mass compact remnant.",
                            _ => "Explore how mass scales space and time.",
                        })
                        .size(11.0)
                        .color(MUTED),
                    );
                    ui.add_space(5.0);
                    Self::value_header(ui, "Mass", format!("{} M☉", compact(self.mass)));
                    if ui
                        .add(
                            egui::Slider::new(&mut self.mass, 1.0..=1e10)
                                .logarithmic(true)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.preset = 3;
                    }
                    ui.label(
                        RichText::new("Spin  a = 0   ·   Charge  Q = 0")
                            .monospace()
                            .size(10.0)
                            .color(MUTED),
                    );
                    ui.add_space(8.0);
                    ui.separator();

                    Self::section(ui, "02", "ACCRETION & LIGHT");
                    Self::value_header(ui, "Disk outer radius", format!("{:.0} r_g", self.outer));
                    ui.add(egui::Slider::new(&mut self.outer, 10.0..=36.0).show_value(false));
                    Self::value_header(
                        ui,
                        "Peak disk temperature",
                        format!("{:.0} K", self.temperature),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.temperature, 2500.0..=30000.0)
                            .logarithmic(true)
                            .show_value(false),
                    );
                    Self::value_header(ui, "Exposure", format!("{:.2}×", self.exposure));
                    ui.add(
                        egui::Slider::new(&mut self.exposure, 0.15..=5.0)
                            .logarithmic(true)
                            .show_value(false),
                    );
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.lensing, "Gravitational lensing")
                        .on_hover_text(
                            "L: switch between GR ray tracing and straight Euclidean rays",
                        );
                    ui.checkbox(&mut self.redshift, "Doppler & gravitational shift");
                    ui.checkbox(&mut self.disk, "Accretion disk");
                    ui.checkbox(&mut self.stars, "Background stars");
                    ui.add_space(8.0);
                    ui.separator();

                    Self::section(ui, "03", "THE OBSERVER");
                    Self::value_header(
                        ui,
                        "Distance from center",
                        format!("{:.1} r_g", self.camera.radius),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.camera.radius, 26.0..=110.0).show_value(false),
                    );
                    Self::value_header(
                        ui,
                        "View above disk",
                        format!("{:.1}°", self.camera.pitch.to_degrees()),
                    );
                    let mut angle = self.camera.pitch.to_degrees();
                    if ui
                        .add(egui::Slider::new(&mut angle, -85.0..=85.0).show_value(false))
                        .changed()
                    {
                        self.camera.pitch = angle.to_radians();
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("Cinematic").clicked() {
                            self.camera = Camera::default();
                        }
                        if ui.small_button("Edge-on").clicked() {
                            self.camera.pitch = 0.025;
                        }
                        if ui.small_button("Top-down").clicked() {
                            self.camera.pitch = 1.48;
                        }
                    });
                    ui.checkbox(&mut self.auto_orbit, "Slow camera orbit");
                    ui.add_space(8.0);
                    ui.separator();

                    if self.lab == Lab::Orbits {
                        Self::section(ui, "↗", "LAUNCH A TEST PARTICLE");
                        Self::value_header(ui, "Launch radius", format!("{:.1} r_g", self.launch_radius));
                        ui.add(egui::Slider::new(&mut self.launch_radius, 4.0..=30.0).show_value(false));
                        Self::value_header(ui, "Local tangential speed", format!("{:.3} c", self.launch_speed));
                        ui.add(egui::Slider::new(&mut self.launch_speed, 0.0..=0.8).show_value(false));
                        Self::value_header(ui, "Orbital inclination", format!("{:.0}°", self.launch_inclination));
                        ui.add(egui::Slider::new(&mut self.launch_inclination, -80.0..=80.0).show_value(false));
                        if ui.button("Launch probe C").clicked() {
                            match Particle::launch(self.launch_radius, self.launch_speed, self.launch_inclination.to_radians(), 2.5) {
                                Ok(particle) => {
                                    self.sim.particles[2] = particle;
                                    self.custom_probe = true;
                                    self.trails = true;
                                    self.paused = false;
                                }
                                Err(error) => self.status = error.into(),
                            }
                        }
                        ui.label(RichText::new("Speed is measured by a local static observer. Probes do not collide with the disk.").size(10.0).color(MUTED));
                        ui.add_space(6.0);
                        for (i, p) in self.sim.particles.iter().enumerate() {
                            ui.label(RichText::new(format!("{}  r = {:6.2}  τ = {:6.1}{}", ['A','B','C'][i], p.state.r, p.state.tau,
                                if p.captured { "  stopped" } else { "" })).monospace().size(10.0).color(PROBE_COLORS[i]));
                        }
                        ui.label(RichText::new(format!("Energy residual  {:.1e}", self.sim.metrics[5])).monospace().size(10.0).color(MUTED));
                        ui.add_space(8.0); ui.separator();
                    }

                    Self::section(ui, "04", "INSTRUMENTS");
                    egui::ComboBox::from_id_salt("quality")
                        .width(226.0)
                        .selected_text(
                            ["Performance · 450p", "Balanced · 720p", "Precision · 1080p"]
                                [self.quality],
                        )
                        .show_ui(ui, |ui| {
                            for (i, name) in
                                ["Performance · 450p", "Balanced · 720p", "Precision · 1080p"]
                                    .iter()
                                    .enumerate()
                            {
                                ui.selectable_value(&mut self.quality, i, *name);
                            }
                        });
                    ui.checkbox(&mut self.grid, "Coordinate grid & landmarks");
                    ui.checkbox(&mut self.trails, "Test-particle trajectories");
                    Self::value_header(ui, "Time rate", format!("{:.0} t_g / s", self.speed));
                    ui.add(
                        egui::Slider::new(&mut self.speed, 1.0..=240.0)
                            .logarithmic(true)
                            .show_value(false),
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("RUST + OPENGL  /  GENERAL RELATIVITY")
                            .size(9.0)
                            .color(MUTED)
                            .extra_letter_spacing(0.7),
                    );
                    ui.label(
                        RichText::new("G = c = M = 1  ·  r_g = GM/c²")
                            .size(10.0)
                            .monospace()
                            .color(MUTED),
                    );
                });
            });
    }

    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("telemetry").exact_height(105.0)
            .frame(egui::Frame::new().fill(BACKGROUND).inner_margin(egui::Margin::symmetric(24, 13))
                .stroke(Stroke::new(1.0, LINE))).show(ctx, |ui| {
            ui.columns(5, |columns| {
                let m = self.sim.metrics;
                let values = [
                    ("EVENT HORIZON", distance(m[0])),
                    ("PHOTON SPHERE", "3.000 r_g".to_string()),
                    ("INNER STABLE ORBIT", "6.000 r_g".to_string()),
                    ("OBSERVER CLOCK", format!("{:.5} × ∞", m[2])),
                    ("ISCO ORBITAL PERIOD", duration(m[3])),
                ];
                for (column, (title, value)) in columns.iter_mut().zip(values) {
                    column.label(RichText::new(title).color(MUTED).size(9.0).extra_letter_spacing(1.2));
                    column.label(RichText::new(value).size(19.0).monospace());
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(if self.status.is_empty() { "Drag to orbit   ·   Scroll to zoom   ·   Space to pause   ·   R to reset   ·   H to hide interface" } else { &self.status }).size(10.0).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.0} FPS  ·  RK4  ·  OpenGL", self.fps)).monospace().size(10.0).color(CYAN));
                });
            });
        });
    }

    fn overlays(&self, ui: &egui::Ui, rect: egui::Rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let project = |p| self.camera.project(p, rect);
        if self.grid {
            for r in [2.0_f32, 3.0, 6.0, 10.0, 20.0, 30.0] {
                let color = if r <= 6.0 {
                    AMBER.gamma_multiply(0.45)
                } else {
                    CYAN.gamma_multiply(0.18)
                };
                let points: Vec<_> = (0..=180)
                    .filter_map(|i| {
                        let a = i as f32 / 180.0 * std::f32::consts::TAU;
                        project([r * a.cos(), 0.0, r * a.sin()])
                    })
                    .collect();
                if points.len() > 1 {
                    painter.add(egui::Shape::line(points, Stroke::new(0.8, color)));
                }
                if let Some(p) = project([r, 0.0, 0.0]) {
                    painter.text(
                        p + Vec2::new(5.0, 3.0),
                        Align2::LEFT_TOP,
                        format!("{r:.0} r_g"),
                        FontId::monospace(10.0),
                        color,
                    );
                }
            }
            for axis in [[34.0, 0.0, 0.0], [0.0, 22.0, 0.0], [0.0, 0.0, 34.0]] {
                if let (Some(a), Some(b)) = (project(axis.map(|v| -v)), project(axis)) {
                    painter.line_segment([a, b], Stroke::new(0.7, CYAN.gamma_multiply(0.15)));
                }
            }
        }
        if self.trails {
            for (i, particle) in self.sim.particles.iter().enumerate() {
                for (j, pair) in particle.trail.windows(2).enumerate() {
                    if let (Some(a), Some(b)) = (project(pair[0]), project(pair[1])) {
                        let fade = 0.1 + 0.8 * j as f32 / particle.trail.len() as f32;
                        painter.line_segment(
                            [a, b],
                            Stroke::new(1.5, PROBE_COLORS[i].gamma_multiply(fade)),
                        );
                    }
                }
                if let Some(p) = project(particle.position()) {
                    painter.circle_filled(p, 3.0, PROBE_COLORS[i]);
                    painter.circle_stroke(
                        p,
                        7.0,
                        Stroke::new(0.8, PROBE_COLORS[i].gamma_multiply(0.5)),
                    );
                    painter.text(
                        p + Vec2::new(10.0, -10.0),
                        Align2::LEFT_BOTTOM,
                        [
                            "CIRCULAR",
                            "PRECESSING",
                            if self.custom_probe {
                                "PROBE C"
                            } else {
                                "PLUNGING"
                            },
                        ][i],
                        FontId::monospace(10.0),
                        PROBE_COLORS[i],
                    );
                }
            }
        }
        if self.zen {
            return;
        }
        let left = rect.left_top() + Vec2::new(32.0, 30.0);
        painter.text(
            left,
            Align2::LEFT_TOP,
            if self.lab == Lab::Observe {
                "THE EDGE OF THE OBSERVABLE"
            } else {
                "GEODESICS IN SPACETIME"
            },
            FontId::proportional(10.0),
            AMBER,
        );
        painter.text(
            left + Vec2::new(0.0, 23.0),
            Align2::LEFT_TOP,
            if self.lab == Lab::Observe {
                "Where light takes the long way home."
            } else {
                "Free fall is a curved path."
            },
            FontId::proportional(24.0),
            TEXT,
        );
        painter.text(
            left + Vec2::new(0.0, 61.0),
            Align2::LEFT_TOP,
            if self.lensing {
                "Schwarzschild spacetime   /   Null-geodesic ray tracing"
            } else {
                "EUCLIDEAN COMPARISON   /   Light bending disabled"
            },
            FontId::monospace(10.0),
            MUTED,
        );
        let right = rect.right_top() + Vec2::new(-26.0, 32.0);
        painter.circle_filled(
            right - Vec2::new(75.0, -5.0),
            3.0,
            if self.paused { AMBER } else { CYAN },
        );
        painter.text(
            right,
            Align2::RIGHT_TOP,
            if self.paused { "PAUSED" } else { "LIVE VIEW" },
            FontId::monospace(10.0),
            MUTED,
        );
        let base = rect.left_bottom() + Vec2::new(32.0, -80.0);
        painter.text(
            base,
            Align2::LEFT_TOP,
            format!(
                "t = {:.1} t_g    /    {} elapsed at infinity",
                self.sim.time,
                duration(self.sim.time * self.sim.metrics[1])
            ),
            FontId::monospace(11.0),
            MUTED,
        );
        if self.trails || self.grid {
            painter.text(
                base + Vec2::new(0.0, 20.0),
                Align2::LEFT_TOP,
                "Coordinate overlays are schematic; only the background and disk are ray traced.",
                FontId::proportional(10.0),
                MUTED,
            );
        }
        // Small orientation instrument, projected using the same camera basis.
        let center = rect.right_bottom() + Vec2::new(-57.0, -100.0);
        let (_, right, up, _) = self.camera.basis();
        for (axis, name, color) in [
            ([1.0, 0.0, 0.0], "X", AMBER),
            ([0.0, 1.0, 0.0], "Y", CYAN),
            ([0.0, 0.0, 1.0], "Z", MUTED),
        ] {
            let end = center + Vec2::new(dot(axis, right), -dot(axis, up)) * 25.0;
            painter.line_segment([center, end], Stroke::new(1.0, color));
            painter.text(
                end + (end - center).normalized() * 8.0,
                Align2::CENTER_CENTER,
                name,
                FontId::monospace(9.0),
                color,
            );
        }
    }

    fn viewport(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(ui.available_size(), egui::Sense::drag());
                if response.dragged() {
                    self.auto_orbit = false;
                    let delta = response.drag_motion();
                    self.camera.yaw -= delta.x * 0.006;
                    self.camera.pitch = (self.camera.pitch + delta.y * 0.005).clamp(-1.48, 1.48);
                }
                if response.hovered() {
                    let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                    self.camera.radius =
                        (self.camera.radius * (-scroll * 0.002).exp()).clamp(26.0, 110.0);
                }
                // An observer exactly in the infinitesimal disk plane is degenerate.
                if self.camera.pitch.abs() < 0.003 {
                    self.camera.pitch = 0.003_f32.copysign(self.camera.pitch);
                }
                let (camera, right, up, forward) = self.camera.basis();
                let params = RenderParams {
                    camera,
                    right,
                    up,
                    forward,
                    fov: self.camera.fov,
                    time: (self.sim.time % 100_000.0) as f32,
                    outer: self.outer,
                    temperature: self.temperature,
                    exposure: self.exposure,
                    quality: self.quality,
                    lensing: self.lensing,
                    disk: self.disk,
                    redshift: self.redshift,
                    stars: self.stars,
                    validate: self.validate_gpu,
                };
                let renderer = self.renderer.clone();
                ui.painter().add(egui::PaintCallback {
                    rect,
                    callback: Arc::new(eframe::egui_glow::CallbackFn::new(
                        move |_info, painter| {
                            renderer.lock().unwrap().paint(painter.gl(), params);
                        },
                    )),
                });
                self.overlays(ui, rect);
                if !self.zen {
                    let toolbar = egui::Rect::from_center_size(
                        rect.center_bottom() - Vec2::new(0.0, 28.0),
                        Vec2::new(300.0, 38.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(toolbar), |ui| {
                        ui.horizontal_centered(|ui| {
                            if ui
                                .button(if self.paused { "Resume" } else { "Pause" })
                                .clicked()
                            {
                                self.paused = !self.paused;
                            }
                            if ui.button("↺  Reset").clicked() {
                                self.reset_simulation();
                            }
                            if ui.button("Hide UI  H").clicked() {
                                self.zen = true;
                            }
                        });
                    });
                }
            });
    }

    fn physics_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("The physics behind the image").open(&mut self.show_physics)
            .default_width(670.0).default_height(620.0).resizable(true).vscroll(true).show(ctx, |ui| {
            ui.heading("A real metric. A numerical view.");
            ui.label("An isolated, uncharged, non-rotating black hole in a fixed Schwarzschild spacetime. We solve test-particle and photon geodesics; we do not evolve Einstein's field equations.");
            ui.separator();
            ui.label(RichText::new("LIGHT / OPENGL").color(AMBER).strong());
            ui.monospace("u″ + u = 3u²       u = 1/r       G = c = M = 1");
            ui.label("Each pixel launches a ray in the local static observer's orthonormal frame. Fourth-order Runge–Kutta integrates its orbital plane. Rays crossing r = 2 are captured; escaped rays sample an invented star field. The first disk intersection emits light.");
            ui.label("The photon sphere is r = 3; the critical distant impact parameter is √27 r_g. Render quality changes integration step, iteration budget, and resolution. Very fine photon rings are not fully resolved.");
            ui.add_space(8.0);
            ui.label(RichText::new("MATTER / RUST").color(CYAN).strong());
            ui.monospace("d²r/dτ² = −1/r² + L²/r³ − 3L²/r⁴");
            ui.monospace("dφ/dτ = L/r²       dt/dτ = E / (1 − 2/r)");
            ui.label("The orbit laboratory evolves three freely falling massive probes with RK4 in Schwarzschild coordinate time. Their orbital planes are genuinely three dimensional. The paths illustrate stable circular motion, apsidal precession, and a plunge. Coordinate overlays are projected schematically and are not gravitationally lensed.");
            ui.label(format!("Largest relative energy-constraint residual: {:.2e}", self.sim.metrics[5]));
            ui.add_space(8.0);
            ui.label(RichText::new("EMISSION & LIMITS").color(AMBER).strong());
            ui.label("The disk is infinitesimally thin, optically thick, and follows circular Keplerian motion outside the ISCO at r = 6. Its illustrative zero-torque temperature profile is T ∝ [(1 − √(6/r))/r³]¼. Gravitational shift and Doppler shift use the photon's conserved axial angular momentum and the emitter's circular four-velocity.");
            ui.monospace("g = √(1 − 3/r) / [√(1 − 2/r_obs) (1 − Ω kφ/E)]");
            ui.label("Three representative Planck bands approximate visible color. Temperature and exposure are adjustable visualization parameters, not fitted observations of Sgr A* or M87*. Animated disk texture, stars, vignette, and tone mapping are artistic. No Kerr spin, magnetohydrodynamics, self-gravity, radiative transfer, or light-travel-time variation of the animated texture is modeled.");
            ui.label("Changing mass rescales physical lengths and times. The image is unchanged at fixed r/r_g. Playback rate is coordinate t_g per real second. The observer clock is the static dτ/dt relative to infinity. Plunging probes are stopped at r = 2.002; Schwarzschild t diverges at the true horizon.");
            ui.separator();
            ui.label(RichText::new("PRIMARY REFERENCES").color(MUTED).size(10.0));
            ui.hyperlink_to("Müller & Frauendiener — Interactive visualization of a thin disc (2012)", "https://arxiv.org/abs/1206.4259");
            ui.hyperlink_to("Oregon State — The Geometry of General Relativity: null orbits", "https://sites.science.oregonstate.edu/physics/coursewikis/GGR/book/ggr/onull");
            ui.label(RichText::new(&self.renderer.lock().unwrap().device).size(10.0).color(MUTED));
        });
    }
}

impl eframe::App for Observatory {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame).as_secs_f64().min(0.15);
        self.last_frame = now;
        if elapsed > 0.001 {
            self.fps = self.fps * 0.95 + 0.05 / elapsed as f32;
        }
        self.screenshot_events(ctx);
        self.keyboard(ctx);
        if !self.paused {
            self.sim.step(elapsed * self.speed);
            if self.auto_orbit {
                self.camera.yaw += elapsed as f32 * 0.045;
            }
        }
        self.sim
            .update_metrics(self.mass, self.camera.radius as f64);
        if !self.zen {
            self.header(ctx);
            self.footer(ctx);
            self.sidebar(ctx);
        }
        self.viewport(ctx);
        self.physics_window(ctx);
        if let Some((frame, path)) = self.capture_after.clone() {
            if self.frames == frame {
                self.capture(ctx, path);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            self.renderer.lock().unwrap().destroy(gl);
        }
    }
}

fn compact(v: f64) -> String {
    if v >= 1e9 {
        format!("{:.2} B", v / 1e9)
    } else if v >= 1e6 {
        format!("{:.2} M", v / 1e6)
    } else if v >= 1e3 {
        format!("{:.2} K", v / 1e3)
    } else {
        format!("{v:.1}")
    }
}

fn distance(meters: f64) -> String {
    if meters > 1e12 {
        format!("{:.2} AU", meters / 149_597_870_700.0)
    } else if meters > 1e9 {
        format!("{:.2} M km", meters / 1e9)
    } else {
        format!("{:.2} km", meters / 1e3)
    }
}

fn duration(seconds: f64) -> String {
    if seconds < 0.001 {
        format!("{:.2} µs", seconds * 1e6)
    } else if seconds < 1.0 {
        format!("{:.2} ms", seconds * 1e3)
    } else if seconds < 120.0 {
        format!("{seconds:.2} s")
    } else if seconds < 7200.0 {
        format!("{:.2} min", seconds / 60.0)
    } else if seconds < 172_800.0 {
        format!("{:.2} hr", seconds / 3600.0)
    } else {
        format!("{:.2} days", seconds / 86400.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_has_orthonormal_frame_and_centers_the_black_hole() {
        let camera = Camera::default();
        let (_, right, up, forward) = camera.basis();
        for v in [right, up, forward] {
            assert!((dot(v, v) - 1.0).abs() < 1e-6);
        }
        assert!(dot(right, up).abs() < 1e-6);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 800.0));
        assert!(
            camera
                .project([0.0; 3], rect)
                .unwrap()
                .distance(rect.center())
                < 0.001
        );
    }
}
