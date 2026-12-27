//! Turns a [`Look`] and an [`Expression`] into triangles.
//!
//! The parts that deform (skin, eyelids, brows, mouth, beard) are rebuilt for
//! every frame. Eyeballs and ears are fixed shapes that only move.

use crate::{Expression, Hair, Look, look::srgb};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// Half extents of the skull.
const SKULL: Vec3 = Vec3::new(0.083, 0.114, 0.096);
/// The avatar's left eye. The right one is mirrored.
const EYE: Vec2 = Vec2::new(0.0325, 0.012);
pub const EYE_RADIUS: f32 = 0.0195;
const LID_RADIUS: f32 = 0.0213;
/// Exponent that makes the skull boxier than an ellipsoid (which would be 1).
const ROUNDNESS: f32 = 0.72;
const MOUTH_Y: f32 = -0.058;
/// Below this line the skin moves with the jaw.
const JAW_LINE: f32 = -0.056;

#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Linear RGBA.
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A round bump of height 1 at `center`, fading over `size`.
fn bump(at: Vec2, center: Vec2, size: Vec2) -> f32 {
    (-((at - center) / size).length_squared()).exp()
}

fn mirrored(at: Vec2, center: Vec2, size: Vec2) -> f32 {
    bump(Vec2::new(at.x.abs(), at.y), center, size)
}

/// Cheap value noise, about 0..1.
fn noise(p: Vec3) -> f32 {
    let wave = (p.x * 1.7 + (p.y * 2.3).sin() * 1.3).sin()
        + (p.y * 1.9 + (p.z * 1.6).sin() * 1.7).sin()
        + (p.z * 2.1 + (p.x * 2.7).sin() * 1.1).sin();
    wave / 6.0 + 0.5
}

impl Shape {
    /// Adds a `columns` by `rows` grid of quads. Front faces are those for
    /// which u runs right and v runs up.
    fn grid(
        &mut self,
        columns: usize,
        rows: usize,
        mut vertex: impl FnMut(f32, f32) -> (Vec3, Vec3),
    ) {
        let base = self.positions.len();
        let first_index = self.indices.len();
        for row in 0..=rows {
            for column in 0..=columns {
                let (position, color) =
                    vertex(column as f32 / columns as f32, row as f32 / rows as f32);
                self.positions.push(position.to_array());
                self.normals.push([0.0; 3]);
                self.colors.push(color.extend(1.0).to_array());
            }
        }
        let width = columns + 1;
        for row in 0..rows {
            for column in 0..columns {
                let a = (base + row * width + column) as u32;
                let (b, c, d) = (a + 1, a + width as u32, a + width as u32 + 1);
                self.indices.extend([a, b, d, a, d, c]);
            }
        }
        self.smooth_normals(base, first_index, width);
    }

    /// A tube along `path`, given as (centre, radius) pairs running along +x.
    fn tube(&mut self, path: &[(Vec3, f32)], color: Vec3) {
        let last = path.len() - 1;
        self.grid(last, 8, |u, v| {
            let (center, radius) = path[(u * last as f32).round() as usize];
            let (sin, cos) = (v * TAU).sin_cos();
            (center + Vec3::new(0.0, sin, cos) * radius, color)
        });
    }

    /// An axis-aligned ellipsoid.
    fn blob(&mut self, center: Vec3, radius: Vec3, detail: usize, color: Vec3) {
        self.grid(detail * 2, detail, |u, v| {
            (center + sphere(u * TAU, (v - 0.5) * PI) * radius, color)
        });
    }

