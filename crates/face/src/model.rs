//! Turns a [`Look`] and an [`Expression`] into triangles.
//!
//! The people come from MakeHuman, packed by `assets/source/people.py`. All
//! of them share one base mesh. A look is a blend of a few shapes of that
//! mesh, an expression pushes some of its vertices around, and hair, brows and
//! clothes hang on it, so that they follow along by themselves.

use crate::{Expression, Look, look::srgb};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

const SEXES: usize = 2;
const AGES: usize = 2;
const HERITAGES: usize = 3;
const BONES: usize = 16;
const EXPRESSIONS: usize = 23;
const FEATURES: usize = 14;
pub const HAIRSTYLES: usize = 10;
pub const BROWS: usize = 6;
pub const OUTFITS: usize = 6;

/// Where MakeHuman's coordinates have the middle of the head, in decimetres.
const ORIGIN: Vec3 = Vec3::new(0.0, 7.17, 0.55);
/// Where the middle between the eyes goes, in metres.
pub const EYES_AT: Vec3 = Vec3::new(0.0, 0.012, 0.072);

/// Bones by index, as listed in `people.py`.
mod bone {
    pub const CHEST: usize = 1;
    pub const NECK: usize = 2;
    pub const HEAD: usize = 3;
    pub const UPPER_ARM: usize = 4;
    pub const LOWER_ARM: usize = 6;
    pub const HAND: usize = 8;
    pub const UPPER_LEG: usize = 10;
    pub const LOWER_LEG: usize = 12;
    pub const FOOT: usize = 14;
    /// Not a bone, but the middle of an eye.
    pub const EYE: usize = 16;
}
const PARENTS: [usize; BONES] = [0, 0, 1, 2, 1, 1, 4, 5, 6, 7, 0, 0, 10, 11, 12, 13];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Hair(usize),
    Brows(usize),
    Outfit(usize),
    Shoes,
    Lashes,
    Teeth,
    Tongue,
}

