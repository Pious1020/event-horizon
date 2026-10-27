#version 150

in vec2 v_uv;
out vec4 frag_color;

uniform vec2 u_resolution;
uniform vec3 u_camera;
uniform vec3 u_right;
uniform vec3 u_up;
uniform vec3 u_forward;
uniform float u_fov;
uniform float u_time;
uniform float u_outer;
uniform float u_temperature;
uniform float u_exposure;
uniform float u_step;
uniform int u_steps;
uniform bool u_lensing;
uniform bool u_disk;
uniform bool u_redshift;
uniform bool u_stars;

const float PI = 3.141592653589793;

float hash(vec3 p) {
    p = fract(p * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

float noise(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(mix(hash(i), hash(i + vec3(1,0,0)), f.x),
                   mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), f.x), f.y),
               mix(mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), f.x),
                   mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), f.x), f.y), f.z);
}

// An invented, static celestial sphere. Only its apparent distortion is physical.
vec3 sky(vec3 d) {
    if (!u_stars) return vec3(0.0012, 0.0015, 0.0022);
    vec3 axis = normalize(vec3(0.18, 0.82, 0.54));
    float band = exp(-pow(dot(d, axis) / 0.17, 2.0));
    float clouds = noise(d * 7.0) * 0.65 + noise(d * 24.0) * 0.25 + noise(d * 60.0) * 0.1;
    vec3 color = vec3(0.0015, 0.002, 0.0035);
    color += band * clouds * vec3(0.014, 0.017, 0.025);
    // Cubemap cells avoid longitude seams and poles.
    vec3 ad = abs(d);
    vec3 q;
    if (ad.x > ad.y && ad.x > ad.z) q = vec3(d.yz / ad.x, d.x > 0.0 ? 1.0 : 2.0);
    else if (ad.y > ad.z) q = vec3(d.xz / ad.y, d.y > 0.0 ? 3.0 : 4.0);
    else q = vec3(d.xy / ad.z, d.z > 0.0 ? 5.0 : 6.0);
    for (int layer = 0; layer < 2; ++layer) {
        float scale = layer == 0 ? 150.0 : 310.0;
        vec2 cell = floor(q.xy * scale);
        vec2 local = fract(q.xy * scale);
        vec3 seed = vec3(cell, q.z + float(layer) * 17.0);
        float h = hash(seed);
        vec2 center = vec2(hash(seed + 3.7), hash(seed + 8.1)) * 0.7 + 0.15;
        float size = layer == 0 ? 0.10 : 0.07;
        float star = exp(-dot(local - center, local - center) / (size * size));
        if (h > (layer == 0 ? 0.976 : 0.992)) {
            vec3 tint = mix(vec3(0.63, 0.75, 1.0), vec3(1.0, 0.82, 0.60), hash(seed + 11.0));
            color += tint * star * (0.2 + 2.0 * pow(hash(seed + 21.0), 6.0));
        }
    }
    return color;
}

// Planck's law evaluated at representative R/G/B wavelengths. This is an
// illustrative three-band color approximation, not a CIE spectral renderer.
vec3 blackbody(float temperature) {
    vec3 wavelength = vec3(610.0, 550.0, 460.0) * 1e-9;
    vec3 exponent = clamp(vec3(0.01438777) / (wavelength * temperature), vec3(0.01), vec3(70.0));
    vec3 relative = pow(vec3(550.0e-9) / wavelength, vec3(5.0)) / (exp(exponent) - 1.0);
    return relative * 12.0;
}

vec3 disk_color(vec3 p, vec3 angular_axis, float b) {
    float r = length(p);
    float omega = 1.0 / pow(r, 1.5);
    float angle = atan(p.z, p.x);
    // Keplerian rotation is about +y: its azimuth is -atan(z,x).
    float phase = angle + u_time * omega;
    float structure = 0.74 + 0.13 * sin(phase * 23.0 + r * 4.0 + 1.8 * sin(r * 1.9 - phase * 4.0));
    structure += 0.22 * noise(vec3(r * 3.0, cos(phase) * 12.0, sin(phase) * 12.0));
    float profile = pow(6.0 / r, 0.75) * pow(max(0.0, 1.0 - sqrt(6.0 / r)), 0.25) / 0.488;
    float g = 1.0;
    if (u_redshift) {
        // Backward ray angular momentum has the opposite sign to the arriving
        // photon's. k_phi/E = -b * angular_axis.y. Static finite-radius observer.
        g = sqrt(1.0 - 3.0 / r) /
            (sqrt(1.0 - 2.0 / length(u_camera)) * (1.0 + omega * b * angular_axis.y));
    }
    float temperature = max(500.0, u_temperature * profile * g);
    float edge = 1.0 - smoothstep(u_outer - 1.3, u_outer, r);
    return blackbody(temperature) * structure * edge;
}