    /// Computes normals for a grid just added at `base`.
    fn smooth_normals(&mut self, base: usize, first_index: usize, width: usize) {
        let mut sums = vec![Vec3::ZERO; self.positions.len() - base];
        for triangle in self.indices[first_index..].as_chunks::<3>().0 {
            let corner = |k: usize| Vec3::from(self.positions[triangle[k] as usize]);
            let normal = (corner(1) - corner(0)).cross(corner(2) - corner(0));
            for index in triangle {
                sums[*index as usize - base] += normal;
            }
        }
        // Where a grid closes on itself or shrinks to a pole, one point is
        // stored several times. The copies must agree, or the seam shows.
        let same = |a: usize, b: usize| {
            let (a, b) = (self.positions[base + a], self.positions[base + b]);
            Vec3::from(a).distance_squared(Vec3::from(b)) < 1e-11
        };
        for start in (0..sums.len()).step_by(width) {
            let end = start + width - 1;
            if same(start, start + width / 2) && same(start, end) {
                let total: Vec3 = sums[start..=end].iter().sum();
                sums[start..=end].fill(total);
            } else if same(start, end) {
                let total = sums[start] + sums[end];
                sums[start] = total;
                sums[end] = total;
            }
        }
        for (normal, sum) in std::iter::zip(&mut self.normals[base..], sums) {
            *normal = sum.normalize_or(Vec3::Z).to_array();
        }
    }
}

/// Unit vector at the given longitude (0 is +z, +x at a quarter turn) and
/// latitude.
fn sphere(longitude: f32, latitude: f32) -> Vec3 {
    Vec3::new(
        longitude.sin() * latitude.cos(),
        latitude.sin(),
        longitude.cos() * latitude.cos(),
    )
}

/// Everything needed to find a point on the skin.
struct Skin<'a> {
    look: &'a Look,
    pose: &'a Expression,
}