impl Item {
    fn index(self) -> usize {
        const FIXED: usize = HAIRSTYLES + BROWS + OUTFITS;
        match self {
            Self::Hair(i) => i,
            Self::Brows(i) => HAIRSTYLES + i,
            Self::Outfit(i) => HAIRSTYLES + BROWS + i,
            Self::Shoes => FIXED,
            Self::Lashes => FIXED + 1,
            Self::Teeth => FIXED + 2,
            Self::Tongue => FIXED + 3,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tangents: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    /// Linear RGBA, multiplied with the texture.
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

struct Morph {
    at: Vec<u16>,
    by: Vec<Vec3>,
}

struct Corners {
    vertices: Vec<u16>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<u16>,
}

struct Piece {
    refs: Vec<[u16; 3]>,
    weights: Vec<Vec3>,
    offsets: Vec<Vec3>,
    scale_refs: [[u16; 2]; 3],
    scale_sizes: Vec3,
    corners: Corners,
}

/// Everything people are made of.
pub struct Kit {
    vertices: usize,
    shapes: Vec<Vec<Vec3>>,
    expressions: Vec<Morph>,
    features: Vec<Morph>,
    bones: Vec<[u8; 4]>,
    bone_weights: Vec<[f32; 4]>,
    skin: Corners,
    hidden: Vec<Vec<u16>>,
    pieces: Vec<Piece>,
    /// An average person, for finding places on the face.
    average: Vec<Vec3>,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn array<const N: usize, T>(&mut self, read: impl Fn([u8; N]) -> T) -> Vec<T> {
        let (count, rest) = self.0.split_at(4);
        let count = u32::from_le_bytes(count.try_into().expect("four bytes")) as usize;
        let (values, rest) = rest.split_at(count * N);
        self.0 = &rest[(count * N).wrapping_neg() % 4..];
        values
            .as_chunks()
            .0
            .iter()
            .map(|chunk| read(*chunk))
            .collect()
    }

    fn numbers(&mut self) -> Vec<u16> {
        self.array(u16::from_le_bytes)
    }
}

fn vectors(reader: &mut Reader, scale: f32) -> Vec<Vec3> {
    let numbers = reader.array(|b| i16::from_le_bytes(b) as f32 / scale);
    triples(&numbers)
}

fn triples(numbers: &[f32]) -> Vec<Vec3> {
    numbers
        .as_chunks::<3>()
        .0
        .iter()
        .map(|v| Vec3::from(*v))
        .collect()
}

fn corners(reader: &mut Reader) -> Corners {
    let vertices = reader.numbers();
    let uvs = reader.array(|b| i16::from_le_bytes(b) as f32 / 16384.0);
    Corners {
        vertices,
        uvs: uvs.as_chunks::<2>().0.to_vec(),
        triangles: reader.numbers(),
    }
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bump(at: Vec2, center: Vec2, size: Vec2) -> f32 {
    (-((at - center) / size).length_squared()).exp()
}

fn mirrored(at: Vec2, center: Vec2, size: Vec2) -> f32 {
    bump(Vec2::new(at.x.abs(), at.y), center, size)
}

/// Where every bone has moved, as a rotation around a joint and the place the
/// joint went to.
type Rig = [(Quat, Vec3, Vec3); BONES];

/// How a body is held.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stance {
    /// 0..1 through a pair of steps, or `None` when standing.
    pub step: Option<f32>,
}

impl Kit {
    /// Reads `people.bin`.
    pub fn load(bytes: &[u8]) -> Self {
        let mut r = Reader(bytes);
        let sizes = r.array(u32::from_le_bytes);
        let vertices = sizes[0] as usize;
        let shapes: Vec<Vec<Vec3>> = (0..SEXES * AGES * HERITAGES)
            .map(|_| {
                let shape = vectors(&mut r, 3000.0);
                shape.into_iter().map(|v| (v - ORIGIN) * 0.1).collect()
            })
            .collect();
        let morph = |r: &mut Reader| Morph {
            at: r.numbers(),
            by: vectors(r, 100_000.0),
        };
        let expressions = (0..EXPRESSIONS).map(|_| morph(&mut r)).collect();
        let features = (0..FEATURES).map(|_| morph(&mut r)).collect();
        let bones = r.array(u8::from_le_bytes).as_chunks::<4>().0.to_vec();
        let shares = r.array(|b| u8::from_le_bytes(b) as f32 / 255.0);
        let bone_weights = shares.as_chunks::<4>().0.to_vec();
        let skin = corners(&mut r);
        let hidden = (0..OUTFITS).map(|_| r.numbers()).collect();
        let pieces = (0..HAIRSTYLES + BROWS + OUTFITS + 4)
            .map(|_| {
                let refs = r.numbers().as_chunks::<3>().0.to_vec();
                let weights = triples(&r.array(f32::from_le_bytes));
                let offsets = triples(&r.array(f32::from_le_bytes));
                let pairs = r.numbers();
                let sizes = r.array(f32::from_le_bytes);
                Piece {
                    refs,
                    weights,
                    offsets,
                    scale_refs: [0, 2, 4].map(|i| [pairs[i], pairs[i + 1]]),
                    scale_sizes: Vec3::from_slice(&sizes),
                    corners: corners(&mut r),
                }
            })
            .collect();
        assert!(r.0.is_empty(), "people.bin does not fit this program");
        let mut average = shapes[0].clone();
        align(&mut average, vertices);
        Self {
            vertices,
            shapes,
            expressions,
            features,
            bones,
            bone_weights,
            skin,
            hidden,
            pieces,
            average,
        }
    }

    /// The base mesh and joints of a person with a relaxed face.
    pub fn person(&self, look: &Look) -> Vec<Vec3> {
        let feminine = look.sex as f32 / 4.0;
        let old = [0.0, 0.3, 0.62, 1.0][look.age as usize];
        let heritage = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.5, 0.5, 0.0],
            [0.5, 0.0, 0.5],
            [0.0, 0.5, 0.5],
        ][look.features as usize];
        let mut person = vec![Vec3::ZERO; self.shapes[0].len()];
        for (i, shape) in self.shapes.iter().enumerate() {
            let sex = [1.0 - feminine, feminine][i / (AGES * HERITAGES)];
            let age = [1.0 - old, old][i / HERITAGES % AGES];
            let share = sex * age * heritage[i % HERITAGES];
            if share > 0.0 {
                for (sum, v) in std::iter::zip(&mut person, shape) {
                    *sum += *v * share;
                }
            }
        }
        let mut feature = |i: usize, amount: f32| add(&mut person, &self.features[i], amount);
        if look.face > 0 {
            feature(
                look.face as usize - 1,
                if look.face <= 4 { 0.6 } else { 0.7 },
            );
        }
        if look.nose > 0 {
            feature(look.nose as usize + 6, 0.55);
        }
        if look.lips > 0 {
            feature(look.lips as usize + 11, 0.6);
        }
        align(&mut person, self.vertices);
        person
    }

    /// Moves a person's face and head.
    pub fn express(&self, person: &[Vec3], pose: &Expression, out: &mut Vec<Vec3>) {
        out.clear();
        out.extend_from_slice(person);
        let up = pose.brow_raise.max(Vec2::ZERO);
        let down = (-pose.brow_raise).max(Vec2::ZERO);
        let anger = pose.brow_anger.max(0.0);
        let worry = (-pose.brow_anger).max(0.0);
        let shut = (1.0 - pose.lids).clamp(0.0, 1.0).powf(1.6);
        let wide = ((pose.lids - 1.0) * 2.6).clamp(0.0, 1.2);
        // Fully shut lids can't be squeezed any further.
        let squint = pose.squint * (1.0 - shut);
        let smile = pose.smile.max(0.0);
        let frown = (-pose.smile).max(0.0);
        let teeth = pose.teeth;
        let amounts: [f32; EXPRESSIONS] = [
            up.x,
            up.y,
            (down.x + anger).min(1.3),
            (down.y + anger).min(1.3),
            worry * 1.1,
            worry * 1.1,
            shut,
            shut,
            wide,
            wide,
            squint * 0.42,
            squint * 0.42,
            pose.mouth_open,
            pose.mouth_width.max(0.0) * 0.7,
            (-pose.mouth_width).max(0.0) * 0.7,
            0.0, // The smile, see below.
            frown * 0.9,
            teeth * 0.75,
            teeth * 0.75,
            anger * 0.8,
            anger * 0.5 + teeth * 0.4,
            anger * 0.5 + teeth * 0.4,
            (teeth * 0.6 + pose.squint * 0.3).min(1.0),
        ];
        for (morph, amount) in std::iter::zip(&self.expressions, amounts) {
            if amount > 0.001 {
                add(out, morph, amount);
            }
        }
        // Each corner of the mouth can go up by itself.
        const SMILE: usize = 15;
        let left = smile + pose.smirk.max(0.0) * 0.9;
        let right = smile + (-pose.smirk).max(0.0) * 0.9;
        if left + right > 0.001 {
            let morph = &self.expressions[SMILE];
            for (at, by) in std::iter::zip(&morph.at, &morph.by) {
                let side = smoothstep(-0.018, 0.018, person[*at as usize].x);
                out[*at as usize] += *by * (right + (left - right) * side);
            }
        }

        let turn = Quat::from_euler(glam::EulerRot::YXZ, pose.head.x, -pose.head.y, -pose.head.z);
        let joint = |bone: usize| person[self.vertices + bone];
        let mut rig = std::array::from_fn(|bone| (Quat::IDENTITY, joint(bone), joint(bone)));
        let half = Quat::IDENTITY.slerp(turn, 0.45);
        rig[bone::NECK] = (
            half,
            joint(bone::NECK),
            joint(bone::NECK) + pose.shake * 0.4,
        );
        let head = joint(bone::NECK) + half * (joint(bone::HEAD) - joint(bone::NECK));
        rig[bone::HEAD] = (turn, joint(bone::HEAD), head + pose.shake);
        self.bend(out, &rig);
    }

    fn bend(&self, mesh: &mut [Vec3], rig: &Rig) {
        let moved = |bone: usize, v: Vec3| {
            let (turn, from, to) = rig[bone];
            to + turn * (v - from)
        };
        for (i, v) in mesh[..self.vertices].iter_mut().enumerate() {
            let old = *v;
            *v = std::iter::zip(self.bones[i], self.bone_weights[i])
                .map(|(bone, weight)| moved(bone as usize, old) * weight)
                .sum();
        }
        for i in 0..BONES {
            mesh[self.vertices + i] = rig[i].2;
        }
        for i in bone::EYE..bone::EYE + 2 {
            mesh[self.vertices + i] = moved(bone::HEAD, mesh[self.vertices + i]);
        }
    }

    /// Makes a person stand or walk with a gun held out in front.
    pub fn stand(&self, person: &[Vec3], stance: Stance) -> Vec<Vec3> {
        let joint = |bone: usize| person[self.vertices + bone];
        let mut rig: Rig = std::array::from_fn(|b| (Quat::IDENTITY, joint(b), joint(b)));
        let mut aim = |bone: usize, child: usize, towards: Vec3| {
            let along = (joint(child) - joint(bone)).normalize();
            let turn = Quat::from_rotation_arc(along, towards.normalize());
            rig[bone].0 = turn;
        };
        // Left limbs come first, and the avatar's left is +x.
        aim(
            bone::UPPER_ARM,
            bone::LOWER_ARM,
            Vec3::new(0.05, -0.75, 0.55),
        );
        aim(
            bone::UPPER_ARM + 1,
            bone::LOWER_ARM + 1,
            Vec3::new(-0.12, -0.9, 0.15),
        );
        aim(bone::LOWER_ARM, bone::HAND, Vec3::new(-0.42, 0.22, 0.85));
        aim(
            bone::LOWER_ARM + 1,
            bone::HAND + 1,
            Vec3::new(0.32, 0.25, 0.85),
        );
        for side in 0..2 {
            let (swing, knee) = stance.step.map_or((0.04, 0.08), |step| {
                let phase = (step + side as f32 * 0.5) * TAU;
                (phase.sin() * 0.5, 0.18 + (phase.cos().max(0.0)) * 0.75)
            });
            let leg = |angle: f32| {
                let out = if side == 0 { 0.06 } else { -0.06 };
                Vec3::new(out, -angle.cos(), angle.sin())
            };
            aim(bone::UPPER_LEG + side, bone::LOWER_LEG + side, leg(swing));
            aim(bone::LOWER_LEG + side, bone::FOOT + side, leg(swing - knee));
        }
        for side in 0..2 {
            rig[bone::HAND + side].0 = rig[bone::LOWER_ARM + side].0;
            rig[bone::FOOT + side].0 = Quat::IDENTITY.slerp(rig[bone::LOWER_LEG + side].0, 0.5);
        }
        for b in bone::CHEST..BONES {
            let (turn, from, to) = rig[PARENTS[b]];
            rig[b].2 = to + turn * (joint(b) - from);
        }
        let mut body = person.to_vec();
        self.bend(&mut body, &rig);
        body
    }

    /// The middle of the left or right eye.
    pub fn eye(&self, mesh: &[Vec3], left: bool) -> Vec3 {
        mesh[self.vertices + bone::EYE + usize::from(!left)]
    }

    pub fn right_hand(&self, mesh: &[Vec3]) -> Vec3 {
        mesh[self.vertices + bone::HAND + 1]
    }

    /// How far below the eyes the ground is.
    pub fn eye_height(&self, person: &[Vec3]) -> f32 {
        let lowest = person[..self.vertices].iter().map(|v| v.y);
        EYES_AT.y - lowest.fold(f32::INFINITY, f32::min)
    }

    /// The skin that an outfit leaves bare, either above or below a height on
    /// an average person.
    pub fn bare_skin(&self, outfit: usize, height: f32, above: bool) -> Cut {
        let hidden = &self.hidden[outfit];
        Cut::new(&self.skin, |triangle| {
            let high = |v: &u16| self.average[*v as usize].y > height;
            triangle.iter().all(|v| hidden.binary_search(v).is_err())
                && triangle.iter().all(high) == above
        })
    }

    pub fn cut(&self, item: Item, floor: f32) -> Cut {
        let piece = &self.pieces[item.index()];
        let average = fit(piece, &self.average);
        Cut::new(&piece.corners, |triangle| {
            triangle.iter().all(|v| average[*v as usize].y > floor)
        })
    }

    /// Half the width of a person's head at the ears.
    pub fn half_width(&self, mesh: &[Vec3]) -> f32 {
        let beside = |v: &&u16| {
            let p = self.average[**v as usize];
            (0.0..0.03).contains(&(p.y - EYES_AT.y)) && p.z < 0.03
        };
        let vertices = self.skin.vertices.iter().filter(beside);
        vertices.fold(0.0, |widest, v| widest.max(mesh[*v as usize].x))
    }

    /// The part of the skin that grows a beard.
    pub fn beard_skin(&self, style: u8) -> Cut {
        Cut::new(&self.skin, |triangle| {
            let grows = |v: &u16| beard_density(self.average[*v as usize], style) > 0.02;
            triangle.iter().any(grows)
        })
    }

    /// Where the skin around a hairstyle grows short hairs. Without them,
    /// the hair would end in a hard edge, like that of a wig.
    pub fn hairline(&self, hair: Item, mesh: &[Vec3]) -> Hairline {
        let piece = &self.pieces[hair.index()];
        let strands = fit(piece, mesh);
        let near: Vec<Vec3> = piece
            .corners
            .triangles
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|t| {
                let [a, b, c] = t.map(|i| strands[piece.corners.vertices[i as usize] as usize]);
                [a, (a + b) / 2.0, (b + c) / 2.0, (c + a) / 2.0]
            })
            .collect();
        let mut density = vec![0.0; self.average.len()];
        for v in &self.skin.vertices {
            let v = *v as usize;
            let grows = scalp(self.average[v]);
            if grows > 0.0 && density[v] == 0.0 {
                let distance = near
                    .iter()
                    .map(|p| p.distance_squared(mesh[v]))
                    .fold(f32::INFINITY, f32::min)
                    .sqrt();
                density[v] = grows * smoothstep(0.015, 0.003, distance);
            }
        }
        let cut = Cut::new(&self.skin, |triangle| {
            triangle.iter().any(|v| density[*v as usize] > 0.02)
        });
        let density = cut.vertices.iter().map(|v| density[*v as usize]).collect();
        Hairline { cut, density }
    }

