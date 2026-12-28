//! Other players, visible behind the patient and reflected in their eyes.
use crate::{
    game::Game,
    people::{People, hair_of, to_mesh},
    scenery::{Kit, Prop},
};
use bevy::{
    camera::visibility::DynamicSkinnedMeshBounds,
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
};
use face::{
    Expression, Look,
    model::{
        self, BONES, Item,
        motion::{Grip, Joint, Motion, Skeleton},
    },
};
use sim::{Event, PlayerId, PlayerView, Weapon};
use std::f32::consts::PI;

#[derive(Component)]
pub struct Other {
    id: PlayerId,
    look: sim::protocol::Look,
    skeleton: Skeleton,
    joints: [Entity; BONES],
    head: Entity,
    gun: Entity,
    motion: Motion,
    weapon: Weapon,
    reload: Option<(Weapon, f32)>,
    landing: f32,
    yaw: f32,
    scale: f32,
}

impl Other {
    pub fn react(&mut self, event: &Event) {
        match *event {
            Event::Shot { by, weapon, .. } if by == self.id => {
                self.motion.recoil = match weapon {
                    Weapon::Rifle => 0.62,
                    Weapon::Pistol => 0.8,
                    _ => 1.0,
                };
                self.reload = None;
            }
            Event::Reload { by } if by == self.id => self.reload = Some((self.weapon, 0.0)),
            Event::Hurt { victim, damage, .. } if victim == self.id => {
                self.motion.hit = (damage / 35.0).clamp(0.35, 1.0)
            }
            Event::Landed { by } if by == self.id => self.landing = 0.65,
            Event::Spawned { who, yaw } if who == self.id => {
                self.motion = Motion::default();
                self.yaw = yaw;
                self.landing = 0.0;
                self.reload = None;
            }
            _ => {}
        }
    }

    fn advance(&mut self, view: &PlayerView, root: &mut Transform, dt: f32, time: f32) {
        self.weapon = view.weapon;
        let blend = 1.0 - (-dt / 0.06).exp();
        let target = Vec3::new(view.pos.x, view.height, view.pos.y);
        let before = root.translation;
        let teleport = before.distance(target) > 3.0;
        root.translation = if teleport {
            target
        } else {
            before.lerp(target, blend)
        };
        let turn = sim::wrap_angle(view.yaw - self.yaw);
        self.yaw += turn * blend;
        root.rotation = Quat::from_rotation_y(self.yaw + PI);
        let m = &mut self.motion;
        let delta = root.rotation.inverse() * (root.translation - before).with_y(0.0) / self.scale;
        let speed = if teleport || !view.alive() {
            0.0
        } else {
            delta.length() / dt.max(0.001)
        };
        let direction = delta.normalize_or_zero() * (speed / 1.5).min(1.0);
        m.run += (((speed - 3.6) / 2.0).clamp(0.0, 1.0) - m.run) * blend;
        m.travel = m.travel.lerp(direction, blend);
        m.duck = view.duck;
        m.duck_depth = sim::DUCK_DEPTH / self.scale;
        m.healing += (f32::from(view.healing) - m.healing) * (1.0 - (-dt * 8.0).exp());
        m.cycle = (m.cycle + speed * dt / m.stride()).fract();
        m.turn = turn.clamp(-1.0, 1.0);
        m.breath = (time * 2.7 + self.id as f32).sin();
        let airborne = view.height > 0.02 && (view.height - sim::map::CRATE_HEIGHT).abs() > 0.01;
        m.airborne += (f32::from(airborne) - m.airborne) * blend;
        self.landing *= (-dt * 10.0).exp();
        m.recoil *= (-dt
            * if view.weapon == Weapon::Knife {
                6.0
            } else {
                14.0
            })
        .exp();
        m.hit *= (-dt * 6.4).exp();
        m.fall = if view.alive() {
            0.0
        } else {
            (m.fall + dt * 1.45).min(1.0)
        };
        m.compression = self.landing + 0.85 * (m.fall * PI).sin();
        m.reload = 0.0;
        if let Some((weapon, elapsed)) = &mut self.reload {
            *elapsed += dt;
            let progress = *elapsed / weapon.spec().reload.max(0.01);
            if *weapon != view.weapon || progress >= 1.0 || !view.alive() {
                self.reload = None;
            } else {
                m.reload = (progress * PI).sin();
            }
        }
    }
}