impl Skin<'_> {
    /// Half width of the skull at height `y`.
    fn width(&self, y: f32) -> f32 {
        let jaw = smoothstep(0.01, -0.12, y);
        let temple = smoothstep(0.0, 0.07, y);
        SKULL.x * self.look.width * (1.0 - 0.24 * jaw + 0.03 * temple)
    }

    /// How far features stick out of the plain skull at a point of the face.
    fn relief(&self, at: Vec2) -> f32 {
        let cheer = self.pose.smile.max(0.0) + self.pose.squint * 0.6;
        let nose = self.look.nose;
        let bridge = bump(at, Vec2::new(0.0, 0.004), Vec2::new(0.0095, 0.022)) * 0.013;
        let tip = bump(at, Vec2::new(0.0, -0.019), Vec2::new(0.0125 * nose, 0.0115)) * 0.024 * nose;
        let nostrils = mirrored(
            at,
            Vec2::new(0.0115 * nose, -0.0235),
            Vec2::new(0.0065, 0.006),
        ) * 0.0085;
        bridge + tip + nostrils - mirrored(at, EYE, Vec2::new(0.021, 0.0165)) * 0.0105
            + mirrored(at, Vec2::new(0.031, 0.040), Vec2::new(0.026, 0.010)) * 0.0055
            + mirrored(at, Vec2::new(0.046, -0.022), Vec2::new(0.021, 0.018))
                * (0.005 + cheer * 0.0065)
            + bump(at, Vec2::new(0.0, -0.100), Vec2::new(0.024, 0.014)) * 0.009
            + bump(at, Vec2::new(0.0, MOUTH_Y), Vec2::new(0.030, 0.018)) * 0.0045
    }

    /// Depth of the resting skin at a point of the face.
    fn depth(&self, at: Vec2) -> f32 {
        let x = at.x / self.width(at.y);
        let y = at.y / SKULL.y;
        let ring = (1.0 - y * y).max(0.0).powf(ROUNDNESS);
        SKULL.z * (ring - x * x).max(0.0).sqrt() + self.relief(at)
    }

    /// How far down the jaw carries a point.
    fn jaw(&self, at: Vec3) -> f32 {
        let front = smoothstep(-0.03, 0.05, at.z);
        self.pose.mouth_open * 0.021 * smoothstep(JAW_LINE, JAW_LINE - 0.020, at.y) * front
    }

    /// The skin in the given direction, pushed out by `lift`.
    fn point(&self, longitude: f32, latitude: f32, lift: f32) -> Vec3 {
        let dir = sphere(longitude, latitude);
        let y = dir.y * SKULL.y;
        let ring = latitude.cos().max(0.0).powf(ROUNDNESS);
        let mut p = Vec3::new(
            longitude.sin() * ring * self.width(y),
            y,
            longitude.cos() * ring * SKULL.z,
        );
        // The back of the head is fuller than the face, and the neck cuts in.
        if dir.z < 0.0 {
            p.z *= 1.06;
        }
        let front = smoothstep(0.05, 0.45, dir.z);
        p.z += self.relief(p.truncate()) * front;
        p += dir * lift;
        p.y -= self.jaw(p);
        p
    }

    fn color(&self, p: Vec3) -> Vec3 {
        let Expression {
            flush,
            pallor,
            blood,
            ..
        } = *self.pose;
        let at = p.truncate();
        let front = smoothstep(0.0, 0.04, p.z);
        let mut color = self.look.skin;
        let mut blend = |to: Vec3, amount: f32| color = color.lerp(to, amount.clamp(0.0, 1.0));

        let rosy = self.look.skin * Vec3::new(1.05, 0.5, 0.45);
        blend(
            self.look.skin * Vec3::new(0.80, 0.84, 0.80) + 0.04,
            pallor * 0.7,
        );
        let cheeks = mirrored(at, Vec2::new(0.045, -0.022), Vec2::new(0.021, 0.017));
        let nose = bump(at, Vec2::new(0.0, -0.020), Vec2::new(0.013, 0.011));
        blend(
            rosy,
            (cheeks * 0.8 + nose * 0.6) * front * (0.35 + flush * 0.65) * (1.0 - pallor * 0.8),
        );
        blend(rosy, flush * 0.35 * front);
        // Shade the eye sockets, more so on a tired or hurt face.
        let socket = mirrored(at, EYE + Vec2::new(0.0, -0.004), Vec2::new(0.024, 0.020));
        blend(
            self.look.skin * 0.45,
            socket * front * (0.35 + pallor * 0.5),
        );

        // Injuries appear one after another as health goes down.
        let bruise = bump(at, Vec2::new(-0.040, -0.008), Vec2::new(0.022, 0.016));
        blend(
            srgb(0x4d2140),
            bruise * front * smoothstep(0.2, 0.55, blood) * 0.8,
        );
        let red = srgb(0x8e0f12);
        let ragged = noise(p * 210.0) * 0.6 + noise(p * 90.0) * 0.4;
        let mut bleed = |shape: f32, from: f32| {
            let shown = smoothstep(from, from + 0.2, blood);
            blend(
                red,
                smoothstep(0.42, 0.58, shape * shown * (0.7 + ragged * 0.6)) * front,
            );
        };
        // A cut on the forehead that runs down beside the left eye.
        bleed(
            bump(at, Vec2::new(0.034, 0.066), Vec2::new(0.013, 0.006)),
            0.25,
        );
        let run = 0.060 - (blood - 0.35).max(0.0) * 0.17;
        let trickle = bump(
            Vec2::new(at.x, 0.0),
            Vec2::new(
                0.041 + (at.y * 90.0).sin() * 0.002 + (0.06 - at.y) * 0.17,
                0.0,
            ),
            Vec2::new(0.0042, 1.0),
        );
        bleed(
            trickle * smoothstep(run - 0.004, run, at.y) * smoothstep(0.072, 0.062, at.y),
            0.3,
        );
        // A nosebleed, and a split on the right cheek.
        let under_nose = smoothstep(-0.026, -0.029, at.y) * smoothstep(-0.052, -0.046, at.y);
        bleed(
            bump(
                Vec2::new(at.x, 0.0),
                Vec2::new(-0.006, 0.0),
                Vec2::new(0.0045, 1.0),
            ) * under_nose,
            0.5,
        );
        bleed(
            bump(at, Vec2::new(-0.044, -0.030), Vec2::new(0.016, 0.005)),
            0.65,
        );
        color
    }
}