    pub fn short_hairs(&self, line: &Hairline, mesh: &[Vec3], color: Vec3) -> Shape {
        const LAYERS: usize = 6;
        const LENGTH: f32 = 0.005;
        let base = line.cut.shape(|v| mesh[v as usize]);
        let mut shape = Shape::default();
        for layer in 0..LAYERS {
            let out = (layer + 1) as f32 / LAYERS as f32;
            let first = shape.positions.len() as u32;
            for (i, corner) in line.cut.corners.iter().enumerate() {
                let density = line.density[*corner as usize];
                let normal = Vec3::from(base.normals[i]);
                // Combed back.
                let lean = Vec3::new(0.0, 0.5, -0.9) * out;
                let grow = LENGTH * density * out;
                let p = Vec3::from(base.positions[i]) + (normal * 0.6 + lean) * grow;
                shape.positions.push((p + normal * 0.0002).to_array());
                let [u, v] = base.uvs[i];
                shape.uvs.push([u * 12.0, v * 28.5]);
                shape.colors.push(
                    (color * 0.75)
                        .extend(density * (2.4 - out * 1.4))
                        .to_array(),
                );
            }
            shape.normals.extend_from_slice(&base.normals);
            shape.tangents.extend_from_slice(&base.tangents);
            shape.indices.extend(base.indices.iter().map(|i| i + first));
        }
        shape
    }

