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
pub const BONES: usize = 16;
const EXPRESSIONS: usize = 23;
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
mod groom;
pub mod motion;
mod portrait;
mod tailoring;
pub use groom::{Groom, wisps};
pub use portrait::Portrait;
pub use tailoring::Tailoring;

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
    profiles: [Morph; 12],
    noses: [Morph; 5],
    lips: [Morph; 2],
    age_folds: Morph,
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
        let profiles = std::array::from_fn(|_| morph(&mut r));
        let noses = std::array::from_fn(|_| morph(&mut r));
        let lips = std::array::from_fn(|_| morph(&mut r));
        let age_folds = morph(&mut r);
        let bones = r.array(u8::from_le_bytes).as_chunks::<4>().0.to_vec();
        let shares = r.array(|b| u8::from_le_bytes(b) as f32 / 255.0);
        // Rounding each influence to a byte can leave the sum off by 1/255.
        // The GPU blends world translations, so even a small error tears seams.
        let bone_weights = shares
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| {
                let sum = w.iter().sum::<f32>();
                w.map(|v| v / sum)
            })
            .collect();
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
            profiles,
            noses,
            lips,
            age_folds,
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
        add(&mut person, &self.profiles[look.face as usize], 1.0);
        if look.nose > 0 {
            add(&mut person, &self.noses[look.nose as usize - 1], 1.0);
        }
        if look.lips > 0 {
            add(&mut person, &self.lips[look.lips as usize - 1], 1.0);
        }
        add(&mut person, &self.age_folds, old);
        align(&mut person, self.vertices);
        // Slight left-right differences keep the two halves of the sculpt
        // from being perfect mirrors without shifting the eye joints.
        let bias =
            (f32::from((look.face * 7 + look.nose * 3 + look.features) % 11) - 5.0) * 0.00032;
        for v in &mut person[..self.vertices] {
            if v.y < -0.145 || v.y > 0.065 || v.z < -0.025 {
                continue;
            }
            let at = v.truncate();
            let side = at.x.signum();
            let cheek = mirrored(at, Vec2::new(0.049, -0.015), Vec2::new(0.019, 0.015));
            let mouth = bump(at, Vec2::new(0.0, -0.055), Vec2::new(0.032, 0.020));
            let lower = smoothstep(-0.028, -0.096, v.y) * smoothstep(-0.145, -0.105, v.y);
            let front = smoothstep(-0.025, 0.04, v.z);
            let bridge = bump(at, Vec2::new(0.0, -0.012), Vec2::new(0.013, 0.022));
            v.x += front * bias * (0.8 * bridge - mouth + lower);
            v.y += front * bias * at.x * 48.0 * mouth;
            v.z += front * bias * side * cheek;
        }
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
        // Transfer the stride and recoil to the shoulders without making
        // the torso turn every time the patient looks to one side.
        let pivot = joint(bone::CHEST);
        let roll = Quat::from_rotation_z((-pose.shake.x * 6.0).clamp(-0.08, 0.08));
        for (rotation, from, to) in &mut rig[bone::CHEST..bone::UPPER_LEG] {
            *rotation = roll;
            *to = pivot + roll * (*from - pivot) + pose.shake * 0.4;
        }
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

    /// The middle of the left or right eye.
    pub fn eye(&self, mesh: &[Vec3], left: bool) -> Vec3 {
        mesh[self.vertices + bone::EYE + usize::from(!left)]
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
    pub fn beard(&self, style: u8) -> Groom {
        let cut = Cut::new(&self.skin, |triangle| {
            let grows = |v: &u16| beard_density(self.average[*v as usize], style) > 0.02;
            triangle.iter().any(grows)
        });
        let density = cut
            .vertices
            .iter()
            .map(|&i| beard_density(self.average[i as usize], style))
            .collect();
        Groom::new(cut, density, &self.average, Some(style))
    }

    /// Where the skin around a hairstyle grows short hairs. Without them,
    /// the hair would end in a hard edge, like that of a wig.
    pub fn hairline(&self, hair: Item, mesh: &[Vec3]) -> Groom {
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
                let under_fringe =
                    matches!(hair, Item::Hair(1 | 5 | 6 | 7)) && self.average[v].z > 0.04;
                let fade = if under_fringe { 0.010 } else { 0.015 };
                let temple = if matches!(hair, Item::Hair(1)) {
                    smoothstep(0.026, 0.055, self.average[v].x.abs())
                } else {
                    1.0
                };
                density[v] = grows * temple * smoothstep(fade, 0.003, distance);
            }
        }
        let cut = Cut::new(&self.skin, |triangle| {
            triangle.iter().any(|v| density[*v as usize] > 0.02)
        });
        let density = cut.vertices.iter().map(|v| density[*v as usize]).collect();
        Groom::new(cut, density, mesh, None)
    }

    /// An item as worn on the given mesh.
    pub fn worn(&self, item: Item, cut: &Cut, mesh: &[Vec3]) -> Shape {
        let piece = &self.pieces[item.index()];
        let scale = piece.scale(mesh);
        let mut result = cut.shape(|v| piece.place(v as usize, scale, mesh));
        if let Item::Hair(style) = item {
            // Use rest coordinates so highlights stay with the same locks
            // and the fringe never falls back over the sighting eye.
            let rest_scale = piece.scale(&self.average);
            for (i, &corner) in cut.corners.iter().enumerate() {
                let v = cut.vertices[corner as usize] as usize;
                let p = piece.place(v, rest_scale, &self.average);
                let at = &mut result.positions[i];
                let front = smoothstep(0.02, 0.075, p.z);
                if matches!(style, 2 | 9) {
                    // Follow the diagonal sweep up and out of the eye socket.
                    // Fade at the temple so the back of the braid stays put.
                    let fringe = front
                        * smoothstep(-0.082, -0.042, p.x)
                        * smoothstep(0.084, 0.010, p.y)
                        * smoothstep(-0.056, 0.0, p.y);
                    at[0] -= fringe * 0.012;
                    at[1] += fringe * if style == 2 { 0.029 } else { 0.016 };
                }
                if matches!(style, 5 | 6) {
                    let fringe =
                        front * smoothstep(0.08, 0.002, p.y) * smoothstep(-0.115, -0.036, p.y);
                    // Gather the ends toward the temple instead of pushing
                    // the whole side of the bob away from the skull.
                    at[0] -= 0.043 * fringe * smoothstep(-0.088, -0.009, p.x);
                    at[1] += 0.026 * fringe * smoothstep(-0.09, -0.04, p.x);
                }
                let high = smoothstep(-0.01, 0.085, p.y);
                let part = 0.5 + 0.5 * (p.x * 158.0 + p.z * 127.0 + 0.6 * (p.y * 50.0).sin()).sin();
                at[0] += high * 0.004 * (p.z * 39.0).cos();
                at[1] += high * 0.0021 * part;
                let base = 0.76 + 0.19 * high + 0.22 * part;
                let tip = smoothstep(-0.028, -0.125, p.y);
                let shade = base * (1.0 + 0.2 * tip);
                result.colors[i] = [shade, shade, shade, 1.0];
            }
        }
        result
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
    // Light blocked by the brows, the nose and the chin.
    let under_brow = mirrored(at, Vec2::new(0.031, 0.018), Vec2::new(0.023, 0.012));
    let under_nose = bump(at, Vec2::new(0.0, -0.033), Vec2::new(0.018, 0.006));
    let under_chin = smoothstep(-0.092, -0.118, p.y) * smoothstep(-0.225, -0.14, p.y);
    blend(
        Vec3::new(0.62, 0.49, 0.45),
        front * (0.7 * under_brow + under_nose) + 0.89 * under_chin,
    );
    blend(Vec3::new(1.04, 0.88, 0.84), front * (cheeks + 0.55 * nose));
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
    let peak = 0.006
        * bump(
            p.truncate(),
            Vec2::new(-0.006, 0.056),
            Vec2::new(0.017, 0.028),
        );
    let lowest = 0.054 - temples * 0.052 - back * 0.077 - peak + 0.0018 * (p.x * 230.0).sin();
    let ears = smoothstep(0.070, 0.076, x) * smoothstep(0.040, 0.030, p.y);
    smoothstep(lowest, lowest + 0.018, p.y) * (1.0 - ears)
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
    let throat = smoothstep(-0.108, -0.088, at.y + (0.06 - p.z).max(0.0) * 0.25);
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
            let lid = 1.0 - 0.78 * smoothstep(-0.15, 0.34, dir.y);
            let rim = 1.0
                - 0.68
                    * bump(
                        Vec2::new(angle, 0.0),
                        Vec2::new(IRIS, 0.0),
                        Vec2::splat(0.075),
                    );
            let shade = lid * rim * if angle > IRIS { 0.72 } else { 0.65 };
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
    let shirt = look.outfit_rgb() * 1.16 + Vec3::splat(0.026);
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
    fn every_sculpt_fits_the_designer_and_the_expression_rig() {
        let kit = kit();
        assert_eq!(kit.profiles.len(), Look::CHOICES[3].options.len() as usize);
        assert_eq!(kit.noses.len() + 1, Look::CHOICES[4].options.len() as usize);
        assert_eq!(kit.lips.len() + 1, Look::CHOICES[5].options.len() as usize);
        for face in 0..Look::CHOICES[3].options.len() {
            for age in [0, 3] {
                let look = Look {
                    face,
                    age,
                    ..Look::random(face as u64)
                };
                let person = kit.person(&look);
                let shut = mouth_gap(&kit, &person, Expression::default());
                let open = mouth_gap(
                    &kit,
                    &person,
                    Expression {
                        mouth_open: 1.0,
                        ..Expression::default()
                    },
                );
                assert!(open > shut + 0.01, "profile {face}, age {age}");
                let middle = (kit.eye(&person, true) + kit.eye(&person, false)) * 0.5;
                assert!(middle.distance(EYES_AT) < 1e-5);
            }
        }
    }

    #[test]
    fn profiles_change_the_silhouette_without_moving_the_eyes() {
        let kit = kit();
        let base = Look {
            face: 0,
            ..Look::random(9)
        };
        let original = kit.person(&base);
        for face in 8..=11 {
            let look = Look { face, ..base };
            assert_eq!(Look::from_bytes(look.to_bytes()), look);
            let mesh = kit.person(&look);
            for left in [true, false] {
                assert_eq!(kit.eye(&mesh, left), kit.eye(&original, left));
            }
            assert!(
                mesh.iter()
                    .zip(&original)
                    .any(|(a, b)| a.distance(*b) > 0.002)
            );
        }
    }

    fn check_shape(shape: &Shape) {
        let count = shape.positions.len();
        assert!(count > 0);
        assert_eq!(shape.uvs.len(), count);
        assert_eq!(shape.normals.len(), count);
        assert_eq!(shape.colors.len(), count);
        assert_eq!(shape.tangents.len(), count);
        assert!(shape.indices.iter().all(|&i| (i as usize) < count));
        assert!(shape.positions.iter().flatten().all(|p| p.is_finite()));
    }

    #[test]
    fn the_short_beard_covers_the_rounded_chin_when_the_jaw_moves() {
        let kit = kit();
        let look = Look::from_bytes([0, 1, 4, 2, 3, 2, 1, 3, 0, 2, 1, 4, 2, 6]);
        let rest = kit.person(&look);
        let beard = kit.beard(look.beard);
        let chin = beard.cut.shape(|v| rest[v as usize]);
        let surface = Portrait::new(&chin);
        let mut mesh = Vec::new();
        for mouth_open in [0.0, 0.5, 1.0] {
            kit.express(
                &rest,
                &Expression {
                    mouth_open,
                    ..Expression::default()
                },
                &mut mesh,
            );
            let skin = surface.apply(beard.cut.shape(|v| mesh[v as usize]));
            let hairs = beard.draw(&mesh, look.hair_rgb());
            // Each new midpoint should sit outside the corresponding skin edge.
            for i in chin.positions.len()..skin.positions.len() {
                let gap = Vec3::from(hairs.positions[i]) - Vec3::from(skin.positions[i]);
                assert!(gap.dot(Vec3::from(skin.normals[i])) > 0.0);
            }
        }
    }

    #[test]
    fn beard_roots_follow_expressions_without_resampling() {
        let kit = kit();
        let look = Look::random(5);
        let rest = kit.person(&look);
        let mut moved = Vec::new();
        kit.express(
            &rest,
            &Expression {
                mouth_open: 0.9,
                head: Vec3::Y * 0.15,
                ..Expression::default()
            },
            &mut moved,
        );
        for style in 1..=5 {
            let groom = kit.beard(style);
            let before = groom.draw(&rest, look.hair_rgb());
            let after = groom.draw(&moved, look.hair_rgb());
            check_shape(&after);
            assert_eq!(before.indices, after.indices);
            assert_eq!(before.colors, after.colors);
            assert_ne!(before.positions, after.positions);
            assert!(groom.distant(&rest, look.hair_rgb()).positions.len() < before.positions.len());
        }
    }

    #[test]
    fn collars_follow_the_shoulders_without_changing_the_weave_layout() {
        let kit = kit();
        let person = kit.person(&Look::random(12));
        let mut moving = Vec::new();
        kit.express(
            &person,
            &Expression {
                head: Vec3::new(0.2, 0.1, 0.0),
                ..Expression::default()
            },
            &mut moving,
        );
        for outfit in 0..OUTFITS {
            let item = Item::Outfit(outfit);
            let cut = kit.cut(item, -0.62);
            let rest = kit.worn(item, &cut, &person);
            let surface = Portrait::new(&rest);
            let rest = surface.apply(rest);
            let tailoring = Tailoring::new(&rest, outfit);
            let original = rest.positions.len();
            let before = tailoring.apply(rest);
            let after = tailoring.apply(surface.apply(kit.worn(item, &cut, &moving)));
            assert!(before.positions.len() > original);
            assert_eq!(before.indices, after.indices);
            assert_eq!(before.uvs, after.uvs);
            check_shape(&after);
            assert!(
                after
                    .normals
                    .iter()
                    .all(|n| (Vec3::from(*n).length() - 1.0).abs() < 0.001)
            );
        }
    }

    #[test]
    fn all_cuts_have_repeatable_fine_strands() {
        let kit = kit();
        let person = kit.person(&Look::random(12));
        for style in 0..HAIRSTYLES {
            let item = Item::Hair(style);
            let cut = kit.worn(item, &kit.cut(item, -0.62), &person);
            let hair = wisps(&cut, style, Vec3::ONE);
            let other = wisps(&cut, style, Vec3::ONE);
            check_shape(&hair);
            assert_eq!(hair.positions, other.positions);
            assert!(
                hair.positions
                    .iter()
                    .all(|&[x, y, z]| { z < 0.056 || x.abs() > 0.059 || y > 0.034 }),
                "Haircut {style} crosses the eyes"
            );
        }
    }

    #[test]
    fn the_swept_fringe_and_braid_clear_both_pupils() {
        let kit = kit();
        for style in [2, 9] {
            let item = Item::Hair(style);
            let cut = kit.cut(item, -0.62);
            for face in 0..12 {
                for sex in [0, 2, 4] {
                    let look = Look {
                        face,
                        sex,
                        ..Look::random(face as u64)
                    };
                    let person = kit.person(&look);
                    let hair = kit.worn(item, &cut, &person);
                    for left in [false, true] {
                        let eye = kit.eye(&person, left);
                        // Intersect the hair edges with the vertical plane through the pupil.
                        for tri in hair.indices.as_chunks::<3>().0 {
                            let [a, b, c] =
                                tri.map(|i| Vec3::from(hair.positions[i as usize]) - eye);
                            for (p, q) in [(a, b), (b, c), (c, a)] {
                                if p.x * q.x > 0.0 || p.x == q.x {
                                    continue;
                                }
                                let at = p.lerp(q, p.x / (p.x - q.x));
                                assert!(at.z <= 0.0 || at.y > 0.01, "style {style} on {look:?}");
                            }
                        }
                    }
                }
            }
        }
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
}
