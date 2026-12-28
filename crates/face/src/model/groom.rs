//! Fine hair that meets the skin. Sample once in the rest pose, then follow
//! the triangle under each root as the jaw, cheeks and scalp move.
use super::{Cut, Portrait, Shape, smoothstep};
use glam::Vec3;

pub struct Groom {
    pub(super) cut: Cut,
    pub(super) density: Vec<f32>,
    roots: Vec<Root>,
    beard: bool,
    undercoat: Option<Portrait>,
}

struct Root {
    corners: [u16; 3],
    weights: Vec3,
    direction: Vec3,
    length: f32,
    tint: f32,
    opacity: f32,
}

impl Groom {
    pub(super) fn new(cut: Cut, density: Vec<f32>, rest: &[Vec3], style: Option<u8>) -> Self {
        let mut roots = Vec::new();
        let mut state = 73_u32;
        let mut random = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 16777216.0
        };
        let beard = style.is_some();
        let length = style.map_or(0.011, |s| {
            [0.0, 0.0016, 0.008, 0.009, 0.008, 0.016][s as usize]
        });
        for tri in cut.triangles.as_chunks::<3>().0 {
            let indices = tri.map(|c| cut.corners[c as usize] as usize);
            let [a, b, c] = indices.map(|i| rest[cut.vertices[i] as usize]);
            let area = (b - a).cross(c - a).length() * 0.5;
            let amount = Vec3::from(indices.map(|i| density[i]));
            // Only the perimeter needs individual strands on the scalp.
            let count = (area * if beard { 520000.0 } else { 510000.0 } + random()) as usize;
            for _ in 0..count {
                let u = random().sqrt();
                let v = random();
                let w = Vec3::new(1.0 - u, u * (1.0 - v), u * v);
                let cover = w.dot(amount);
                if random() > cover.sqrt() || (!beard && cover > 0.98) {
                    continue;
                }
                let p = a * w.x + b * w.y + c * w.z;
                let jitter = random() - 0.5;
                let direction = if beard {
                    let moustache = smoothstep(-0.059, -0.042, p.y);
                    Vec3::new(
                        p.x.signum() * (moustache * 0.8 - 0.18) + jitter * 0.7,
                        -1.0,
                        0.08,
                    )
                } else {
                    let sweep = 0.24 * (p.x * 100.0).sin() + jitter * 0.58;
                    Vec3::new(sweep + 2.8 * p.x, 0.74, -0.65)
                };
                roots.push(Root {
                    corners: *tri,
                    weights: w,
                    direction,
                    length: length * (0.45 + random()) * (0.55 + 0.45 * cover),
                    tint: 0.42 + 1.45 * random().powi(2),
                    opacity: 0.14 + cover * 0.66,
                });
            }
        }
        let undercoat = style
            .filter(|&s| s != 0)
            .map(|_| Portrait::new(&cut.shape(|v| rest[v as usize])));
        Self {
            undercoat,
            cut,
            density,
            roots,
            beard,
        }
    }

    pub fn draw(&self, mesh: &[Vec3], color: Vec3) -> Shape {
        self.strands(mesh, color, 1)
    }

    /// At a distance the undercoat and a few silhouette hairs suffice.
    pub fn distant(&self, mesh: &[Vec3], color: Vec3) -> Shape {
        self.strands(mesh, color, 8)
    }

    fn strands(&self, mesh: &[Vec3], color: Vec3, step: usize) -> Shape {
        let mut shape = self.cut.shape(|v| mesh[v as usize]);
        let color = color + Vec3::splat(0.009);
        // A translucent undercoat fills gaps at distance. The edge fades
        // before the individual hairs end.
        for (i, &corner) in self.cut.corners.iter().enumerate() {
            let d = self.density[corner as usize];
            let n = Vec3::from(shape.normals[i]);
            shape.positions[i] = (Vec3::from(shape.positions[i]) + n * 0.00025).to_array();
            let opacity = if self.beard {
                0.66 * d * d
            } else {
                0.95 * smoothstep(0.04, 0.94, d)
            };
            shape.colors[i] = (color * 0.50).extend(opacity).to_array();
        }
        // The close-up chin bows out between the original vertices. Match
        // that curve so the skin cannot break through the beard's base.
        if step == 1
            && let Some(surface) = &self.undercoat
        {
            shape = surface.apply(shape);
        }
        let points = self.roots.len().div_ceil(step) * 5;
        shape.positions.reserve(points);
        shape.normals.reserve(points);
        shape.tangents.reserve(points);
        shape.uvs.reserve(points);
        shape.colors.reserve(points);
        shape.indices.reserve(self.roots.len().div_ceil(step) * 9);
        for root in self.roots.iter().step_by(step) {
            let at = |values: &[[f32; 3]]| {
                let [a, b, c] = root.corners.map(|i| Vec3::from(values[i as usize]));
                let w = root.weights;
                a * w.x + b * w.y + c * w.z
            };
            let p = at(&shape.positions);
            let n = at(&shape.normals).normalize_or(Vec3::Z);
            let direction = root
                .direction
                .reject_from_normalized(n)
                .normalize_or(Vec3::Y);
            let side = n.cross(direction).normalize_or(Vec3::X);
            let width = if self.beard { 0.00036 } else { 0.00023 };
            let mid = p + (direction * 0.43 + n * 0.29) * root.length;
            let tip = p + (direction + n * if self.beard { 0.46 } else { 0.16 }) * root.length;
            let i = shape.positions.len() as u32;
            for (point, offset, alpha) in [
                (p, -1.0, 0.65),
                (p, 1.0, 0.65),
                (mid, -0.67, 1.0),
                (mid, 0.67, 1.0),
                (tip, 0.0, 0.08),
            ] {
                shape
                    .positions
                    .push((point + side * offset * width).to_array());
                shape.normals.push(n.to_array());
                shape.tangents.push(direction.extend(1.0).to_array());
                shape.uvs.push([0.0, 0.0]);
                shape
                    .colors
                    .push((color * root.tint).extend(root.opacity * alpha).to_array());
            }
            shape
                .indices
                .extend([i, i + 2, i + 1, i + 1, i + 2, i + 3, i + 2, i + 4, i + 3]);
        }
        shape
    }
}