/// Longitude for a grid column. Columns crowd towards the face, where the
/// detail is, and the seam runs down the back of the head.
fn longitude(u: f32) -> f32 {
    let t = u * 2.0 - 1.0;
    PI * (0.45 * t + 0.55 * t * t * t)
}

/// Head skin, eyelids and ears.
pub fn skin(look: &Look, pose: &Expression) -> Shape {
    let skin = Skin { look, pose };
    let mut shape = Shape::default();
    shape.grid(96, 84, |u, v| {
        let p = skin.point(longitude(u), (v - 0.5) * PI, 0.0);
        (p, skin.color(p))
    });
    for side in [1.0, -1.0] {
        let ear = Vec3::new(side * skin.width(0.0), 0.0, -0.008);
        shape.blob(ear, Vec3::new(0.010, 0.026, 0.016), 10, look.skin * 0.92);
        shape.blob(
            ear + Vec3::new(side * 0.004, 0.0, 0.006),
            Vec3::new(0.0075, 0.016, 0.0105),
            8,
            look.skin * Vec3::new(0.62, 0.45, 0.42),
        );
    }
    for (side, left) in [(1.0, true), (-1.0, false)] {
        eyelids(&mut shape, &skin, side, left);
    }
    shape
}

fn eyelids(shape: &mut Shape, skin: &Skin, side: f32, left: bool) {
    let pose = skin.pose;
    let center = eye_center(skin.look, left);
    let raise = if left {
        pose.brow_raise.x
    } else {
        pose.brow_raise.y
    };
    let lid_color = skin.look.skin * 0.86;
    let lash = srgb(0x1a1210);

    // Angles go around the eye's sideways axis: 0 is straight ahead, positive
    // is up. The lids meet a little below the middle.
    let meet = -0.22;
    let open = pose.lids * (1.0 + raise.max(0.0) * 0.12);
    let upper = meet + 0.88 * open;
    let lower = (meet - 0.42 * open.min(1.1) + pose.squint * 0.34)
        .min(upper)
        .min(meet + 0.12);
    // Anger pulls the inner end of the upper lid down, fear the outer end.
    let slant = |x: f32| -x * side * pose.brow_anger * -0.22 * open.min(1.0);

    let shell = |across: f32, around: f32, lift: f32| {
        let dir = Vec3::new(
            across.sin(),
            across.cos() * around.sin(),
            across.cos() * around.cos(),
        );
        center + dir * (LID_RADIUS + lift)
    };
    let reach = 1.45;
    shape.grid(18, 8, |u, v| {
        let x = u * 2.0 - 1.0;
        let edge = (upper + slant(x)).max(lower) * (1.0 - 0.25 * x * x) + meet * 0.25 * x * x;
        let around = edge + (1.9 - edge) * v;
        let color = if v < 0.06 { lash } else { lid_color };
        (shell(x * reach, around, 0.0012 * (1.0 - v)), color)
    });
    shape.grid(18, 6, |u, v| {
        let x = u * 2.0 - 1.0;
        let edge = lower * (1.0 - 0.25 * x * x) + meet * 0.25 * x * x;
        let around = -1.9 + (edge + 1.9) * v;
        (shell(x * reach, around, 0.0006 * v), lid_color)
    });
}

/// Centre of an eyeball in face space.
pub fn eye_center(look: &Look, left: bool) -> Vec3 {
    let at = Vec2::new(EYE.x * look.width, EYE.y);
    let pose = Expression::default();
    let depth = Skin { look, pose: &pose }.depth(at);
    let x = if left { at.x } else { -at.x };
    Vec3::new(x, at.y, depth - EYE_RADIUS * 0.58)
}