    /// An item as worn on the given mesh.
    pub fn worn(&self, item: Item, cut: &Cut, mesh: &[Vec3]) -> Shape {
        let piece = &self.pieces[item.index()];
        let scale = piece.scale(mesh);
        cut.shape(|v| piece.place(v as usize, scale, mesh))
    }

    pub fn skin(&self, cut: &Cut, mesh: &[Vec3], pose: &Expression) -> Shape {
        let mut shape = cut.shape(|v| mesh[v as usize]);
        shape.colors.clear();
        shape.colors.extend(cut.corners.iter().map(|corner| {
            let v = cut.vertices[*corner as usize];
            complexion(self.average[v as usize], pose)
                .extend(1.0)
                .to_array()
        }));
        shape
    }

    /// Layers of skin that each show a cross section of the hairs.
    pub fn beard(&self, cut: &Cut, mesh: &[Vec3], style: u8, color: Vec3) -> Shape {
        let base = cut.shape(|v| mesh[v as usize]);
        let (layers, length) = [
            (0, 0.0),
            (2, 0.0008),
            (10, 0.0055),
            (10, 0.0060),
            (10, 0.0050),
            (14, 0.0130),
        ][style as usize];
        let mut shape = Shape::default();
        for layer in 0..layers {
            let out = (layer + 1) as f32 / layers as f32;
            let first = shape.positions.len() as u32;
            for (i, corner) in cut.corners.iter().enumerate() {
                let place = self.average[cut.vertices[*corner as usize] as usize];
                let density = beard_density(place, style);
                let normal = Vec3::from(base.normals[i]);
                let grow = length * density.sqrt() * out;
                let p = Vec3::from(base.positions[i]) + normal * grow - Vec3::Y * grow * out * 0.9;
                shape.positions.push(p.to_array());
                let [u, v] = base.uvs[i];
                shape.uvs.push([u * 12.0, v * 28.5]);
                let shade = color * (0.6 + 0.5 * out);
                shape
                    .colors
                    .push(shade.extend(density * (1.7 - out * 0.95)).to_array());
            }
            shape.normals.extend_from_slice(&base.normals);
            shape.tangents.extend_from_slice(&base.tangents);
            shape.indices.extend(base.indices.iter().map(|i| i + first));
        }
        shape
    }

