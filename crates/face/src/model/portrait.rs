//! Close-up geometry and contact shading for the player's own face and clothes.
use super::Shape;
use glam::{Vec2, Vec3, Vec4};
use std::collections::HashMap;

pub struct Portrait {
    edges: Vec<([usize; 2], f32)>,
    triangles: Vec<u32>,
    tint: Vec<Vec3>,
}

impl Portrait {
    /// Split each edge once. Only the positions and shading change during play.
    pub fn new(shape: &Shape) -> Self {
        let mut edges = Vec::new();
        let mut ids = HashMap::new();
        let mut midpoint = |a: u32, b: u32| {
            *ids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let id = (shape.positions.len() + edges.len()) as u32;
                let ends = [a as usize, b as usize];
                let [p, q] = ends.map(|i| Vec3::from(shape.positions[i]));
                let mid = (p + q) * 0.5;
                // The hair roots sit on the original triangles. Keep the
                // scalp flat under them, including the sideburns.
                let scalp = super::smoothstep(0.028, 0.046, mid.y).max(
                    super::smoothstep(0.044, 0.060, mid.x.abs())
                        * super::smoothstep(-0.023, 0.005, mid.y),
                );
                edges.push((ends, 0.18 * (1.0 - scalp)));
                id
            })
        };
        let mut triangles = Vec::with_capacity(shape.indices.len() * 4);
        for &[a, b, c] in shape.indices.as_chunks::<3>().0 {
            let (x, y, z) = (midpoint(a, b), midpoint(b, c), midpoint(c, a));
            triangles.extend([a, x, z, x, b, y, z, y, c, x, y, z]);
        }
        Self {
            edges,
            triangles,
            tint: Vec::new(),
        }
    }

    pub fn apply(&self, mut shape: Shape) -> Shape {
        let s = &mut shape;
        s.indices.clone_from(&self.triangles);
        s.positions.reserve(self.edges.len());
        s.uvs.reserve(self.edges.len());
        s.normals.reserve(self.edges.len());
        s.tangents.reserve(self.edges.len());
        s.colors.reserve(self.edges.len());
        for &([a, b], amount) in &self.edges {
            let [p, q] = [a, b].map(|i| Vec3::from(s.positions[i]));
            let [n, m] = [a, b].map(|i| Vec3::from(s.normals[i]));
            // Blend the projections of the midpoint onto the two tangent planes.
            // Leave sharp folds and opposing surfaces alone.
            let d = q - p;
            let bend = (m * d.dot(m) - n * d.dot(n)) * (amount * n.dot(m).max(0.0));
            s.positions.push(((p + q) * 0.5 + bend).to_array());
            let normal = (n + m).normalize_or(n);
            s.normals.push(normal.to_array());
            let t = (Vec4::from(s.tangents[a]) + Vec4::from(s.tangents[b])).truncate();
            let tangent =
                (t - normal * t.dot(normal)).normalize_or(normal.any_orthonormal_vector());
            s.tangents.push(tangent.extend(1.0).to_array());
            s.uvs
                .push(((Vec2::from(s.uvs[a]) + Vec2::from(s.uvs[b])) * 0.5).to_array());
            s.colors
                .push(((Vec4::from(s.colors[a]) + Vec4::from(s.colors[b])) * 0.5).to_array());
        }
        for (c, tint) in s.colors.iter_mut().zip(&self.tint) {
            *c = (Vec4::from(*c) * tint.extend(1.0)).to_array();
        }
        shape
    }

    /// Estimate sky visibility on the rest pose. Bake once per look so folds
    /// and creases retain their depth even when the fill light faces them.
    pub fn pair(skin: Shape, clothes: Shape) -> (Self, Self) {
        let mut face = Self::new(&skin);
        let mut suit = Self::new(&clothes);
        let surfaces = [face.apply(skin), suit.apply(clothes)];
        let count = surfaces.iter().map(|s| s.positions.len()).sum::<usize>();
        let mut blocked = vec![0.0; count];
        let mut weight = vec![0.0; count];
        let mut depth = vec![f32::NEG_INFINITY; SIZE * SIZE];
        let mut points = Vec::with_capacity(count);
        const VIEWS: usize = 32;
        for i in 0..VIEWS {
            let y = (i as f32 + 0.5) * 2.0 / VIEWS as f32 - 1.0;
            let r = (1.0 - y * y).sqrt();
            let (sin, cos) = (i as f32 * 2.3999631).sin_cos();
            let view = Vec3::new(r * cos, y, r * sin);
            let u = view.any_orthonormal_vector();
            let v = view.cross(u);
            points.clear();
            depth.fill(f32::NEG_INFINITY);
            for s in &surfaces {
                let start = points.len();
                points.extend(s.positions.iter().map(|p| {
                    let p = Vec3::from(*p) + Vec3::Y * 0.06;
                    Vec3::new(
                        u.dot(p) * 600.0 + 128.0,
                        v.dot(p) * 600.0 + 128.0,
                        view.dot(p),
                    )
                }));
                for tri in s.indices.as_chunks::<3>().0 {
                    raster(&mut depth, tri.map(|i| points[start + i as usize]));
                }
            }
            for (j, (p, n)) in points
                .iter()
                .zip(surfaces.iter().flat_map(|s| &s.normals))
                .enumerate()
            {
                let w = view.dot(Vec3::from(*n));
                if w <= 0.0 {
                    continue;
                }
                weight[j] += w;
                let x = p.x.round() as i32;
                let y = p.y.round() as i32;
                if (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) {
                    let gap = depth[y as usize * SIZE + x as usize] - p.z;
                    blocked[j] += w * ((gap * w - 0.001) / 0.002).clamp(0.0, 1.0);
                }
            }
        }
        let mut shade = blocked.iter().zip(weight).map(|(b, w)| b / w.max(0.001));
        for (part, s, warmth) in [
            (&mut face, &surfaces[0], Vec3::new(0.74, 0.88, 0.91)),
            (&mut suit, &surfaces[1], Vec3::splat(0.95)),
        ] {
            part.tint = s
                .positions
                .iter()
                .map(|p| {
                    let fade = ((p[1] + 0.26) * 18.0).clamp(0.0, 1.0);
                    Vec3::ONE - warmth * shade.next().unwrap() * fade
                })
                .collect();
        }
        (face, suit)
    }
}

