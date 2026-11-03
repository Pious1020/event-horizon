//! Schwarzschild test-particle dynamics in G = c = M = 1.
//! The numerical core is shared by the native app and the physics tests.

use std::f64::consts::TAU;

const G: f64 = 6.67430e-11;
const C: f64 = 299_792_458.0;
const SOLAR_MASS: f64 = 1.98847e30;
const TRAIL: usize = 360;

#[derive(Clone, Copy, Debug)]
pub struct State {
    pub r: f64,
    pub vr: f64, // dr / dτ
    pub phi: f64,
    pub tau: f64,
}

impl State {
    fn add(self, d: Self, h: f64) -> Self {
        Self {
            r: self.r + h * d.r,
            vr: self.vr + h * d.vr,
            phi: self.phi + h * d.phi,
            tau: self.tau + h * d.tau,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub state: State,
    pub energy: f64,
    pub angular_momentum: f64,
    pub inclination: f64,
    pub node: f64,
    pub trail: Vec<[f32; 3]>,
    pub captured: bool,
}

impl Particle {
    /// Launch tangentially from a static observer's orthonormal frame.
    /// `local_speed` is v/c; inclination and node are in radians.
    pub fn launch(
        r: f64,
        local_speed: f64,
        inclination: f64,
        node: f64,
    ) -> Result<Self, &'static str> {
        if !r.is_finite()
            || r <= 2.01
            || !local_speed.is_finite()
            || !(0.0..1.0).contains(&local_speed)
            || !inclination.is_finite()
            || !node.is_finite()
        {
            return Err("Use r > 2.01, a finite speed 0 ≤ v/c < 1, and finite angles");
        }
        let gamma = 1.0 / (1.0 - local_speed * local_speed).sqrt();
        Ok(Self {
            state: State {
                r,
                vr: 0.0,
                phi: 0.0,
                tau: 0.0,
            },
            energy: (1.0 - 2.0 / r).sqrt() * gamma,
            angular_momentum: r * local_speed * gamma,
            inclination,
            node,
            trail: Vec::with_capacity(TRAIL),
            captured: false,
        })
    }

    fn new(r: f64, speed_fraction: f64, inclination: f64, node: f64) -> Self {
        // v is measured in the orthonormal frame of a static observer.
        let v = speed_fraction / (r - 2.0).sqrt();
        Self::launch(r, v, inclination, node).expect("valid built-in orbit")
    }

    fn derivative(&self, s: State) -> State {
        let r = s.r.max(2.000_001);
        let l2 = self.angular_momentum.powi(2);
        let dtau_dt = (1.0 - 2.0 / r) / self.energy;
        State {
            r: s.vr * dtau_dt,
            vr: (-1.0 / r.powi(2) + l2 / r.powi(3) - 3.0 * l2 / r.powi(4)) * dtau_dt,
            phi: self.angular_momentum / r.powi(2) * dtau_dt,
            tau: dtau_dt,
        }
    }

    fn step(&mut self, dt: f64) {
        if self.captured {
            return;
        }
        let s = self.state;
        let a = self.derivative(s);
        let b = self.derivative(s.add(a, dt * 0.5));
        let c = self.derivative(s.add(b, dt * 0.5));
        let d = self.derivative(s.add(c, dt));
        self.state = s
            .add(a, dt / 6.0)
            .add(b, dt / 3.0)
            .add(c, dt / 3.0)
            .add(d, dt / 6.0);
        // Schwarzschild t never reaches the horizon. This is a numerical cutoff,
        // not a claim that the particle crosses it at finite coordinate time.
        if self.state.r < 2.002 || !self.state.r.is_finite() {
            self.captured = true;
        }
    }

    pub fn position(&self) -> [f32; 3] {
        let s = self.state;
        let x = s.r * s.phi.cos();
        let z = s.r * s.phi.sin();
        let y = z * self.inclination.sin();
        let z = z * self.inclination.cos();
        [
            (x * self.node.cos() - z * self.node.sin()) as f32,
            y as f32,
            (x * self.node.sin() + z * self.node.cos()) as f32,
        ]
    }

    pub fn invariant_error(&self) -> f64 {
        let s = self.state;
        let e2 =
            s.vr.powi(2) + (1.0 - 2.0 / s.r) * (1.0 + self.angular_momentum.powi(2) / s.r.powi(2));
        (e2 - self.energy.powi(2)).abs() / self.energy.powi(2)
    }
}

pub struct Simulation {
    pub particles: Vec<Particle>,
    pub metrics: [f64; 12],
    pub time: f64,
    sample_time: f64,
}

impl Simulation {
    pub fn new() -> Self {
        Self {
            particles: vec![
                Particle::new(10.0, 1.0, 0.22, 0.0),
                Particle::new(18.0, 0.84, -0.45, 1.2),
                Particle::new(12.0, 0.45, 0.65, 2.5),
            ],
            metrics: [0.0; 12],
            time: 0.0,
            sample_time: -1.0,
        }
    }