/// An eyeball looking along +z, centred on the origin. The pupil's size is
/// baked in, because it is drawn as part of the surface.
pub fn eyeball(look: &Look, pupil: f32, blood: f32) -> Shape {
    let mut shape = Shape::default();
    let white = srgb(0xf4f1ea).lerp(srgb(0xd98a80), (blood - 0.3).clamp(0.0, 0.5));
    let pupil = 0.21 * pupil;
    const IRIS: f32 = 0.50;
    // Rings around the line of sight, with edges exactly at colour changes.
    let rings = [
        (0.0, 0),
        (pupil, 0),
        (pupil + 0.02, 1),
        (IRIS - 0.06, 1),
        (IRIS - 0.03, 2),
        (IRIS, 2),
        (IRIS + 0.03, 3),
        (0.8, 3),
        (1.1, 3),
        (1.5, 3),
        (2.0, 3),
        (2.6, 3),
        (PI, 3),
    ];
    let last = rings.len() - 1;
    shape.grid(28, last, |u, v| {
        // From the back to the front, so that the outside is the front face.
        let (angle, kind) = rings[last - (v * last as f32).round() as usize];
        let (sin, cos) = (-u * TAU).sin_cos();
        let dir = Vec3::new(angle.sin() * cos, -angle.sin() * sin, angle.cos());
        let color = match kind {
            0 => Vec3::splat(0.002),
            1 => look.iris * (1.3 + dir.y * -1.2),
            2 => look.iris * 0.25,
            _ => white,
        };
        (dir * EYE_RADIUS, color)
    });
    shape
}

/// Eyebrows.
pub fn brows(look: &Look, pose: &Expression) -> Shape {
    let skin = Skin { look, pose };
    let mut shape = Shape::default();
    for (side, raise) in [(1.0, pose.brow_raise.x), (-1.0, pose.brow_raise.y)] {
        let point = |t: f32| {
            // t runs from the nose outwards.
            let t = if side > 0.0 { t } else { 1.0 - t };
            let inner = 1.0 - t;
            let x = 0.0125 + 0.042 * t;
            let y = 0.0435 + 0.006 * (t * PI).sin() - 0.006 * t * t + raise * 0.0105
                - pose.brow_anger * 0.0190 * (inner - 0.42);
            let at = Vec2::new((x - 0.003 * pose.brow_anger.max(0.0)) * side, y);
            let taper = (0.55 + 0.45 * inner) * (1.0 - (t * 2.0 - 1.0).abs().powi(6) * 0.75);
            let radius = 0.0044 * look.brow_thickness * taper;
            (at.extend(skin.depth(at) + 0.0005), radius)
        };
        let path: Vec<_> = (0..=14).map(|i| point(i as f32 / 14.0)).collect();
        shape.tube(&path, look.hair_color * 0.7);
    }
    shape
}

