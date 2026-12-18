# Equations and numerical model

## Units and metric

Use geometrized units `G = c = M = 1`, with signature `−+++`:

```text
ds² = −f dt² + dr²/f + r²(dθ² + sin²θ dφ²)
f = 1 − 2/r
r_g = GM/c²
t_g = GM/c³
```

The simulation uses areal Schwarzschild radius. Euclidean-looking coordinate overlays are not proper-distance maps. Spherical symmetry makes every individual geodesic planar, even though the camera, disk, and probes live in 3D with different orbital planes.

## Null geodesics

Conserved photon energy `E` and angular momentum magnitude `L` imply

```text
(dr/dλ)² = E² − f L²/r²
dφ/dλ = L/r²
b = L/E
u = 1/r
(du/dφ)² + u² − 2u³ = 1/b²
d²u/dφ² = 3u² − u
```

At observer radius `r_o`, the backward ray direction is specified in a local static orthonormal frame. Let `μ` be its radial component and `s = √(1 − μ²)` its tangential component:

```text
b = r_o s / √f_o
u(0) = 1/r_o
u′(0) = −μ/b
position(φ) = [cos(φ) e_r + sin(φ) e_t] / u(φ)
```

`e_r` points from the hole to the observer; `e_t` is the normalized tangential ray direction. The radial ray is handled separately. Initial rays point inward or outward correctly; the camera always looks toward the central object and remains outside the disk region's innermost radii.

The shader integrates the two-component system `(u, u′)` with RK4. Its angular step is limited both by the selected quality and by the relative radial change, improving disk-plane crossing accuracy. It tests a change in the sign of the direction's vertical component, estimates the crossing angle, and reintegrates the partial RK4 step to recover the crossing radius. A disk intersection is opaque. Otherwise, `u ≥ 1/2` absorbs the ray and `u ≤ 0` gives its asymptotic sky direction. Unresolved rays return black.

| Quality | Maximum height | Maximum angular step | Step budget |
| --- | ---: | ---: | ---: |
| Performance | 450 px | 0.045 rad | 240 |
| Balanced | 720 px | 0.028 rad | 420 |
| Precision | 1080 px | 0.018 rad | 720 |

These are numerical approximations to exact differential equations. Near-critical light paths are sensitive to precision and iteration budgets; unresolved images are not guaranteed accurate at all orders.

For comparison mode, rays are Euclidean straight lines intersecting a radius-2 absorbing sphere and the same disk. Relativistic emission can be independently toggled; disabling lensing alone does not disable the emission shift. This mixed mode is a visual comparison rather than a self-consistent spacetime model.

## Analytic shadow check

The maximum of the null effective potential is at `r = 3`, giving the critical distant impact parameter `b_crit = √27`. The angular radius for a static observer outside the photon sphere is

```text
α = asin[√27 √(1 − 2/r_o) / r_o]
R_pixels = (height/2) tan(α) / tan(vertical_fov/2)
```

`--validate-gpu` compares framebuffer measurements to this prediction. CPU reference tests independently check capture immediately above/below `b_crit` and the large-impact-parameter deflection `δ ≈ 4/b`.

## Massive test particles

With proper time `τ`, conserved specific energy `E`, and specific angular momentum `L`:

```text
v_r = dr/dτ
dv_r/dτ = −1/r² + L²/r³ − 3L²/r⁴
dφ/dτ = L/r²
dt/dτ = E/f
v_r² + f(1 + L²/r²) = E²
```

Rust integrates `(r, v_r, φ, τ)` against the shared coordinate time `t`. Each proper-time derivative is multiplied by `dτ/dt = f/E`. RK4 uses substeps of at most `0.25 t_g`. Every `0.8 t_g`, a coordinate-space trail sample is stored; each probe retains up to 360 samples. Wall-time steps are bounded to prevent large jumps when the app is stalled.

At a tangential launch with local static-frame speed `β = v/c`:

```text
γ = 1/√(1 − β²)
E = √f γ
L = r β γ
v_r = 0
```

The circular local speed is `β_circ = 1/√(r − 2)`. Built-in probes start at radii 10, 18, and 12 with speeds `1.00`, `0.84`, and `0.45` times their corresponding circular speeds. They produce a circular orbit, a bound precessing orbit, and a plunge. Each has a different fixed orbital plane. Custom launches replace probe C.

The displayed residual is `max |[v_r² + f(1 + L²/r²)] − E²| / E²` across the probes. Angular momentum is held constant analytically. Probes stop at `r < 2.002`; this is an exterior-coordinate cutoff. The integrator does not cross the horizon in finite Schwarzschild coordinate time.

## Thin disk and frequency shift

Circular emitters at `r ≥ 6` have

```text
Ω = r^(−3/2)
u_em^t = 1/√(1 − 3/r)
T(r) / T_peak = (6/r)^(3/4) [1 − √(6/r)]^(1/4) / 0.488
```

The last equation is an illustrative zero-torque thin-disk temperature law. It peaks near `r = (49/36) × 6`. The normalization 0.488 is rounded. A small outer-edge taper and procedural rotating intensity texture are display choices.

Let `ℓ = k_φ/E` be the **forward**, arriving photon's conserved axial impact parameter. For a finite static observer:

```text
g = ν_obs / ν_em
  = √(1 − 3/r) / [√f_o (1 − Ω ℓ)]
```

The integration follows the backward ray. If `n = e_r × e_t`, its axial momentum has the opposite sign, so `ℓ = −b n_y`. Disk rotation is about `+y`, consistent with the texture's phase and Doppler sign.

Specific intensity obeys `I_ν / ν³ = constant` along a vacuum ray. For a blackbody, `g³ B_(ν/g)(T) = B_ν(gT)`. Consequently the shader evaluates Planck's law at shifted temperature `gT`; no additional `g³` or `g⁴` multiplier should be applied to those spectral samples.

We sample wavelengths 610, 550, and 460 nm as representative RGB bands, using `hc/k = 0.01438777 m K`. These samples approximate visible color and are not a calibrated CIE spectrum or bolometric power measurement. Exposure and exponential tone mapping bring the result into display range. A narrow blackbody temperature floor bounds the shader numerically.

## Physical scales

```text
Schwarzschild radius = 2GM/c²
ISCO period (distant time) = 2π × 6^(3/2) GM/c³
Static observer clock dτ/dt = √(1 − 2/r_o)
```

Constants: `G = 6.67430×10⁻¹¹ m³ kg⁻¹ s⁻²`, `c = 299792458 m/s`, `M☉ = 1.98847×10³⁰ kg`. Preset masses are illustrative adopted values, not live observational estimates.

## References and scope

- [Müller & Frauendiener (2012)](https://arxiv.org/abs/1206.4259) motivates the thin-disk optical setup; their analytic GPU solution is not copied here. This implementation uses direct RK4 integration.
- [Oregon State, Geometry of General Relativity: Null Orbits](https://sites.science.oregonstate.edu/physics/coursewikis/GGR/book/ggr/onull) derives the null radial equation, photon sphere, and critical impact parameter.

No rotating metric, full GR fluid dynamics, self-consistent disk evolution, gravitational-wave dynamics, cosmological scene, polarization, or scattering is implied by the rendered image. There are no hand-painted photon rings or emissive event-horizon surfaces.