    /// Drops of sweat, as positions on the skin and radii.
    pub fn sweat(
        &self,
        mesh: &[Vec3],
        pose: &Expression,
        time: f32,
    ) -> impl Iterator<Item = (Vec3, f32)> {
        const DROPS: [(f32, f32, f32); 6] = [
            (0.040, 0.060, 0.0),
            (-0.024, 0.066, 0.37),
            (0.010, 0.064, 0.71),
            (-0.046, 0.052, 0.55),
            (0.060, 0.008, 0.2),
            (-0.061, 0.004, 0.86),
        ];
        let count = (pose.sweat * DROPS.len() as f32).ceil() as usize;
        DROPS.into_iter().take(count).map(move |(x, y, phase)| {
            let cycle = (time * 0.35 + phase).fract();
            // Beads swell in place, then run.
            let run = smoothstep(0.5, 1.0, cycle);
            let from = mesh[self.nearest(Vec2::new(x, y))];
            let to = mesh[self.nearest(Vec2::new(x, y - 0.03))];
            let size = 0.0019 * smoothstep(0.0, 0.3, cycle) * (1.0 - smoothstep(0.92, 1.0, cycle));
            (from.lerp(to, run), size)
        })
    }

    /// The vertex on the front of an average face closest to a point.
    fn nearest(&self, at: Vec2) -> usize {
        let distance = |v: &u16| {
            let p = self.average[*v as usize];
            // Prefers the lips to the gums behind them.
            p.truncate().distance_squared(at) - p.z * 0.001
        };
        let closest = self
            .skin
            .vertices
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        closest.map_or(0, |v| *v as usize)
    }
}

/// Moves a mesh so that its eyes are where they belong. The joints come after
/// the given number of vertices.
fn align(mesh: &mut [Vec3], vertices: usize) {
    let eyes = mesh[vertices + bone::EYE..].iter().sum::<Vec3>() / 2.0;
    for v in mesh {
        *v += EYES_AT - eyes;
    }
}

fn add(mesh: &mut [Vec3], morph: &Morph, amount: f32) {
    for (at, by) in std::iter::zip(&morph.at, &morph.by) {
        mesh[*at as usize] += *by * amount;
    }
}

fn fit(piece: &Piece, mesh: &[Vec3]) -> Vec<Vec3> {
    let scale = piece.scale(mesh);
    (0..piece.refs.len())
        .map(|v| piece.place(v, scale, mesh))
        .collect()
}

impl Piece {
    fn scale(&self, mesh: &[Vec3]) -> Vec3 {
        let size = |axis: usize| {
            let [a, b] = self.scale_refs[axis].map(|v| mesh[v as usize][axis]);
            (a - b).abs()
        };
        Vec3::new(size(0), size(1), size(2)) / self.scale_sizes
    }

    fn place(&self, v: usize, scale: Vec3, mesh: &[Vec3]) -> Vec3 {
        let [a, b, c] = self.refs[v].map(|r| mesh[r as usize]);
        let w = self.weights[v];
        a * w.x + b * w.y + c * w.z + self.offsets[v] * scale
    }
}

/// The skin at the edge of a hairstyle.
pub struct Hairline {
    cut: Cut,
    /// How much grows at each of the cut's vertices, 0..1.
    density: Vec<f32>,
}