const SIZE: usize = 256;

fn raster(depth: &mut [f32], [a, b, c]: [Vec3; 3]) {
    let lo = a.min(b).min(c).ceil().max(Vec3::ZERO).as_ivec3();
    let hi = a
        .max(b)
        .max(c)
        .floor()
        .min(Vec3::splat((SIZE - 1) as f32))
        .as_ivec3();
    let (u, v) = (b - a, c - a);
    let det = u.truncate().perp_dot(v.truncate());
    if det.abs() < 1e-6 {
        return;
    }
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let d = Vec2::new(x as f32, y as f32) - a.truncate();
            let s = d.perp_dot(v.truncate()) / det;
            let t = u.truncate().perp_dot(d) / det;
            if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
                let z = &mut depth[y as usize * SIZE + x as usize];
                *z = z.max(a.z + s * u.z + t * v.z);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(z: f32) -> Shape {
        Shape {
            positions: vec![
                [-0.03, -0.03, z],
                [0.03, -0.03, z],
                [0.03, 0.03, z],
                [-0.03, 0.03, z],
            ],
            normals: vec![[0., 0., 1.]; 4],
            tangents: vec![[1., 0., 0., 1.]; 4],
            uvs: vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            colors: vec![[1.; 4]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        }
    }

    #[test]
    fn shared_edges_keep_the_same_midpoint_through_motion() {
        let surface = Portrait::new(&square(0.0));
        let s = surface.apply(square(0.01));
        assert_eq!(s.indices.len(), 24);
        assert_eq!(s.positions.len(), 9);
        let center = s
            .positions
            .iter()
            .position(|p| *p == [0., 0., 0.01])
            .unwrap();
        assert_eq!(s.uvs[center], [0.5, 0.5]);
        assert_eq!(
            s.indices.iter().filter(|i| **i as usize == center).count(),
            6
        );
    }

    #[test]
    fn curves_round_the_chin_but_stay_under_the_hairline() {
        for y in [-0.065, 0.072] {
            let mut s = square(0.0);
            for (p, n) in s.positions.iter_mut().zip(&mut s.normals) {
                p[1] += y;
                *n = [0.6 * p[0].signum(), 0.0, 0.8];
            }
            let rounded = Portrait::new(&s).apply(s);
            let i = rounded.uvs.iter().position(|uv| *uv == [0.5, 0.5]).unwrap();
            assert_eq!(rounded.positions[i][2] > 0.0, y < 0.0);
        }
    }

    #[test]
    fn collar_shades_the_skin_behind_it_but_keeps_its_own_color() {
        let (skin, collar) = Portrait::pair(square(0.0), square(0.006));
        assert!(skin.tint.iter().any(|v| v.y < 0.4 && v.x > v.y));
        assert!(collar.tint.iter().all(|v| *v == Vec3::ONE));
    }
}