    pub fn step(&mut self, dt: f64) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 40.0)
        } else {
            0.0
        };
        let n = (dt / 0.25).ceil().max(1.0) as usize;
        for _ in 0..n {
            for p in &mut self.particles {
                p.step(dt / n as f64);
            }
            self.time += dt / n as f64;
            if self.time - self.sample_time >= 0.8 {
                self.sample_time = self.time;
                for p in &mut self.particles {
                    if p.trail.len() == TRAIL {
                        p.trail.remove(0);
                    }
                    p.trail.push(p.position());
                }
            }
        }
    }

    pub fn update_metrics(&mut self, mass: f64, observer: f64) {
        let mass = if mass.is_finite() {
            mass.clamp(1.0, 1e11)
        } else {
            4.3e6
        };
        let radius = if observer.is_finite() {
            observer.max(2.001)
        } else {
            45.0
        };
        let gm = G * SOLAR_MASS * mass;
        self.metrics = [
            2.0 * gm / C.powi(2),                     // Schwarzschild radius, metres
            gm / C.powi(3),                           // t_g, seconds
            (1.0 - 2.0 / radius).sqrt(),              // static observer dτ/dt
            TAU * 6.0_f64.powf(1.5) * gm / C.powi(3), // ISCO period, distant time
            self.time,
            self.particles
                .iter()
                .map(Particle::invariant_error)
                .fold(0.0, f64::max),
            self.particles[0].state.r,
            self.particles[1].state.r,
            self.particles[2].state.r,
            self.particles[0].state.tau,
            self.particles[1].state.tau,
            self.particles[2].state.tau,
        ];
    }
}

impl Default for Simulation {
    fn default() -> Self {
        Self::new()
    }
}