/// Layer curved ribbons over the hair cards. Sample once on the rest mesh,
/// with separate comb directions and lengths for each cut.
pub fn wisps(shape: &Shape, style: usize, color: Vec3) -> Shape {
    let mut out = Shape::default();
    let mut state = 37_u32;
    let mut rand = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.0
    };
    let triangles = shape.indices.len();
    for face in (0..triangles).step_by(3) {
        let i = shape.indices[face] as usize;
        let j = shape.indices[face + 1] as usize;
        let k = shape.indices[face + 2] as usize;
        let [a, b, c] = [i, j, k].map(|v| Vec3::from(shape.positions[v]));
        if a.z < -0.035 {
            continue;
        }
        let area = (b - a).cross(c - a).length() * 0.5;
        let density = if style == 4 { 23000.0 } else { 17500.0 };
        let count = (area * density + rand()) as usize;
        for _ in 0..count {
            let u = rand().sqrt();
            let v = rand();
            let w = Vec3::new(1.0 - u, u * (1.0 - v), u * v);
            let n = [i, j, k]
                .into_iter()
                .zip(w.to_array())
                .map(|(i, w)| Vec3::from(shape.normals[i]) * w)
                .sum::<Vec3>()
                .normalize_or(Vec3::Z);
            let p = a * w.x + b * w.y + c * w.z;
            // Orient both sides of a card away from the skull.
            let radial = Vec3::new(p.x, p.y.max(0.0), p.z).normalize_or(Vec3::Z);
            let n = if n.dot(radial) < 0.0 { -n } else { n };
            let n = n.lerp(radial, 0.42).normalize_or(radial);
            let spread = smoothstep(0.015, 0.10, p.y);
            let side = p.x.signum();
            let (sweep, fall, reach) = match style {
                0 => (0.3, -1.0, 0.010),
                1 => (-0.88, -0.7, 0.023),
                2 => (-0.85, -1.0, 0.024),
                9 => (-1.2, -0.62, 0.025),
                3 | 8 => (side * 0.45, 1.0, 0.026),
                4 => (0.1, -1.0, 0.011),
                5 | 6 => (-0.92, -1.0, 0.039),
                _ => (side * 0.92, -1.0, 0.044),
            };
            let comb = Vec3::new(
                sweep * spread + (rand() - 0.5) * 0.24,
                fall,
                if fall > 0.0 { -0.8 } else { 0.25 },
            );
            let tangent = comb
                .reject_from_normalized(n)
                .normalize_or(n.any_orthonormal_vector());
            let across = n.cross(tangent);
            // Some cards extend well past the painted fringe. Taper the
            // extra strands before the brows, keeping both sight lines clear.
            let fringe = smoothstep(0.072, 0.048, p.x.abs()) * smoothstep(0.025, 0.055, p.z);
            let trim = fringe * smoothstep(0.092, 0.046, p.y);
            let length = reach * (0.55 + 0.8 * rand()) * (1.0 - 0.83 * trim);
            let width = (0.00012 + 0.00047 * rand().powi(2)) * (1.0 - 0.52 * trim);
            let bend = (rand() - 0.5) * 0.34;
            let tint = if rand() < 0.7 {
                0.30 + rand() * 0.39
            } else {
                1.1 + rand() * 0.75
            };
            let phase = rand() * std::f32::consts::TAU;
            let lift = 0.0009 + rand() * 0.0024;
            if fringe > 0.1 && p.y < if style == 1 { 0.067 } else { 0.043 } {
                continue;
            }
            let steps = if style == 4 { 10 } else { 5 };
            for row in 0..=steps {
                let t = row as f32 / steps as f32;
                let arc = 4.0 * t * (1.0 - t);
                let (offset, rise) = if style == 4 {
                    let (s, c) = (phase + t * 8.4).sin_cos();
                    (0.003 * s, arc * (lift + 0.002) + 0.0025 * c)
                } else {
                    (
                        length * (bend * t * t + 0.04 * (t * 5.0 + phase).sin() * arc),
                        lift * arc - 0.001 * t,
                    )
                };
                let center = p + tangent * (length * t) + across * offset + n * (rise + 0.00035);
                if center.z > 0.055 && center.x.abs() < 0.06 && center.y < 0.035 {
                    break;
                }
                let base = out.positions.len() as u32;
                for edge in [-1., 1.] {
                    let point = center + across * (edge * width * (1.0 - 0.96 * t * t));
                    out.positions.push(point.to_array());
                    out.normals
                        .push((n + across * edge * 0.34).normalize().to_array());
                    out.tangents.push(tangent.extend(1.0).to_array());
                    out.uvs.push([0.; 2]);
                    out.colors
                        .push((color * tint).extend(0.78 * (1.0 - t * t)).to_array());
                }
                if row > 0 {
                    out.indices
                        .extend([base - 2, base, base - 1, base - 1, base, base + 1]);
                }
            }
        }
    }
    out
}
