use std::num::NonZeroU32;

use eframe::glow::{self, HasContext};

#[derive(Clone, Copy)]
pub struct RenderParams {
    pub camera: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub fov: f32,
    pub time: f32,
    pub outer: f32,
    pub temperature: f32,
    pub exposure: f32,
    pub quality: usize,
    pub lensing: bool,
    pub disk: bool,
    pub redshift: bool,
    pub stars: bool,
    pub validate: bool,
}

pub struct Renderer {
    program: glow::Program,
    vao: glow::VertexArray,
    framebuffer: glow::Framebuffer,
    texture: glow::Texture,
    size: [i32; 2],
    pub device: String,
    verified: bool,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: eframe creates and makes this OpenGL context current before
        // invoking app creation. All objects are used only on that render thread.
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, source) in [
                (glow::VERTEX_SHADER, include_str!("shaders/fullscreen.vert")),
                (
                    glow::FRAGMENT_SHADER,
                    include_str!("shaders/blackhole.frag"),
                ),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let error = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    for shader in shaders {
                        gl.delete_shader(shader);
                    }
                    gl.delete_program(program);
                    return Err(format!("OpenGL shader compilation failed: {error}"));
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.link_program(program);
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }
            if !gl.get_program_link_status(program) {
                let error = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(format!("OpenGL program link failed: {error}"));
            }
            let vao = gl.create_vertex_array()?;
            let framebuffer = gl.create_framebuffer()?;
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            let device = format!(
                "{} · {}",
                gl.get_parameter_string(glow::RENDERER),
                gl.get_parameter_string(glow::VERSION)
            );
            eprintln!("OpenGL: {device}");
            Ok(Self {
                program,
                vao,
                framebuffer,
                texture,
                size: [0, 0],
                device,
                verified: false,
            })
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, p: RenderParams) {
        // SAFETY: egui's paint callback holds the current context; all handles
        // were allocated in it. Restore framebuffer/viewport before returning.
        unsafe {
            let mut viewport = [0_i32; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
            let target =
                NonZeroU32::new(gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) as u32)
                    .map(glow::NativeFramebuffer);
            let max_height = [450.0_f32, 720.0, 1080.0][p.quality];
            let scale = (max_height / viewport[3].max(1) as f32).min(1.0);
            let size = [
                (viewport[2] as f32 * scale).round().max(1.0) as i32,
                (viewport[3] as f32 * scale).round().max(1.0) as i32,
            ];
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            if self.size != size {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    size[0],
                    size[1],
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(self.texture),
                    0,
                );
                assert_eq!(
                    gl.check_framebuffer_status(glow::FRAMEBUFFER),
                    glow::FRAMEBUFFER_COMPLETE,
                    "OpenGL render framebuffer is incomplete"
                );
                gl.bind_texture(glow::TEXTURE_2D, None);
                self.size = size;
            }
            gl.viewport(0, 0, size[0], size[1]);
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            let uniform = |name| gl.get_uniform_location(self.program, name);
            gl.uniform_2_f32(
                uniform("u_resolution").as_ref(),
                size[0] as f32,
                size[1] as f32,
            );
            for (name, value) in [
                ("u_camera", p.camera),
                ("u_right", p.right),
                ("u_up", p.up),
                ("u_forward", p.forward),
            ] {
                gl.uniform_3_f32_slice(uniform(name).as_ref(), &value);
            }
            for (name, value) in [
                ("u_fov", p.fov),
                ("u_time", p.time),
                ("u_outer", p.outer),
                ("u_temperature", p.temperature),
                ("u_exposure", p.exposure),
                ("u_step", [0.045, 0.028, 0.018][p.quality]),
            ] {
                gl.uniform_1_f32(uniform(name).as_ref(), value);
            }
            for (name, value) in [
                ("u_steps", [240, 420, 720][p.quality]),
                ("u_lensing", p.lensing as i32),
                ("u_disk", p.disk as i32),
                ("u_redshift", p.redshift as i32),
                ("u_stars", p.stars as i32),
            ] {
                gl.uniform_1_i32(uniform(name).as_ref(), value);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            if p.validate && !self.verified {
                self.validate_shadow(gl, p, size);
                self.verified = true;
            }
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.framebuffer));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target);
            gl.blit_framebuffer(
                0,
                0,
                size[0],
                size[1],
                viewport[0],
                viewport[1],
                viewport[0] + viewport[2],
                viewport[1] + viewport[3],
                glow::COLOR_BUFFER_BIT,
                glow::LINEAR,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(viewport[0], viewport[1], viewport[2], viewport[3]);
            gl.enable(glow::SCISSOR_TEST);
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        // SAFETY: eframe calls on_exit while its context is current.
        unsafe {
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.vao);
            gl.delete_texture(self.texture);
            gl.delete_framebuffer(self.framebuffer);
        }
    }

    /// Compare the actual GPU silhouette to the analytic finite-observer shadow.
    /// Diagnostic mode disables all emitters so escaped rays are uniformly lit.
    fn validate_shadow(&self, gl: &glow::Context, p: RenderParams, size: [i32; 2]) {
        let [w, h] = size;
        let mut bytes = vec![0_u8; (w * h * 4) as usize];
        // SAFETY: byte buffer is exactly width * height * RGBA8; the complete
        // framebuffer is still bound after drawing the diagnostic image.
        unsafe {
            gl.read_pixels(
                0,
                0,
                w,
                h,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut bytes)),
            );
        }
        let r = p.camera.iter().map(|x| x * x).sum::<f32>().sqrt();
        let alpha = (27.0_f32.sqrt() * (1.0 - 2.0 / r).sqrt() / r).asin();
        let expected = 0.5 * h as f32 * alpha.tan() / (p.fov * 0.5).tan();
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let measured = (0..w.min(h) / 2)
                .find(|&i| {
                    let x = w / 2 + dx * i;
                    let y = h / 2 + dy * i;
                    bytes[((y * w + x) * 4) as usize] > 3
                })
                .expect("GPU diagnostic image has no escaped rays");
            assert!(
                (measured as f32 - expected).abs() < 2.5,
                "GPU shadow validation failed: measured {measured}px, analytic {expected:.3}px"
            );
            eprintln!("GPU shadow ({dx:+},{dy:+}): {measured}px; analytic {expected:.3}px — PASS");
        }
    }
}
