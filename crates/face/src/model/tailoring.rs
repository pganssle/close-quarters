//! Folds and bound fabric edges for the close-up garment.
use super::{Shape, smoothstep};
use glam::{Vec3, Vec4};
use std::collections::HashMap;

pub struct Tailoring {
    folds: Vec<(usize, f32, Vec3)>,
    hems: Vec<[usize; 2]>,
    directions: Vec<[Vec3; 2]>,
    radius: f32,
}

// Folds fan out from the neck and the front of the shoulder. Sample in the
// rest pose so creases follow the cloth instead of sliding during movement.
fn height(p: Vec3) -> f32 {
    let x = p.x.abs();
    let y = p.y + 0.005 * p.x.signum();
    let neck = smoothstep(0.035, 0.080, x);
    let shoulder = smoothstep(0.23, 0.16, x);
    let fade = smoothstep(-0.36, -0.23, y) * smoothstep(-0.085, -0.145, y);
    let drape = (x * 139.0 + 39.0 * y + 1.2 * (y * 33.0).sin()).sin();
    let crease = (x * 85.0 - y * 178.0 + 0.7 * (x * 55.0).cos()).sin();
    neck * shoulder * fade * smoothstep(-0.025, 0.04, p.z) * (0.0028 * drape + 0.0018 * crease)
}

impl Tailoring {
    pub fn new(rest: &Shape, outfit: usize) -> Self {
        let mut folds = Vec::new();
        let mut counts = HashMap::new();
        // UV seams duplicate vertices. Count edges by position to distinguish
        // those seams from an actual opening along a collar or lapel.
        let point = |i: usize| rest.positions[i].map(|v| (v * 100000.0).round() as i32);
        let key = |a: usize, b: usize| {
            let mut edge = [a, b].map(point);
            edge.sort_unstable();
            edge
        };
        let mut candidates = Vec::new();
        for t in rest.indices.as_chunks::<3>().0 {
            for i in 0..3 {
                let [a, b] = [t[i] as usize, t[(i + 1) % 3] as usize];
                if rest.positions[a][1].min(rest.positions[b][1]) < -0.34 {
                    continue;
                }
                *counts.entry(key(a, b)).or_insert(0) += 1;
                candidates.push([a, b]);
            }
        }
        let hems: Vec<_> = candidates
            .into_iter()
            .filter(|&[a, b]| counts[&key(a, b)] == 1)
            .collect();
        // Use the same direction on both sides of each corner, including
        // where the collar crosses a texture seam.
        let mut joins = HashMap::new();
        for &[a, b] in &hems {
            let along = (Vec3::from(rest.positions[b]) - Vec3::from(rest.positions[a]))
                .normalize_or(Vec3::X);
            for i in [a, b] {
                *joins.entry(point(i)).or_insert(Vec3::ZERO) += along;
            }
        }
        let directions = hems
            .iter()
            .map(|edge| edge.map(|i| joins[&point(i)].normalize_or(Vec3::X)))
            .collect();
        for (i, &pos) in rest.positions.iter().enumerate() {
            let p = Vec3::from(pos);
            if p.y < -0.36 || p.z < -0.025 {
                continue;
            }
            let scale = [1.0, 0.82, 0.95, 1.1, 0.86, 0.58][outfit];
            let slope = |axis| (height(p + axis * 0.001) - height(p - axis * 0.001)) * 500.0;
            let gradient = Vec3::new(slope(Vec3::X), slope(Vec3::Y), slope(Vec3::Z));
            folds.push((i, scale * height(p), scale * gradient));
        }
        Self {
            directions,
            folds,
            hems,
            radius: [0.0026, 0.0013, 0.0016, 0.0024, 0.002, 0.0016][outfit],
        }
    }

    pub fn apply(&self, mut cloth: Shape) -> Shape {
        for &(i, h, gradient) in &self.folds {
            let n = Vec3::from(cloth.normals[i]);
            cloth.positions[i] = (Vec3::from(cloth.positions[i]) + h * n).to_array();
            cloth.normals[i] = (n - gradient.reject_from_normalized(n))
                .normalize_or(n)
                .to_array();
        }
        // Wrap a half-round binding from the face of the cloth to its back.
        for (edge, directions) in self.hems.iter().zip(&self.directions) {
            let start = cloth.positions.len() as u32;
            for (row, (sin, cos)) in [(0., 1.), (0.866, 0.5), (0.866, -0.5), (0., -1.)]
                .into_iter()
                .enumerate()
            {
                for (&i, &along) in edge.iter().zip(directions) {
                    let n = Vec3::from(cloth.normals[i]);
                    let along = along
                        .reject_from_normalized(n)
                        .normalize_or(n.any_orthonormal_vector());
                    let side = along.cross(n).normalize_or(n.any_orthonormal_vector());
                    let out = n * cos + side * sin;
                    let p = Vec3::from(cloth.positions[i]) + self.radius * (out - 0.7 * n);
                    cloth.positions.push(p.to_array());
                    cloth.normals.push(out.to_array());
                    cloth.uvs.push(cloth.uvs[i]);
                    cloth.tangents.push(along.extend(1.).to_array());
                    let c = Vec4::from(cloth.colors[i]);
                    cloth.colors.push(
                        (c.truncate() * [1.12, 0.93, 0.59, 0.4][row])
                            .extend(c.w)
                            .to_array(),
                    );
                }
                if row > 0 {
                    let j = start + row as u32 * 2;
                    cloth.indices.extend([j - 2, j, j - 1, j - 1, j, j + 1]);
                }
            }
        }
        cloth
    }
}
