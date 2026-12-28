//! Pose in model space (+z forward, +x patient's left). Joints map points
//! directly from the bind pose. The renderer only has to apply the world
//! transform once, regardless of how many layers of clothing a person wears.
use super::{BONES, Cut, Item, Kit, bone::*};
use glam::{Mat3, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const STRIDE: f32 = 1.62;

pub type Weights = (Vec<[u16; 4]>, Vec<[f32; 4]>);

// The mesh has one rigid bone per hand. The fingers are splayed in the
// source pose. Express them in a palm frame so we can curl them once at
// spawn around a grip of radius 25 mm, without per-frame finger joints.
fn palm(sign: f32) -> Quat {
    let z = Vec3::new(sign * 0.158, -0.602, 0.782).normalize();
    let y = Vec3::new(-sign * 0.496, 0.637, 0.590);
    let x = y.cross(z).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).inverse()
}

impl Kit {
    pub fn close_hands(&self, mesh: &mut [Vec3]) {
        for side in 0..2 {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let frame = palm(sign);
            let wrist = mesh[self.vertices + HAND + side];
            for (v, bones) in mesh.iter_mut().zip(&self.bones) {
                if !bones.contains(&((HAND + side) as u8)) {
                    continue;
                }
                let mut p = frame * (*v - wrist);
                let length = p.z - 0.072;
                if length <= 0.0 {
                    continue;
                }
                let angle = (length / 0.026).min(3.45);
                let (sin, cos) = angle.sin_cos();
                let radius = 0.014 + sign * p.x;
                p.x = sign * (radius * cos - 0.014);
                p.z = 0.072 + radius * sin;
                p.y *= 1.0 - 0.33 * (length / 0.06).min(1.0);
                *v = wrist + frame.inverse() * p;
            }
        }
    }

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
    pub run: f32,
    pub breath: f32,
    pub turn: f32,
    pub airborne: f32,
    pub compression: f32,
    pub duck: f32,
    /// Eye displacement in unscaled model metres.
    pub duck_depth: f32,
    pub healing: f32,
    pub recoil: f32,
    pub reload: f32,
    pub hit: f32,
    pub fall: f32,
}

impl Motion {
    /// A longer stride at a sprint keeps cadence below three cycles per second.
    pub fn stride(self) -> f32 {
        (STRIDE + 0.56 * self.run) * (1.0 - 0.55 * self.duck)
    }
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
    let (middle, end_bone) = if upper < UPPER_LEG {
        (LOWER_ARM + upper - UPPER_ARM, HAND + upper - UPPER_ARM)
    } else {
        (LOWER_LEG + upper - UPPER_LEG, FOOT + upper - UPPER_LEG)
    };
    let [a, b, c] = [upper, middle, end_bone].map(|i| rest[i]);
    let root = joints[upper].point(a);
    let (u, v) = (a.distance(b), b.distance(c));
    let dir = (goal - root).normalize_or(Vec3::Z);
    let d = goal
        .distance(root)
        .clamp((u - v).abs() + 0.0001, u + v - 0.0001);
    let along = (u * u - v * v + d * d) / (2.0 * d);
    let mut across = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    let radius = (u * u - along * along).max(0.0).sqrt();
    if upper >= UPPER_LEG && radius > 0.0001 {
        // A deep crouch can put the knee below the sole. Rotate the bend
        // plane around the hip-to-ankle axis until the knee clears the floor.
        let min_y = (c.y - root.y - dir.y * along) / radius;
        let up = Vec3::Y - dir * dir.y;
        if across.y < min_y && up.length_squared() > 0.0001 {
            let amount = (min_y / up.length()).clamp(-1.0, 1.0);
            let side = if upper == UPPER_LEG { 1.0 } else { -1.0 };
            let up = up.normalize();
            let horizontal = dir.cross(up);
            let out = if horizontal.x * side < 0.0 {
                -horizontal
            } else {
                horizontal
            };
            across = up * amount + out * (1.0 - amount * amount).sqrt();
        }
    }
    let hinge = root + dir * along + across * radius;
    let tip = root + dir * d;
    let aim = |from: Vec3, to: Vec3| Quat::from_rotation_arc(from.normalize(), to.normalize());
    joints[upper] = Joint::at(a, root, aim(b - a, hinge - root));
    joints[middle] = Joint::at(b, hinge, aim(c - b, tip - hinge));
    joints[end_bone] = Joint::at(c, tip, end);
}