fn transform(j: Joint) -> Transform {
    Transform::from_translation(j.translation).with_rotation(j.rotation)
}

fn weapon<'a>(props: &'a Kit, knife: &'a Prop, w: Weapon) -> (Grip, &'a Prop) {
    match w {
        Weapon::Knife => (Grip::Knife, knife),
        Weapon::Pistol => (Grip::Pistol, &props.pistol),
        Weapon::Shotgun => (Grip::Shotgun, &props.shotgun),
        Weapon::Rifle => (Grip::Rifle, &props.rifle),
    }
}

fn knife(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Prop {
    let mut mesh = Mesh::from(Cuboid::new(0.13, 0.03, 0.023));
    let guard = Mesh::from(Cuboid::new(0.01, 0.078, 0.02)).translated_by(Vec3::X * 0.065);
    let mut blade = Mesh::from(Cuboid::new(0.17, 0.034, 0.005)).translated_by(Vec3::X * 0.155);
    if let Some(VertexAttributeValues::Float32x3(points)) =
        blade.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in points {
            if p[0] > 0.2 && p[1] < 0.0 {
                p[0] -= 0.058;
            }
        }
    }
    mesh.merge(&guard).unwrap();
    mesh.merge(&blade).unwrap();
    Prop {
        mesh: meshes.add(mesh),
        material: materials.add(StandardMaterial {
            base_color: Color::srgb(0.43, 0.46, 0.5),
            metallic: 0.65,
            ..default()
        }),
    }
}