/// Lips, teeth and the dark inside of the mouth.
pub fn mouth(look: &Look, pose: &Expression) -> Shape {
    let skin = Skin { look, pose };
    let mut shape = Shape::default();
    let half_width = 0.0265 * (1.0 + 0.32 * pose.mouth_width);
    // Clenched teeth need parted lips to be seen.
    let gap = pose.mouth_open * 0.030 + pose.teeth * 0.0105 * (1.0 - pose.mouth_open * 0.6);
    let lift = |t: f32| {
        let corner = t * t;
        let side = smoothstep(-0.2, 1.0, t * pose.smirk.signum());
        (pose.smile * 0.0125) * (corner - 0.35) + pose.smirk.abs() * 0.010 * side
    };
    let round = |t: f32| (1.0 - t * t).max(0.0).sqrt();
    let upper = |t: f32| {
        MOUTH_Y + lift(t) + gap * 0.30 * round(t) - 0.0012 * (1.0 - t.abs() * 6.0).max(0.0)
    };
    let lower = |t: f32| MOUTH_Y + lift(t) - gap * 0.70 * round(t);
    let on_skin = |t: f32, y: f32, out: f32| {
        let at = Vec2::new(t * half_width, y);
        // The lower lip rides on the jaw, so use the skin from higher up.
        let rest = Vec2::new(at.x, y + (MOUTH_Y - y).max(0.0) * 0.6);
        at.extend(skin.depth(rest) + out)
    };

    let inside = srgb(0x3a0d10);
    shape.grid(24, 4, |u, v| {
        let t = u * 2.0 - 1.0;
        (
            on_skin(t, lower(t) + (upper(t) - lower(t)) * v, 0.0012),
            inside,
        )
    });
    let ivory = srgb(0xefe8d2);
    let tooth = |t: f32| {
        // Dark lines between the teeth.
        let phase = (t * half_width / 0.0062 + 0.5).rem_euclid(1.0) - 0.5;
        ivory * (0.25 + 0.75 * smoothstep(0.5, 0.34, phase.abs()))
    };
    if gap > 0.0015 {
        let clenched = pose.teeth * (1.0 - pose.mouth_open);
        shape.grid(72, 2, |u, v| {
            let t = (u * 2.0 - 1.0) * 0.93;
            let tall = ((upper(t) - lower(t)) * (0.32 + 0.2 * clenched)).min(0.0085);
            (on_skin(t, upper(t) - tall * (1.0 - v), 0.0020), tooth(t))
        });
        shape.grid(72, 2, |u, v| {
            let t = (u * 2.0 - 1.0) * 0.86;
            let tall = ((upper(t) - lower(t)) * (0.12 + 0.34 * clenched)).min(0.0075);
            (on_skin(t, lower(t) + tall * v, 0.0018), tooth(t + 0.11))
        });
        if pose.mouth_open > 0.3 {
            let tongue = Vec3::new(0.0, lower(0.0) + gap * 0.16, 0.0);
            let depth = on_skin(0.0, lower(0.0), 0.0).z - 0.001;
            shape.blob(
                tongue.with_z(depth),
                Vec3::new(half_width * 0.55, gap * 0.20, 0.0035),
                8,
                srgb(0xb04a4a),
            );
        }
    }

    let lip = (look.skin * Vec3::new(0.86, 0.46, 0.44)).lerp(look.skin * 0.7, pose.pallor * 0.6);
    let split = srgb(0x8e0f12);
    let lip = lip.lerp(split, smoothstep(0.75, 1.0, pose.blood) * 0.5);
    let pucker = 1.0 - pose.mouth_width.min(0.0) * 0.5 - pose.teeth * 0.35;
    let mut draw = |edge: &dyn Fn(f32) -> f32, up: f32, thickness: f32| {
        let path: Vec<_> = (0..=20)
            .map(|i| {
                let t = i as f32 / 10.0 - 1.0;
                let radius = thickness * pucker * (0.30 + 0.70 * round(t));
                (
                    on_skin(t * 1.03, edge(t) + up * radius * 0.75, 0.0006),
                    radius,
                )
            })
            .collect();
        shape.tube(&path, lip);
    };
    draw(&upper, 1.0, 0.0042);
    draw(&lower, -1.0, 0.0052);
    shape
}