impl Skeleton {
    pub fn pose(&self, m: Motion, grip: Grip) -> Pose {
        let r = &self.0;
        let mut j = [Joint::default(); BONES];
        let phase = m.cycle * TAU;
        let moving = m.travel.length();
        let sway = phase.sin() * moving;
        let drive = m.run * m.travel.z * (1.0 - m.duck);
        let twist = phase.cos() * (0.10 * m.travel.z + 0.12 * drive);
        let bounce = (2.0 * phase).cos() * moving;
        let down = m.compression;
        let fall = m.fall;
        let mut pelvis = r[0]
            + Vec3::new(
                0.024 * sway,
                -0.035 - 0.03 * moving - 0.021 * bounce - 0.22 * down - 0.08 * m.airborne,
                -0.085 * down - 0.26 * m.duck,
            );
        j[0] = Joint::at(
            r[0],
            pelvis,
            Quat::from_rotation_x(0.85 * m.duck) * Quat::from_rotation_y(-twist),
        );
        let lean = 0.09 + 1.40 * m.duck + 0.13 * m.travel.z + 0.21 * drive + 0.31 * down
            - 0.27 * m.hit
            - 0.09 * m.recoil;
        let chest = Quat::from_rotation_z(-0.12 * m.travel.x - 0.15 * m.hit)
            * Quat::from_rotation_x(lean + 0.014 * m.breath)
            * Quat::from_rotation_y(-0.20 + twist + 0.14 * m.turn - 0.21 * m.hit);
        j[CHEST] = Joint::at(r[CHEST], j[0].point(r[CHEST]), chest);
        let head = Quat::from_rotation_y(0.42 * m.turn - 0.14 * m.hit)
            * Quat::from_rotation_x(0.04 + 0.32 * m.reload - 0.21 * m.hit + 0.4 * fall);
        j[NECK] = Joint::at(r[NECK], j[CHEST].point(r[NECK]), chest.slerp(head, 0.55));
        j[HEAD] = Joint::at(r[HEAD], j[NECK].point(r[HEAD]), head);

        // Match the simulation's sight line even for different body proportions.
        // Lower the hips only by the distance still left after folding the spine.
        let eyes = super::EYES_AT;
        let drop = m.duck * (m.duck_depth + j[HEAD].point(eyes).y - eyes.y);
        pelvis.y -= drop;
        for joint in &mut j[..=HEAD] {
            joint.translation.y -= drop;
        }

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
        let heal = m.healing;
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
        hold = hold.lerp(shoulder + Vec3::new(-0.035, -0.24, 0.26), heal);
        hold = hold.lerp(shoulder + Vec3::new(-0.24, -0.28, 0.09), fall);
        let aim = Quat::from_rotation_y(0.035 * sway - 0.45 * reload - 0.75 * fall)
            * Quat::from_rotation_x(
                0.82 * heal + 0.05 * moving + 0.22 * m.run + 0.05 * m.airborne
                    - 0.19 * kick
                    - 0.43 * reload,
            )
            * Quat::from_rotation_z(0.65 * reload);
        let support = if long {
            Vec3::new(0.072, -0.018, 0.18)
        } else {
            Vec3::new(0.024, -0.013, -0.079)
        };
        if !knife {
            // Bring the gun in for shorter arms, keeping both grips attached.
            let reach =
                r[UPPER_ARM].distance(r[LOWER_ARM]) + r[LOWER_ARM].distance(r[HAND]) - 0.005;
            let extension = hold + aim * support - j[CHEST].point(r[UPPER_ARM]);
            let contact = (1.0 - heal) * (1.0 - fall) * (1.0 - reload);
            hold += (extension.clamp_length_max(reach) - extension) * contact;
        }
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
                        Vec3::new(-0.016, 0.014, -0.072)
                    } else {
                        support
                    };
            if !right {
                let hip = pelvis + Vec3::new(0.19, 0.07, 0.07);
                wrist = wrist.lerp(hip, reload);
                if knife {
                    wrist = hip + Vec3::new(0.04, 0.11, 0.19 - 0.1 * kick);
                }
                let neck = j[NECK].point(r[NECK]);
                wrist = wrist.lerp(neck + Vec3::new(0.135, -0.045, 0.095), heal);
                wrist = wrist.lerp(hip + Vec3::X * 0.24, fall);
            }
            let frame = palm(sign);
            let mut hand = aim * frame;
            if !right {
                // Turn the support palm up underneath a long gun.
                if long {
                    hand = aim
                        * Quat::from_mat3(&Mat3::from_cols(Vec3::NEG_Y, Vec3::Z, Vec3::NEG_X))
                        * frame;
                }
                let to_neck = Vec3::new(-0.75, 0.45, -0.5).normalize();
                hand = hand.slerp(Quat::from_rotation_arc(Vec3::Z, to_neck) * frame, heal);
            }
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
            let kneel = if right { m.duck * m.duck } else { 0.0 };
            let target = Vec3::new(0.0, 0.096, -0.40) * kneel
                + foot
                + Vec3::new(
                    -sign * 0.025,
                    (0.125 + 0.12 * m.run) * lift * moving,
                    sign * (0.065 * (1.0 - moving) + 0.115 * m.duck),
                )
                + m.travel * stride * m.stride()
                + Vec3::new(0.0, 0.14 + sign * 0.07, sign * 0.18) * m.airborne;
            bend(
                r,
                &mut j,
                leg,
                target,
                Vec3::new(sign * (0.17 + 0.12 * m.duck), 0.0, 1.0),
                Quat::from_rotation_y(sign * 0.12)
                    * Quat::from_rotation_x(0.38 * lift * moving + 0.3 * m.airborne + 0.78 * kneel),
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
            // The weapon slips out of the hand as the shoulder hits the floor.
            let loose = super::smoothstep(0.55, 1.0, fall);
            let grounded = Quat::from_rotation_y(-0.42) * Quat::from_rotation_x(1.48);
            pose.weapon.rotation = pose.weapon.rotation.slerp(grounded, loose);
            pose.weapon.translation = pose
                .weapon
                .translation
                .lerp(Vec3::new(-0.66, floor - 0.008, -0.93), loose);
        }
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Look;