#[expect(clippy::too_many_arguments)]
pub fn update(
    game: Res<Game>,
    time: Res<Time>,
    props: Res<Kit>,
    mut people: ResMut<People>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut bodies: Query<(Entity, &mut Other, &mut Transform)>,
    mut nodes: Query<&mut Transform, Without<Other>>,
    mut guns: Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    mut blade: Local<Option<Prop>>,
) {
    let blade = blade.get_or_insert_with(|| knife(&mut meshes, &mut materials));
    let mut present = Vec::new();
    for (entity, mut other, mut root) in &mut bodies {
        let view = game.opponents().find(|p| p.id == other.id);
        let Some(view) = view.filter(|p| p.look == other.look) else {
            commands.entity(entity).despawn();
            continue;
        };
        present.push(other.id);
        other.advance(view, &mut root, time.delta_secs(), time.elapsed_secs());
        let (grip, prop) = weapon(&props, blade, view.weapon);
        let pose = other.skeleton.pose(other.motion, grip);
        for (&entity, joint) in other.joints.iter().zip(pose.joints) {
            *nodes.get_mut(entity).unwrap() = transform(joint);
        }
        *nodes.get_mut(other.head).unwrap() = transform(pose.head());
        *nodes.get_mut(other.gun).unwrap() = transform(pose.weapon);
        let (mut mesh, mut material) = guns.get_mut(other.gun).unwrap();
        if prop.mesh != mesh.0 {
            mesh.0 = prop.mesh.clone();
            material.0 = prop.material.clone();
        }
    }
    // Build at most one new person per frame.
    let Some(view) = game.opponents().find(|p| !present.contains(&p.id)) else {
        return;
    };
    let look = Look::from_bytes(view.look);
    let fabric = people.fabric(&look, &mut images, &mut materials);
    let kit = &people.kit;
    let person = kit.person(&look);
    let height = kit.eye_height(&person);
    let scale = sim::EYE_HEIGHT / height;
    let outfit = look.outfit as usize;
    let malice = Expression {
        brow_anger: 0.8,
        lids: 0.85,
        ..default()
    };
    let mut rest = Vec::new();
    kit.express(&person, &malice, &mut rest);
    kit.close_hands(&mut rest);
    let skeleton = kit.skeleton(&rest);
    let (grip, prop) = weapon(&props, blade, view.weapon);
    let pose = skeleton.pose(Motion::default(), grip);
    let root = commands
        .spawn((
            Transform::from_xyz(view.pos.x, view.height, view.pos.y)
                .with_rotation(Quat::from_rotation_y(view.yaw + PI)),
            Visibility::default(),
        ))
        .id();
    let place = Transform::from_xyz(0.0, sim::EYE_HEIGHT - model::EYES_AT.y * scale, 0.0)
        .with_scale(Vec3::splat(scale));
    let body = commands
        .spawn((place, Visibility::default(), ChildOf(root)))
        .id();
    let joints = pose
        .joints
        .map(|joint| commands.spawn((transform(joint), ChildOf(body))).id());
    let skin = SkinnedMesh {
        joints: joints.to_vec(),
        inverse_bindposes: binds.add(vec![Mat4::IDENTITY; BONES]),
    };
    let all = f32::NEG_INFINITY;
    for (item, material) in [
        (None, &fabric.skin),
        (Some(Item::Outfit(outfit)), &fabric.outfit),
        (Some(Item::Shoes), &fabric.shoes),
    ] {
        let (cut, shape) = if let Some(item) = item {
            let cut = kit.cut(item, all);
            let mut shape = kit.worn(item, &cut, &rest);
            if item != Item::Shoes {
                model::dye(&mut shape, &look, model::WAIST * height);
            }
            (cut, shape)
        } else {
            // All outfits cover the shins. Omit the skin there so it cannot
            // poke through the cuffs as the ankles flex.
            let cut = kit.bare_skin(outfit, -0.96, true);
            let shape = kit.skin(&cut, &rest, &malice);
            (cut, shape)
        };
        let (ids, weights) = kit.weights(&cut, item);
        let mesh = to_mesh(shape)
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_JOINT_INDEX,
                VertexAttributeValues::Uint16x4(ids),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights)
            .with_generated_skinned_mesh_bounds()
            .unwrap();
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            skin.clone(),
            DynamicSkinnedMeshBounds,
            ChildOf(body),
        ));
    }
    let head = commands
        .spawn((transform(pose.head()), Visibility::default(), ChildOf(body)))
        .id();
    let brows = Item::Brows(look.brows as usize);
    let mut parts = vec![(kit.worn(brows, &kit.cut(brows, all), &rest), &fabric.brows)];
    if let Some(hair) = hair_of(&look) {
        parts.push((kit.worn(hair, &kit.cut(hair, all), &rest), &fabric.hair));
        let line = kit.hairline(hair, &rest);
        parts.push((line.distant(&rest, look.hair_rgb()), &fabric.hairline));
    }
    if look.beard > 0 {
        let cut = kit.beard(look.beard);
        parts.push((cut.distant(&rest, look.hair_rgb()), &fabric.beard));
    }
    for (shape, material) in parts {
        if !shape.positions.is_empty() {
            commands.spawn((
                Mesh3d(meshes.add(to_mesh(shape))),
                MeshMaterial3d(material.clone()),
                ChildOf(head),
            ));
        }
    }
    let eye = meshes.add(to_mesh(model::eyeball(1.0, 0.0)));
    for left in [true, false] {
        commands.spawn((
            Mesh3d(eye.clone()),
            MeshMaterial3d(fabric.eyes.clone()),
            Transform::from_translation(kit.eye(&rest, left)),
            ChildOf(head),
        ));
    }
    let gun = commands
        .spawn((
            Mesh3d(prop.mesh.clone()),
            MeshMaterial3d(prop.material.clone()),
            transform(pose.weapon),
            ChildOf(body),
        ))
        .id();
    commands.entity(root).insert(Other {
        weapon: view.weapon,
        id: view.id,
        look: view.look,
        skeleton,
        joints,
        head,
        gun,
        motion: Motion::default(),
        reload: None,
        landing: 0.0,
        yaw: view.yaw,
        scale,
    });
}