vec2 derivative(vec2 s) { return vec2(s.y, 3.0 * s.x * s.x - s.x); }

vec2 rk4(vec2 s, float h) {
    vec2 a = derivative(s);
    vec2 b = derivative(s + h * 0.5 * a);
    vec2 c = derivative(s + h * 0.5 * b);
    vec2 d = derivative(s + h * c);
    return s + h * (a + 2.0 * b + 2.0 * c + d) / 6.0;
}

vec3 trace(vec3 direction) {
    float observer = length(u_camera);
    vec3 er = u_camera / observer;
    float radial = dot(direction, er);
    vec3 tangent = direction - radial * er;
    float tangential = length(tangent);
    if (tangential < 0.00001) return radial < 0.0 ? vec3(0.0) : sky(direction);
    vec3 et = tangent / tangential;
    vec3 axis = normalize(cross(er, et));
    float b = observer * tangential / sqrt(1.0 - 2.0 / observer);

    if (!u_lensing) {
        // Explicit Euclidean comparison mode, intentionally without GR bending.
        float closest = length(cross(u_camera, direction));
        float horizon_t = 1e10;
        if (closest < 2.0 && radial < 0.0) {
            horizon_t = -dot(u_camera, direction) - sqrt(4.0 - closest * closest);
        }
        if (u_disk && abs(direction.y) > 0.00001) {
            float t = -u_camera.y / direction.y;
            vec3 p = u_camera + t * direction;
            float r = length(p);
            if (t > 0.0 && t < horizon_t && r >= 6.0 && r < u_outer) return disk_color(p, axis, b);
        }
        return horizon_t < 1e9 ? vec3(0.0) : sky(direction);
    }

    // Exact Schwarzschild Binet equation: u'' + u = 3u², u=1/r.
    // Initial direction belongs to the observer's static orthonormal tetrad.
    vec2 s = vec2(1.0 / observer, -radial / b);
    float phi = 0.0;
    vec3 n = er;
    for (int i = 0; i < 720; ++i) {
        if (i >= u_steps) break;
        // A relative radial bound resolves distant equatorial intersections.
        float h = min(u_step, max(0.0015, 0.18 * s.x / max(abs(s.y), 0.0001)));
        vec2 next = rk4(s, h);
        vec3 nn = cos(phi + h) * er + sin(phi + h) * et;
        if (u_disk && n.y * nn.y < 0.0) {
            // Locate the plane crossing in angle, then integrate to it. Linear
            // Cartesian interpolation would badly distort distant crossings.
            float fraction = abs(n.y) / (abs(n.y) + abs(nn.y));
            float crossing_phi = phi + h * fraction;
            vec2 crossing = rk4(s, h * fraction);
            float r = 1.0 / max(crossing.x, 1e-9);
            if (crossing.x > 0.0 && r >= 6.0 && r <= u_outer) {
                vec3 p = r * (cos(crossing_phi) * er + sin(crossing_phi) * et);
                return disk_color(p, axis, b);
            }
        }
        if (next.x >= 0.5) return vec3(0.0);
        if (next.x <= 0.0) {
            float final_phi = phi + h * s.x / (s.x - next.x);
            return sky(cos(final_phi) * er + sin(final_phi) * et);
        }
        s = next;
        phi += h;
        n = nn;
    }
    // Rays that exceed the winding/iteration budget are unresolved, not stars.
    return vec3(0.0);
}

void main() {
    vec2 uv = (v_uv * 2.0 - 1.0);
    uv.x *= u_resolution.x / u_resolution.y;
    vec3 ray = normalize(u_forward + tan(u_fov * 0.5) * (uv.x * u_right + uv.y * u_up));
    vec3 linear_color = trace(ray) * u_exposure;
    // Filmic display compression is aesthetic; it is not measured luminosity.
    vec3 color = vec3(1.0) - exp(-linear_color);
    color = pow(max(color, vec3(0.0)), vec3(1.0 / 2.2));
    float vignette = 1.0 - 0.16 * smoothstep(0.4, 1.7, length(uv));
    frag_color = vec4(color * vignette, 1.0);
}