    fn kit() -> Kit {
        Kit::load(include_bytes!("../../../../assets/people/people.bin"))
    }

    #[test]
    fn outfits_and_skin_have_normalized_influences_per_mesh_corner() {
        let kit = kit();
        for item in (0..super::super::OUTFITS)
            .map(|i| Some(Item::Outfit(i)))
            .chain([Some(Item::Shoes), None])
        {
            let cut = match item {
                Some(i) => kit.cut(i, f32::NEG_INFINITY),
                None => kit.bare_skin(0, f32::NEG_INFINITY, true),
            };
            let (ids, weights) = kit.weights(&cut, item);
            assert_eq!(ids.len(), cut.corners.len());
            for (j, w) in ids.into_iter().zip(weights) {
                assert!(j.iter().all(|&b| usize::from(b) < BONES));
                assert!(w.iter().all(|&n| n >= 0.0));
                assert!(
                    (w.iter().sum::<f32>() - 1.0).abs() < 0.001,
                    "{item:?}: {w:?}"
                );
            }
        }
    }

    #[test]
    fn hands_stay_on_the_weapon_while_moving_and_firing() {
        let kit = kit();
        for seed in 1..=16 {
            let s = kit.skeleton(&kit.person(&Look::random(seed)));
            for (grip, offset) in [
                (Grip::Pistol, -0.064),
                (Grip::Rifle, -0.30),
                (Grip::Shotgun, -0.045),
                (Grip::Knife, 0.0),
            ] {
                for frame in 0..24 {
                    let cycle = frame as f32 / 24.0;
                    let p = s.pose(
                        Motion {
                            cycle,
                            travel: Vec3::Z,
                            recoil: 1.0 - cycle,
                            ..Motion::default()
                        },
                        grip,
                    );
                    let wrist = p.joints[HAND + 1].point(s.0[HAND + 1]);
                    let distance = wrist.distance(p.weapon.point(Vec3::X * offset));
                    assert!(
                        (0.06..0.105).contains(&distance),
                        "{seed} {frame} {distance}"
                    );
                    if matches!(grip, Grip::Shotgun | Grip::Rifle) {
                        let support = p.joints[HAND].point(s.0[HAND]);
                        let local = p.weapon.rotation.inverse() * (support - p.weapon.translation);
                        assert!(
                            (local.x - offset - 0.18).abs() < 0.001
                                && (local.z.abs() - 0.072).abs() < 0.001,
                            "{seed} {frame} {local:?}"
                        );
                    }
                    for first in [UPPER_ARM, UPPER_ARM + 1, UPPER_LEG, UPPER_LEG + 1] {
                        for b in [first, first + 2] {
                            let child = s.0[b + 2];
                            assert!(
                                p.joints[b]
                                    .point(child)
                                    .distance(p.joints[b + 2].point(child))
                                    < 0.0001
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn support_hand_leaves_the_rifle_for_treatment() {
        let kit = kit();
        let s = kit.skeleton(&kit.person(&Look::random(8)));
        let p = s.pose(
            Motion {
                healing: 1.0,
                ..Motion::default()
            },
            Grip::Rifle,
        );
        let neck = p.joints[NECK].point(s.0[NECK]);
        let wrist = p.joints[HAND].point(s.0[HAND]);
        assert!(wrist.distance(neck) < 0.18);
        assert!(p.weapon.point(Vec3::X * 0.5).y < neck.y - 0.3);
    }

    #[test]
    fn feet_and_weapon_return_to_the_same_pose_at_the_stride_boundary() {
        let kit = kit();
        let s = kit.skeleton(&kit.person(&Look::random(12)));
        let at = |cycle| {
            s.pose(
                Motion {
                    travel: Vec3::X,
                    cycle,
                    ..Motion::default()
                },
                Grip::Shotgun,
            )
        };
        let (a, b) = (at(0.99999), at(0.00001));
        for (i, rest) in s.0.iter().enumerate() {
            assert!(a.joints[i].point(*rest).distance(b.joints[i].point(*rest)) < 0.001);
        }
        assert!(a.weapon.translation.distance(b.weapon.translation) < 0.001);
    }

    #[test]
    fn a_fallen_weapon_lies_flat_and_clear_of_the_grip() {
        let kit = kit();
        let s = kit.skeleton(&kit.person(&Look::random(3)));
        let p = s.pose(
            Motion {
                fall: 1.0,
                ..Motion::default()
            },
            Grip::Rifle,
        );
        let wrist = p.joints[HAND + 1].point(s.0[HAND + 1]);
        let grip = p.weapon.point(Vec3::NEG_X * 0.30);
        assert!(wrist.distance(grip) > 0.18);
        assert!((p.weapon.rotation * Vec3::X).y.abs() < 0.001);
    }

    #[test]
    fn planted_foot_holds_its_world_position() {
        let k = kit();
        let s = k.skeleton(&k.person(&Look::random(3)));
        for dir in [Vec3::Z, Vec3::NEG_Z, Vec3::X] {
            let at = |cycle| {
                let p = s.pose(
                    Motion {
                        cycle,
                        travel: dir,
                        ..Motion::default()
                    },
                    Grip::Pistol,
                );
                p.joints[FOOT].point(s.0[FOOT]) + dir * cycle * STRIDE
            };
            assert!(at(0.15).distance(at(0.35)) < 0.01);
        }
    }

    #[test]
    fn full_crouch_matches_eye_height_for_different_builds() {
        let kit = kit();
        for seed in 1..=12 {
            let person = kit.person(&Look::random(seed));
            let s = kit.skeleton(&person);
            let depth = 0.95 * kit.eye_height(&person) / 1.6;
            let p = s.pose(
                Motion {
                    duck: 1.0,
                    duck_depth: depth,
                    ..Motion::default()
                },
                Grip::Rifle,
            );
            let eyes = super::super::EYES_AT;
            assert!((p.head().point(eyes).y - eyes.y + depth).abs() < 0.001);
            for side in 0..2 {
                let foot = s.0[FOOT + side];
                let ankle = p.joints[FOOT + side].point(foot);
                assert!((ankle.y - foot.y - 0.096 * side as f32).abs() < 0.001);
                let knee = p.joints[LOWER_LEG + side].point(s.0[LOWER_LEG + side]);
                assert!(knee.y >= foot.y - 0.001);
            }
        }
    }
}