/// Everything that grows on or covers the skull. Empty for the bald.
pub fn hair(look: &Look, pose: &Expression) -> Shape {
    let skin = Skin { look, pose };
    let mut shape = Shape::default();
    let color = look.hair_color;

    // Hair is a second skin that dips below the real one where none grows.
    let cap = |shape: &mut Shape, lift: &dyn Fn(Vec3) -> f32, tint: &dyn Fn(Vec3) -> Vec3| {
        shape.grid(72, 56, |u, v| {
            let (longitude, latitude) = (longitude(u), (v - 0.5) * PI);
            let base = skin.point(longitude, latitude, 0.0);
            (skin.point(longitude, latitude, lift(base)), tint(base))
        });
    };
    // Height above the hairline, which drops behind the ears.
    let above = |p: Vec3| {
        let back = smoothstep(0.045, -0.03, p.z);
        p.y - (0.071 - 0.125 * back) + 0.004 * (p.x * 160.0).sin() * (1.0 - back)
    };
    match look.hair {
        Hair::Bald => {}
        Hair::Short => cap(
            &mut shape,
            &|p| -0.006 + smoothstep(-0.004, 0.022, above(p)) * (0.016 + 0.004 * noise(p * 130.0)),
            &|p| color * (0.65 + 0.7 * noise(p * Vec3::new(420.0, 60.0, 60.0))),
        ),
        Hair::Mohawk => cap(
            &mut shape,
            &|p| {
                let ridge = smoothstep(0.024, 0.010, p.x.abs()) * smoothstep(-0.01, 0.02, above(p));
                -0.006 + ridge * (0.046 + 0.012 * (p.z * 190.0).sin())
            },
            &|p| color * (0.6 + 0.8 * noise(p * 150.0)),
        ),
        Hair::Curly => {
            cap(
                &mut shape,
                &|p| -0.006 + smoothstep(-0.004, 0.02, above(p)) * 0.018,
                &|_| color * 0.55,
            );
            for i in 0..90 {
                // A spiral spreads the curls evenly over the skull.
                let height = 1.0 - (i as f32 + 0.5) / 90.0 * 1.45;
                let (longitude, latitude) = (i as f32 * 2.399_963, height.asin());
                let p = skin.point(longitude, latitude, 0.010);
                if above(p) > 0.004 {
                    let size = 0.0135 + 0.004 * noise(p * 300.0);
                    shape.blob(
                        p,
                        Vec3::splat(size),
                        6,
                        color * (0.75 + 0.5 * noise(p * 170.0)),
                    );
                }
            }
        }
        Hair::Beanie => cap(
            &mut shape,
            &|p| {
                let brim = p.y - 0.052 + 0.045 * smoothstep(0.05, -0.05, p.z);
                let fold = smoothstep(0.030, 0.024, brim) * 0.005;
                -0.006 + smoothstep(-0.002, 0.003, brim) * (0.015 + fold)
            },
            &|p| look.shirt * (0.7 + 0.35 * (p.x.atan2(p.z) * 46.0).sin().abs()),
        ),
    }
    if look.beard {
        cap(
            &mut shape,
            &|p| {
                let at = p.truncate();
                let jaw = smoothstep(-0.030, -0.052, p.y + p.x.abs() * -0.35);
                let sideburn = smoothstep(0.052, 0.064, p.x.abs()) * smoothstep(0.03, 0.01, p.y);
                let front = smoothstep(-0.02, 0.01, p.z);
                let lips = bump(
                    at,
                    Vec2::new(0.0, MOUTH_Y - 0.004),
                    Vec2::new(0.036, 0.0155),
                );
                let grow = (jaw.max(sideburn) * front - lips * 1.9).max(0.0);
                -0.005 + smoothstep(0.15, 0.6, grow) * (0.010 + 0.004 * noise(p * 230.0))
            },
            &|p| color * (0.55 + 0.7 * noise(p * Vec3::new(260.0, 90.0, 90.0))),
        );
    }
    shape
}

/// Neck and shoulders. Does not follow the head.
pub fn bust(look: &Look) -> Shape {
    let mut shape = Shape::default();
    shape.grid(32, 10, |u, v| {
        let ring = sphere(u * TAU, 0.0);
        let flare = 1.0 + (1.0 - v).powi(3) * 0.12;
        let p =
            ring * Vec3::new(0.060, 0.0, 0.056) * flare + Vec3::new(0.0, -0.175 + v * 0.13, -0.024);
        (p, look.skin * (0.62 + 0.2 * (1.0 - v)))
    });
    shape.blob(
        Vec3::new(0.0, -0.266, -0.028),
        Vec3::new(0.235, 0.135, 0.120),
        24,
        look.shirt,
    );
    // Straps of a tactical vest.
    for side in [1.0, -1.0] {
        shape.blob(
            Vec3::new(side * 0.110, -0.235, -0.014),
            Vec3::new(0.026, 0.110, 0.122),
            12,
            srgb(0x2a2c28),
        );
    }
    shape
}

