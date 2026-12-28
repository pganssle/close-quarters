//! Pose in model space (+z forward, +x patient's left). Joints map points
//! directly from the bind pose. The renderer only has to apply the world
//! transform once, regardless of how many layers of clothing a person wears.
use super::{BONES, Cut, Item, Kit, bone::*};
use glam::{Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub type Weights = (Vec<[u16; 4]>, Vec<[f32; 4]>);

impl Kit {
    pub fn skeleton(&self, person: &[Vec3]) -> Skeleton {
        Skeleton(std::array::from_fn(|i| person[self.vertices + i]))
    }

    /// Each clothing vertex is fitted to three skin vertices. Interpolate
    /// their influences and retain the strongest four for the GPU.
    pub fn weights(&self, cut: &Cut, item: Option<Item>) -> Weights {
        let piece = item.map(|i| &self.pieces[i.index()]);
        let vertices: Vec<_> = cut
            .vertices
            .iter()
            .map(|&v| {
                let i = v as usize;
                let Some(p) = piece else {
                    return (self.bones[i].map(u16::from), self.bone_weights[i]);
                };
                let mut weights = [0.0_f32; BONES];
                for (vertex, share) in p.refs[i].into_iter().zip(p.weights[i].to_array()) {
                    let j = vertex as usize;
                    for (bone, weight) in self.bones[j].into_iter().zip(self.bone_weights[j]) {
                        weights[bone as usize] += weight * share;
                    }
                }
                let mut ids: [u16; BONES] = std::array::from_fn(|i| i as u16);
                ids.select_nth_unstable_by(4, |&a, &b| {
                    weights[b as usize].total_cmp(&weights[a as usize])
                });
                let ids: [u16; 4] = std::array::from_fn(|i| ids[i]);
                let w = ids.map(|b| weights[b as usize].max(0.0));
                let sum = w.iter().sum::<f32>();
                (ids, w.map(|s| s / sum))
            })
            .collect();
        cut.corners.iter().map(|&i| vertices[i as usize]).unzip()
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Joint {
    pub rotation: Quat,
    pub translation: Vec3,
}

impl Joint {
    fn at(rest: Vec3, target: Vec3, rotation: Quat) -> Self {
        Self {
            rotation,
            translation: target - rotation * rest,
        }
    }

    pub fn point(self, p: Vec3) -> Vec3 {
        self.translation + self.rotation * p
    }
}

pub struct Skeleton([Vec3; BONES]);

#[derive(Clone, Copy, Default)]
pub struct Motion {
    /// One full cycle per pair of steps. Direction includes the gait blend.
    pub cycle: f32,
    pub travel: Vec3,
    pub breath: f32,
    pub turn: f32,
    pub airborne: f32,
    pub compression: f32,
    pub recoil: f32,
    pub reload: f32,
    pub hit: f32,
    pub fall: f32,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Grip {
    Knife,
    #[default]
    Pistol,
    Shotgun,
    Rifle,
}

pub struct Pose {
    pub joints: [Joint; BONES],
    pub weapon: Joint,
}

impl Pose {
    pub fn head(&self) -> Joint {
        self.joints[HEAD]
    }
}

/// Solve a triangle in the plane through the goal and the elbow/knee pole.
/// Clamp reach before using the cosine rule so limbs never lengthen.
fn bend(
    rest: &[Vec3; BONES],
    joints: &mut [Joint; BONES],
    upper: usize,
    goal: Vec3,
    pole: Vec3,
    end: Quat,
) {
    let [a, b, c] = [upper, upper + 2, upper + 4].map(|i| rest[i]);
    let root = joints[upper].point(a);
    let (u, v) = (a.distance(b), b.distance(c));
    let dir = (goal - root).normalize_or(Vec3::Z);
    let d = goal
        .distance(root)
        .clamp((u - v).abs() + 0.0001, u + v - 0.0001);
    let along = (u * u - v * v + d * d) / (2.0 * d);
    let across = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    let hinge = root + dir * along + across * (u * u - along * along).max(0.0).sqrt();
    let tip = root + dir * d;
    let aim = |from: Vec3, to: Vec3| Quat::from_rotation_arc(from.normalize(), to.normalize());
    joints[upper] = Joint::at(a, root, aim(b - a, hinge - root));
    joints[upper + 2] = Joint::at(b, hinge, aim(c - b, tip - hinge));
    joints[upper + 4] = Joint::at(c, tip, end);
}

impl Skeleton {
    pub fn pose(&self, m: Motion, grip: Grip) -> Pose {
        let r = &self.0;
        let mut j = [Joint::default(); BONES];
        let phase = m.cycle * TAU;
        let moving = m.travel.length();
        let sway = phase.sin() * moving;
        let bounce = (2.0 * phase).cos() * moving;
        let down = m.compression;
        let fall = m.fall;
        let pelvis = r[0]
            + Vec3::new(
                0.024 * sway,
                -0.035 - 0.03 * moving - 0.021 * bounce - 0.22 * down - 0.08 * m.airborne,
                -0.085 * down,
            );
        j[0] = Joint::at(
            r[0],
            pelvis,
            Quat::from_rotation_y(0.11 * phase.cos() * m.travel.z),
        );
        let lean = 0.09 + 0.13 * m.travel.z + 0.31 * down - 0.14 * m.hit - 0.09 * m.recoil;
        let chest = Quat::from_rotation_z(-0.12 * m.travel.x - 0.15 * m.hit)
            * Quat::from_rotation_x(lean + 0.014 * m.breath)
            * Quat::from_rotation_y(-0.20 - 0.10 * phase.cos() * m.travel.z + 0.14 * m.turn);
        j[CHEST] = Joint::at(r[CHEST], j[0].point(r[CHEST]), chest);
        let head = Quat::from_rotation_y(0.42 * m.turn)
            * Quat::from_rotation_x(0.04 + 0.32 * m.reload - 0.21 * m.hit + 0.4 * fall);
        j[NECK] = Joint::at(r[NECK], j[CHEST].point(r[NECK]), chest.slerp(head, 0.55));
        j[HEAD] = Joint::at(r[HEAD], j[NECK].point(r[HEAD]), head);

        let knife = grip == Grip::Knife;
        let long = matches!(grip, Grip::Shotgun | Grip::Rifle);
        let wrist_height = if knife {
            -0.11
        } else if long {
            0.014
        } else {
            -0.025
        };
        let reload = m.reload;
        let kick = m.recoil;
        let shoulder = j[CHEST].point(r[UPPER_ARM + 1]);
        let mut hold = shoulder
            + Vec3::new(
                if long { 0.062 } else { 0.115 },
                wrist_height + 0.012 * sway - 0.095 * reload - 0.045 * moving,
                if long { 0.32 } else { 0.41 },
            );
        hold += if knife {
            Vec3::new(-0.11 + 0.12 * kick, 0.08 * kick, -0.18 + 0.23 * kick)
        } else {
            Vec3::new(0.0, 0.028 * kick, -0.055 * kick - 0.12 * reload)
        };
        hold = hold.lerp(shoulder + Vec3::new(-0.24, -0.28, 0.09), fall);
        let aim = Quat::from_rotation_y(0.035 * sway - 0.45 * reload - 0.75 * fall)
            * Quat::from_rotation_x(
                0.05 * moving + 0.05 * m.airborne - 0.19 * kick - 0.43 * reload,
            )
            * Quat::from_rotation_z(0.65 * reload);
        // Grip centres in the source meshes, whose muzzles point along +x.
        let origin = match grip {
            Grip::Pistol => Vec3::new(-0.064, -0.008, 0.0),
            Grip::Rifle => Vec3::new(-0.30, 0.0, 0.0),
            Grip::Shotgun => Vec3::new(-0.045, -0.012, 0.0),
            Grip::Knife => Vec3::ZERO,
        };
        let weapon = Joint::at(origin, hold, aim * Quat::from_rotation_y(-FRAC_PI_2));
        for side in 0..2 {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let arm = UPPER_ARM + side;
            j[arm] = j[CHEST];
            let right = side == 1;
            let mut wrist = hold
                + aim
                    * if right {
                        Vec3::new(-0.025, -0.03, -0.072)
                    } else if long {
                        Vec3::new(0.038, -0.047, 0.133)
                    } else {
                        Vec3::new(0.042, -0.05, -0.083)
                    };
            if !right {
                let hip = pelvis + Vec3::new(0.19, 0.07, 0.07);
                wrist = wrist.lerp(hip, reload);
                if knife {
                    wrist = hip + Vec3::new(0.04, 0.11, 0.19 - 0.1 * kick);
                }
                wrist = wrist.lerp(hip + Vec3::X * 0.24, fall);
            }
            let fingers = Vec3::new(sign * 0.52, -0.58, 0.63).normalize();
            let hand = aim * Quat::from_rotation_arc(fingers, Vec3::Z);
            bend(
                r,
                &mut j,
                arm,
                wrist,
                Vec3::new(sign * 0.55, -1.0, -0.18),
                hand,
            );

            // The planted foot moves backwards at ground speed. The other
            // foot swings through with matching velocity at toe-off/contact.
            let t = (m.cycle + 0.5 * side as f32).rem_euclid(1.0);
            let swing = ((t - 0.5) * 2.0).max(0.0);
            let lift = (PI * swing).sin().powi(2);
            let stride = 0.25 - t + swing * swing * (3.0 - 2.0 * swing);
            let leg = UPPER_LEG + side;
            let foot = r[FOOT + side];
            j[leg] = j[0];
            let target =
                foot + Vec3::new(
                    -sign * 0.025,
                    0.125 * lift * moving,
                    sign * 0.065 * (1.0 - moving),
                ) + m.travel * stride * 1.62
                    + Vec3::new(0.0, 0.14 + sign * 0.07, sign * 0.18) * m.airborne;
            bend(
                r,
                &mut j,
                leg,
                target,
                Vec3::new(sign * 0.17, 0.0, 1.0),
                Quat::from_rotation_y(sign * 0.12)
                    * Quat::from_rotation_x(0.38 * lift * moving + 0.3 * m.airborne),
            );
        }
        let mut pose = Pose { joints: j, weapon };
        if fall > 0.0 {
            let tilt = Quat::from_rotation_x(-FRAC_PI_2 * fall);
            let floor = r[FOOT].y + 0.055;
            let pivot = Vec3::new(0.0, floor, 0.0);
            for bone in pose.joints.iter_mut().chain([&mut pose.weapon]) {
                bone.translation = pivot + tilt * (bone.translation - pivot);
                bone.rotation = tilt * bone.rotation;
            }
        }
        pose
    }
}