/// CPU reference for the same null-geodesic RK4 equation used by the shader.
pub fn null_step(u: f64, v: f64, h: f64) -> (f64, f64) {
    let f = |u: f64| 3.0 * u * u - u;
    let a = (v, f(u));
    let b = (v + h * a.1 / 2.0, f(u + h * a.0 / 2.0));
    let c = (v + h * b.1 / 2.0, f(u + h * b.0 / 2.0));
    let d = (v + h * c.1, f(u + h * c.0));
    (
        u + h * (a.0 + 2.0 * b.0 + 2.0 * c.0 + d.0) / 6.0,
        v + h * (a.1 + 2.0 * b.1 + 2.0 * c.1 + d.1) / 6.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_validates_local_velocity_and_satisfies_energy_constraint() {
        assert!(Particle::launch(2.0, 0.3, 0.0, 0.0).is_err());
        assert!(Particle::launch(10.0, 1.0, 0.0, 0.0).is_err());
        assert!(Particle::launch(10.0, f64::NAN, 0.0, 0.0).is_err());
        let p = Particle::launch(12.0, 0.4, 0.5, 1.0).unwrap();
        assert!(p.invariant_error() < 1e-15);
        let pos = p.position();
        assert!((pos.iter().map(|x| x * x).sum::<f32>().sqrt() - 12.0).abs() < 1e-5);
    }

    #[test]
    fn circular_orbit_remains_circular_for_many_periods() {
        let mut p = Particle::new(10.0, 1.0, 0.2, 0.0);
        for _ in 0..100_000 {
            p.step(0.1);
        }
        assert!((p.state.r - 10.0).abs() < 1e-9);
        assert!(p.invariant_error() < 1e-12);
    }

    #[test]
    fn eccentric_orbit_conserves_energy_and_precesses() {
        let mut p = Particle::new(18.0, 0.84, 0.0, 0.0);
        let mut periapses = Vec::new();
        for _ in 0..100_000 {
            let old = p.state.vr;
            p.step(0.1);
            if old < 0.0 && p.state.vr >= 0.0 {
                periapses.push(p.state.phi);
            }
        }
        assert!(p.invariant_error() < 1e-10);
        assert!(periapses.len() > 3);
        assert!(periapses[2] - periapses[1] > TAU + 0.5);
    }

    #[test]
    fn plunging_orbit_approaches_horizon_without_nan() {
        let mut p = Particle::new(12.0, 0.45, 0.5, 0.0);
        for _ in 0..20_000 {
            p.step(0.1);
        }
        assert!(p.captured);
        assert!(p.state.r > 2.0 && p.state.r < 2.003);
        assert!(p.invariant_error() < 1e-8);
    }

    #[test]
    fn photon_sphere_is_a_fixed_point() {
        let (u, v) = null_step(1.0 / 3.0, 0.0, 0.02);
        assert!((u - 1.0 / 3.0).abs() < 1e-15);
        assert!(v.abs() < 1e-15);
    }

    fn ray(b: f64) -> (bool, f64, f64) {
        let (mut u, mut v) = (0.0, 1.0 / b);
        let mut phi = 0.0;
        let mut max_error: f64 = 0.0;
        for _ in 0..30_000 {
            let (nu, nv) = null_step(u, v, 0.001);
            if nu >= 0.5 {
                return (true, phi, max_error);
            }
            if nu < 0.0 {
                return (false, phi + 0.001 * u / (u - nu), max_error);
            }
            (u, v) = (nu, nv);
            phi += 0.001;
            max_error = max_error.max((v * v + u * u - 2.0 * u.powi(3) - 1.0 / b.powi(2)).abs());
        }
        panic!("ray did not terminate")
    }

    #[test]
    fn critical_shadow_impact_parameter_matches_analytic_solution() {
        let critical = 27.0_f64.sqrt();
        assert!(ray(critical * 0.999).0);
        assert!(!ray(critical * 1.001).0);
    }

    #[test]
    fn weak_field_light_deflection_matches_four_m_over_b() {
        let (captured, phi, error) = ray(1000.0);
        assert!(!captured);
        assert!(((phi - std::f64::consts::PI) / 0.004 - 1.0).abs() < 0.005);
        assert!(error < 1e-12);
    }

    #[test]
    fn solar_mass_scale_and_static_clock_are_correct() {
        let mut sim = Simulation::new();
        sim.update_metrics(1.0, 8.0);
        assert!((sim.metrics[0] - 2953.34).abs() < 0.1);
        assert!((sim.metrics[1] - 4.92564e-6).abs() < 1e-10);
        assert!((sim.metrics[2] - 0.75_f64.sqrt()).abs() < 1e-15);
    }

    #[test]
    fn invalid_inputs_are_bounded() {
        let mut sim = Simulation::new();
        sim.step(f64::NAN);
        sim.update_metrics(f64::NAN, f64::NAN);
        assert!(sim.metrics.iter().all(|v| v.is_finite()));
    }
}