/// The part of a mesh that is drawn.
pub struct Cut {
    /// Numbers of the vertices in the whole mesh.
    vertices: Vec<u16>,
    /// For every corner, an index into `vertices`.
    corners: Vec<u16>,
    uvs: Vec<[f32; 2]>,
    /// Indices into `corners`.
    triangles: Vec<u16>,
}

impl Cut {
    fn new(whole: &Corners, keep: impl Fn([u16; 3]) -> bool) -> Self {
        let mut cut = Self {
            vertices: Vec::new(),
            corners: Vec::new(),
            uvs: Vec::new(),
            triangles: Vec::new(),
        };
        const NEW: u16 = u16::MAX;
        let mut vertex_place =
            vec![NEW; whole.vertices.iter().max().map_or(0, |v| *v as usize + 1)];
        let mut corner_place = vec![NEW; whole.vertices.len()];
        for triangle in whole.triangles.as_chunks::<3>().0 {
            if !keep(triangle.map(|c| whole.vertices[c as usize])) {
                continue;
            }
            for corner in triangle.map(usize::from) {
                if corner_place[corner] == NEW {
                    let vertex = whole.vertices[corner];
                    let place = &mut vertex_place[vertex as usize];
                    if *place == NEW {
                        *place = cut.vertices.len() as u16;
                        cut.vertices.push(vertex);
                    }
                    corner_place[corner] = cut.corners.len() as u16;
                    cut.corners.push(*place);
                    cut.uvs.push(whole.uvs[corner]);
                }
                cut.triangles.push(corner_place[corner]);
            }
        }
        cut
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    fn shape(&self, place: impl Fn(u16) -> Vec3) -> Shape {
        let vertices: Vec<Vec3> = self.vertices.iter().map(|v| place(*v)).collect();
        // Normals belong to vertices and not to corners, or seams would show.
        let mut normals = vec![Vec3::ZERO; vertices.len()];
        let mut tangents = vec![Vec3::ZERO; self.corners.len()];
        for triangle in self.triangles.as_chunks::<3>().0 {
            let corners = triangle.map(usize::from);
            let ids = corners.map(|c| self.corners[c] as usize);
            let [a, b, c] = ids.map(|v| vertices[v]);
            let (ab, ac) = (b - a, c - a);
            let normal = ab.cross(ac);
            for v in ids {
                normals[v] += normal;
            }
            let [ua, ub, uc] = corners.map(|c| Vec2::from(self.uvs[c]));
            let (tb, tc) = (ub - ua, uc - ua);
            let area = tb.perp_dot(tc);
            if area.abs() > 1e-12 {
                let tangent = (ab * tc.y - ac * tb.y) * area.signum();
                for corner in corners {
                    tangents[corner] += tangent;
                }
            }
        }
        let normal = |corner: usize| normals[self.corners[corner] as usize].normalize_or(Vec3::Z);
        // Mirrored parts of a texture need the other handedness. Skins and
        // clothes are not mirrored.
        Shape {
            positions: self
                .corners
                .iter()
                .map(|v| vertices[*v as usize].to_array())
                .collect(),
            normals: (0..self.corners.len())
                .map(|c| normal(c).to_array())
                .collect(),
            tangents: (0..self.corners.len())
                .map(|c| {
                    let n = normal(c);
                    let t = tangents[c];
                    let flat = (t - n * n.dot(t)).normalize_or(n.any_orthonormal_vector());
                    flat.extend(1.0).to_array()
                })
                .collect(),
            uvs: self.uvs.clone(),
            colors: vec![[1.0; 4]; self.corners.len()],
            indices: self.triangles.iter().map(|i| *i as u32).collect(),
        }
    }
}

/// What a feeling does to the colour of the skin at a point of the face.
fn complexion(p: Vec3, pose: &Expression) -> Vec3 {
    let at = p.truncate();
    let front = smoothstep(0.0, 0.04, p.z);
    let mut color = Vec3::ONE;
    let mut blend = |to: Vec3, amount: f32| color *= Vec3::ONE.lerp(to, amount.clamp(0.0, 1.0));
    blend(Vec3::new(0.86, 0.93, 0.92), pose.pallor);
    let cheeks = mirrored(at, Vec2::new(0.043, -0.024), Vec2::new(0.024, 0.020));
    let nose = bump(at, Vec2::new(0.0, -0.022), Vec2::new(0.015, 0.013));
    let ears = smoothstep(0.066, 0.074, p.x.abs());
    let rosy = Vec3::new(1.02, 0.60, 0.55);
    blend(
        rosy,
        ((cheeks + nose * 0.8) * front + ears * 0.8) * pose.flush,
    );
    blend(rosy, pose.flush * 0.3 * front);
    let socket = mirrored(at, Vec2::new(0.031, 0.004), Vec2::new(0.022, 0.016));
    blend(
        Vec3::new(0.62, 0.52, 0.58),
        socket * front * pose.pallor * 0.8,
    );
    let bruise = bump(at, Vec2::new(-0.036, -0.004), Vec2::new(0.022, 0.017));
    blend(
        Vec3::new(0.42, 0.22, 0.42),
        bruise * front * smoothstep(0.25, 0.6, pose.blood) * 0.95,
    );
    color
}

/// Whether a point on an average head can have hair, 0..1.
fn scalp(p: Vec3) -> f32 {
    let x = p.x.abs();
    let temples = smoothstep(0.045, 0.068, x);
    let back = smoothstep(-0.01, -0.05, p.z);
    let lowest = 0.045 - temples * 0.045 - back * 0.07;
    let ears = smoothstep(0.070, 0.076, x) * smoothstep(0.040, 0.030, p.y);
    smoothstep(lowest, lowest + 0.015, p.y) * (1.0 - ears)
}

/// Where hair grows on an average face, 0..1.
fn beard_density(p: Vec3, style: u8) -> f32 {
    let at = p.truncate();
    let x = at.x.abs();
    let front = smoothstep(-0.012, 0.012, p.z);
    let lips = smoothstep(
        1.0,
        0.75,
        ((at - Vec2::new(0.0, -0.0565)) / Vec2::new(0.029, 0.0095)).length(),
    );
    // The line from the sideburns down to the corners of the mouth.
    let cheek_line = -0.052 + smoothstep(0.034, 0.066, x) * 0.055;
    let jaw = smoothstep(cheek_line + 0.004, cheek_line - 0.006, at.y);
    let throat = smoothstep(-0.128, -0.112, at.y + (0.06 - p.z).max(0.0) * 0.25);
    let moustache = smoothstep(0.034, 0.026, x)
        * smoothstep(-0.0345, -0.0385, at.y + x * 0.12)
        * smoothstep(-0.064, -0.056, at.y);
    let chin = smoothstep(0.030, 0.022, x) * smoothstep(-0.060, -0.068, at.y) * throat;
    let around = smoothstep(0.022, 0.026, x)
        * smoothstep(0.036, 0.031, x)
        * smoothstep(-0.040, -0.046, at.y)
        * throat;
    let grows = match style {
        2 => moustache,
        3 => moustache.max(chin).max(around),
        1 | 4 | 5 => (jaw * throat).max(moustache),
        _ => 0.0,
    };
    let sparse = if style == 1 { 0.62 } else { 1.0 };
    (grows * front * (1.0 - lips)).clamp(0.0, 1.0) * sparse
}

/// Radius of an eyeball in metres.
pub const EYE_RADIUS: f32 = 0.0139;
/// Angle limit within which an eye can turn without showing its back.
pub const MAX_GAZE: f32 = 0.55;

/// An eyeball looking along +z, centred on the origin, to go with a photograph
/// of an eye from the front.
pub fn eyeball(pupil: f32, blood: f32) -> Shape {
    // Angle from the line of sight, and distance from the middle of the
    // photograph. The pupil grows by stretching the picture.
    let pupil = 0.17 * pupil;
    const IRIS: f32 = 0.47;
    let rings = [
        (0.0, 0.0),
        (pupil, 0.135),
        (pupil + (IRIS - pupil) * 0.33, 0.135 + 0.275 * 0.33),
        (pupil + (IRIS - pupil) * 0.66, 0.135 + 0.275 * 0.66),
        (IRIS, 0.41),
        (IRIS + 0.12, 0.47),
        (0.85, 0.62),
        (1.15, 0.78),
        (1.5, 0.92),
        (2.1, 0.94),
        (PI, 0.94),
    ];
    const AROUND: usize = 32;
    let red = Vec3::ONE.lerp(Vec3::new(0.95, 0.52, 0.48), (blood - 0.25).clamp(0.0, 0.7));
    let mut shape = Shape::default();
    for (ring, (angle, out)) in rings.into_iter().enumerate() {
        for i in 0..=AROUND {
            let (sin, cos) = (i as f32 / AROUND as f32 * TAU).sin_cos();
            let dir = Vec3::new(angle.sin() * cos, angle.sin() * sin, angle.cos());
            // The cornea bulges out over the iris.
            let bulge = 1.0 + 0.05 * smoothstep(IRIS + 0.1, 0.0, angle);
            shape.positions.push((dir * EYE_RADIUS * bulge).to_array());
            shape.normals.push(dir.to_array());
            shape.tangents.push([1.0, 0.0, 0.0, 1.0]);
            shape
                .uvs
                .push([0.5 + 0.5 * out * cos, 0.5 - 0.5 * out * sin]);
            let color = if angle > IRIS { red } else { Vec3::ONE };
            // Lids and lashes keep light from the upper part.
            let shade = 1.0 - 0.45 * smoothstep(0.25, 0.75, dir.y);
            shape.colors.push((color * shade).extend(1.0).to_array());
            if ring > 0 && i > 0 {
                let here = (ring * (AROUND + 1) + i) as u32;
                let inner = here - AROUND as u32 - 1;
                shape
                    .indices
                    .extend([inner - 1, here - 1, here, inner - 1, here, inner]);
            }
        }
    }
    shape
}

/// Height of the waist below the eyes, as a share of the eye height.
pub const WAIST: f32 = -0.38;

/// Trousers keep their own colour; `waist` is where they start.
pub fn dye(shape: &mut Shape, look: &Look, waist: f32) {
    let denim = srgb(0x4a5a73);
    let shirt = look.outfit_rgb();
    // Overalls and suits are all of one colour.
    let split = look.outfit < 4;
    for (color, position) in std::iter::zip(&mut shape.colors, &shape.positions) {
        let dye = if split && position[1] < waist {
            denim
        } else {
            shirt
        };
        *color = dye.extend(1.0).to_array();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kit() -> Kit {
        Kit::load(include_bytes!("../../../assets/people/people.bin"))
    }

    fn mouth_gap(kit: &Kit, person: &[Vec3], pose: Expression) -> f32 {
        let mut mesh = Vec::new();
        kit.express(person, &pose, &mut mesh);
        let chin = mesh[kit.nearest(Vec2::new(0.0, -0.095))];
        let nose = mesh[kit.nearest(Vec2::new(0.0, -0.022))];
        nose.y - chin.y
    }

    #[test]
    fn everyone_has_their_eyes_in_the_same_place() {
        let kit = kit();
        for seed in 0..40 {
            let person = kit.person(&Look::random(seed));
            let middle = (kit.eye(&person, true) + kit.eye(&person, false)) / 2.0;
            assert!(middle.distance(EYES_AT) < 1e-5);
            assert!(kit.eye(&person, true).x > 0.02);
            let height = kit.eye_height(&person);
            assert!((1.3..1.8).contains(&height), "{height}");
        }
    }

    #[test]
    fn opening_the_mouth_lowers_the_chin() {
        let kit = kit();
        let person = kit.person(&Look::random(1));
        let calm = Expression::default();
        let shut = mouth_gap(&kit, &person, calm);
        let open = mouth_gap(
            &kit,
            &person,
            Expression {
                mouth_open: 1.0,
                ..calm
            },
        );
        assert!(open > shut + 0.01, "{shut} {open}");
    }

    #[test]
    fn turning_the_head_leaves_the_shoulders_alone() {
        let kit = kit();
        let person = kit.person(&Look::random(2));
        let mut turned = Vec::new();
        let pose = Expression {
            head: Vec3::new(0.4, 0.0, 0.0),
            ..Expression::default()
        };
        kit.express(&person, &pose, &mut turned);
        // Turning left moves the nose to the avatar's left, which is +x.
        let nose = kit.nearest(Vec2::new(0.0, -0.022));
        assert!(turned[nose].x > person[nose].x + 0.01);
        let hand = kit.vertices + bone::HAND;
        assert!(turned[hand].distance(person[hand]) < 1e-6);
    }

    #[test]
    fn everything_can_be_worn_by_everyone() {
        let kit = kit();
        let items = (0..HAIRSTYLES)
            .map(Item::Hair)
            .chain((0..BROWS).map(Item::Brows))
            .chain((0..OUTFITS).map(Item::Outfit))
            .chain([Item::Shoes, Item::Lashes, Item::Teeth, Item::Tongue]);
        let people: Vec<_> = (0..6).map(|seed| kit.person(&Look::random(seed))).collect();
        for item in items {
            let cut = kit.cut(item, f32::NEG_INFINITY);
            assert!(!cut.is_empty(), "{item:?}");
            for person in &people {
                let shape = kit.worn(item, &cut, person);
                let sane =
                    |v: &[f32; 3]| Vec3::from(*v).is_finite() && Vec3::from(*v).length() < 2.5;
                assert!(shape.positions.iter().all(sane), "{item:?}");
                assert!(shape.normals.iter().all(|n| Vec3::from(*n).is_normalized()));
            }
        }
    }

    #[test]
    fn beards_leave_the_lips_and_the_nose_free() {
        for style in 1..6 {
            assert!(beard_density(Vec3::new(0.0, -0.0565, 0.09), style) < 0.05);
            assert!(beard_density(Vec3::new(0.0, -0.022, 0.11), style) < 0.05);
        }
        assert!(beard_density(Vec3::new(0.0, -0.09, 0.09), 4) > 0.9);
        assert!(beard_density(Vec3::new(0.0, -0.09, 0.09), 2) < 0.05);
    }

    #[test]
    fn hairlines_stay_off_the_face() {
        let kit = kit();
        let person = kit.person(&Look::random(1));
        for style in 0..HAIRSTYLES {
            let line = kit.hairline(Item::Hair(style), &person);
            assert!(!line.cut.is_empty(), "{style}");
            for (v, density) in std::iter::zip(&line.cut.vertices, &line.density) {
                let at = kit.average[*v as usize];
                let face = at.z > 0.03 && at.y < 0.03 && at.x.abs() < 0.05;
                assert!(!face || *density < 0.01, "{style} {at}");
            }
        }
    }

    #[test]
    fn walking_moves_the_feet_but_not_the_head() {
        let kit = kit();
        let person = kit.person(&Look::random(3));
        let steps = [0.0, 0.25, 0.5].map(|step| kit.stand(&person, Stance { step: Some(step) }));
        let foot = kit.vertices + bone::FOOT;
        assert!(steps[0][foot].distance(steps[1][foot]) > 0.1);
        assert!(kit.eye(&steps[0], true).distance(kit.eye(&steps[1], true)) < 1e-5);
        assert!(kit.right_hand(&steps[0]).z > 0.2, "the gun points forward");
    }
}
