# Event Horizon

Interactive Schwarzschild black hole simulator: GPU ray-traced gravitational lensing of a thin accretion disk plus relativistic test-particle orbits, in Rust and OpenGL.

A native **Rust + OpenGL** black hole simulator. Explore a three-dimensional Schwarzschild spacetime, a gravitationally lensed accretion disk, and relativistic test-particle orbits.

## Run

Install [Rust](https://rustup.rs/) 1.88 or newer, then run:

```sh
cargo run --release
```

No Node.js, browser, WebAssembly, asset downloads, or API keys are needed. Shaders and fonts are embedded in the executable. After building, launch `target/release/event-horizon` directly.

Requires a desktop session and **OpenGL 3.2+ / GLSL 1.50**. Tested on macOS with Apple M3 Pro / OpenGL 4.1. The native windowing backend also supports Windows and Linux; those platforms have not been run here. On Debian/Ubuntu, install the native build dependencies if needed:

```sh
sudo apt install build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

## Explore

- **Observation:** orbit the black hole, change the disk, compare lensed and straight-ray views, and inspect physical measurements.
- **Orbit laboratory:** follow circular, precessing, and plunging massive particles in different orbital planes. Launch probe C with a chosen radius, local tangential velocity, and inclination.
- **Mass presets:** Sgr A*, M87*, a stellar black hole, or a custom mass. Presets set the mass scale; the disk is an illustrative model, not an observational fit to those objects.
- **Physics & model:** equations, live energy-constraint residual, primary references, rendering details, and limitations.
- **Save image:** writes a PNG of the application to `captures/` under the working directory.

| Input | Action |
| --- | --- |
| Drag the viewport | Orbit the camera in 3D |
| Scroll over the viewport | Zoom |
| Space | Pause / resume simulation and camera orbit |
| R | Reset camera and all probes |
| G | Toggle coordinate grid |
| T | Toggle probe trajectories |
| L | Toggle gravitational lensing |
| H | Hide / show the interface |
| Escape | Restore the interface and close the model window |

The sidebar scrolls when the window is short. Camera and display settings remain interactive while paused. The toolbar reset restarts the probes; **Cinematic** restores the default camera.

## What physics is simulated?

The spacetime is the exact, fixed **Schwarzschild metric**, with `G = c = M = 1`. The horizon is at `2 r_g`, the photon sphere at `3 r_g`, and the innermost stable circular orbit at `6 r_g`, where `r_g = GM/c²`.

**Light:** an OpenGL fragment shader numerically integrates the Schwarzschild null-geodesic equation `u″ + u = 3u²` for each pixel, with `u = 1/r`. Fourth-order Runge–Kutta and bounded angular steps produce the shadow, lensing, and higher-order images of the disk. Rays are initialized in the finite-distance static observer's orthonormal frame. Light that escapes samples a procedural celestial sphere; light that reaches the horizon is absorbed.

**Matter:** Rust integrates exact timelike geodesic equations in each probe's orbital plane, expressed in Schwarzschild coordinate time. Conserved energy and angular momentum determine the motion; the live constraint residual measures integration error. Inclination rotates each orbital plane into three dimensions. The probes are noninteracting test particles and do not collide with the disk.

**Emission:** a geometrically thin, optically thick disk occupies `6 r_g ≤ r ≤ r_outer`. Its circular Keplerian motion supplies the Doppler shift; the metric supplies gravitational redshift, including the finite observer correction. An illustrative zero-torque thin-disk temperature profile and three Planck bands supply visible color. The approaching side is brighter and bluer.

**Scales and clocks:** mass changes physical lengths and times while leaving the dimensionless geometry unchanged. Playback is measured in `t_g = GM/c³` per real second. The observer clock shows the rate of a static clock relative to infinity; the ISCO period is measured in distant coordinate time.

See [PHYSICS.md](PHYSICS.md) for derivations and numerical details.

### Limits

This is a test-particle and optical simulator in a fixed black hole spacetime, not a numerical-relativity or accretion-fluid solver. It does not model Kerr spin, charge, binary mergers, magnetic fields, disk self-gravity, scattering, or full radiative transfer. Thin-disk texture, star positions, exposure, and tone mapping are illustrative; animated texture omits differential light-travel-time delays. The visible three-band spectrum is approximate. Grid and trajectory overlays are schematic coordinate projections and are not lensed. A plunging probe stops at `r = 2.002` because Schwarzschild coordinate time diverges at the horizon.

Render settings trade resolution and geodesic accuracy for speed. Narrow photon rings can alias, and rays exceeding the integration budget render black. **Precision** improves this but is not an arbitrary-precision scientific image. **Performance** caps the render height at 450 pixels, **Balanced** at 720, and **Precision** at 1080, independent of high-DPI UI rendering.

## Verification

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

The tests check long-lived circular orbits, energy conservation, relativistic apsidal precession, horizon approach, physical scales, valid probe initial conditions, the photon-sphere fixed point, capture around the analytic critical impact parameter, weak-field light bending, and camera geometry.

The optional GPU check requires a visible desktop/OpenGL context:

```sh
cargo run --release -- --validate-gpu
```

This runs the actual shader with a uniform background and no disk, reads back its framebuffer, and checks the shadow radius in four directions against the analytic finite-observer prediction. It saves `artifacts/gpu-shadow.png`, then exits. A discrepancy of 2.5 render pixels or more fails the check.

Render and save the app automatically:

```sh
cargo run --release -- --capture artifacts/observation.png
cargo run --release -- --orbits --capture artifacts/orbits.png
cargo run --release -- --flat --capture artifacts/straight-rays.png
```

Capture mode exits after saving. Orbit captures pre-evolve the probes for `400 t_g` to show their paths. `--orbits` and `--flat` also work without capture mode.

## Status

Personal project, version 0.1.0. Runs on macOS (Apple M3 Pro, OpenGL 4.1); Windows and Linux builds are untested. Physics tests run with `cargo test`; the GPU shadow check needs a desktop OpenGL context and is not part of `cargo test`. Build output (`target/`), screenshots (`artifacts/`), and saved images (`captures/`) are not tracked.

## Source map

| File | Responsibility |
| --- | --- |
| `src/lib.rs` | Rust geodesic solver, scales, constraints, physics tests |
| `src/app.rs` | Native controls, 3D camera, overlays, measurements, PNG capture |
| `src/renderer.rs` | OpenGL shader lifecycle, offscreen resolution, GPU verification |
| `src/shaders/blackhole.frag` | Photon integration, disk intersection, redshift, emission |
| `src/main.rs` | Native OpenGL application entry point |

Built with `eframe`/`egui` for the desktop controls and `glow` for direct OpenGL calls. The renderer is explicitly OpenGL; there is no wgpu rendering backend.

## References

- [Müller & Frauendiener, *Interactive visualization of a thin disc around a Schwarzschild black hole* (2012)](https://arxiv.org/abs/1206.4259).
- [Oregon State University, *The Geometry of General Relativity*, Null Orbits](https://sites.science.oregonstate.edu/physics/coursewikis/GGR/book/ggr/onull).
- [eframe's native OpenGL custom-painting example](https://github.com/emilk/egui/blob/0.31.1/crates/egui_demo_app/src/apps/custom3d_glow.rs).

MIT licensed.