/// Drops of sweat, as positions on the skin and radii.
pub fn sweat(look: &Look, pose: &Expression, time: f32) -> impl Iterator<Item = (Vec3, f32)> {
    const DROPS: [(f32, f32, f32); 6] = [
        (0.046, 0.070, 0.0),
        (-0.028, 0.078, 0.37),
        (0.012, 0.082, 0.71),
        (-0.050, 0.060, 0.55),
        (0.060, 0.010, 0.2),
        (-0.061, 0.004, 0.86),
    ];
    let count = (pose.sweat * DROPS.len() as f32).ceil() as usize;
    DROPS.into_iter().take(count).map(move |(x, y, phase)| {
        let cycle = (time * 0.35 + phase).fract();
        // Beads swell in place, then run.
        let run = smoothstep(0.5, 1.0, cycle);
        let at = Vec2::new(x, y - run * 0.045);
        let depth = Skin { look, pose }.depth(at);
        let size = 0.0027 * smoothstep(0.0, 0.3, cycle) * (1.0 - smoothstep(0.92, 1.0, cycle));
        (at.extend(depth), size)
    })
}

/// Angle limit within which an eye can turn without showing its back.
pub const MAX_GAZE: f32 = 0.42;

#[cfg(test)]
mod tests {
    use super::*;

    fn poses() -> Vec<Expression> {
        let calm = Expression::default();
        let extreme = |sign: f32| Expression {
            brow_raise: Vec2::splat(sign),
            brow_anger: sign,
            lids: if sign > 0.0 { 1.4 } else { 0.0 },
            squint: 1.0,
            pupil: 1.6,
            mouth_open: 1.0,
            mouth_width: sign,
            smile: sign,
            smirk: sign,
            teeth: 1.0,
            flush: 1.0,
            pallor: 1.0,
            sweat: 1.0,
            blood: 1.0,
            ..calm
        };
        vec![calm, extreme(1.0), extreme(-1.0)]
    }

    #[test]
    fn every_shape_is_well_formed_in_every_pose() {
        for seed in 0..12 {
            let look = Look::from_seed(seed);
            for pose in poses() {
                for shape in [
                    skin(&look, &pose),
                    brows(&look, &pose),
                    mouth(&look, &pose),
                    hair(&look, &pose),
                    eyeball(&look, pose.pupil, pose.blood),
                    bust(&look),
                ] {
                    assert_eq!(shape.positions.len(), shape.normals.len());
                    assert_eq!(shape.positions.len(), shape.colors.len());
                    assert!(
                        shape
                            .indices
                            .iter()
                            .all(|i| (*i as usize) < shape.positions.len())
                    );
                    assert!(
                        shape
                            .positions
                            .iter()
                            .flatten()
                            .all(|c| c.is_finite() && c.abs() < 1.0)
                    );
                    assert!(
                        shape
                            .colors
                            .iter()
                            .flatten()
                            .all(|c| (0.0..=2.0).contains(c))
                    );
                }
            }
        }
    }

    #[test]
    fn surfaces_face_outwards() {
        let look = Look::from_seed(1);
        for (shape, center) in [
            (skin(&look, &Expression::default()), Vec3::ZERO),
            (eyeball(&look, 1.0, 0.0), Vec3::ZERO),
        ] {
            let outward = std::iter::zip(&shape.positions, &shape.normals)
                .filter(|(p, n)| (Vec3::from(**p) - center).dot(Vec3::from(**n)) > 0.0)
                .count();
            assert!(
                outward * 100 > shape.positions.len() * 85,
                "{outward}/{}",
                shape.positions.len()
            );
        }
    }

    #[test]
    fn opening_the_mouth_lowers_the_chin() {
        let look = Look::from_seed(1);
        let lowest = |open: f32| {
            let pose = Expression {
                mouth_open: open,
                ..Expression::default()
            };
            let skin = Skin {
                look: &look,
                pose: &pose,
            };
            skin.point(0.0, -1.0, 0.0).y
        };
        assert!(lowest(1.0) < lowest(0.0) - 0.015);
    }
}
