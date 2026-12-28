//! Everyone else, for the moments they turn up behind the avatar or in its
//! eyes.

use crate::{
    game::Game,
    people::{People, hair_of, to_mesh},
    scenery::{Kit, Prop},
};
use bevy::prelude::*;
use face::{
    Expression, Look,
    model::{self, Item, Stance},
};
use sim::{PlayerId, PlayerView, Weapon};
use std::f32::consts::{FRAC_PI_2, PI};

/// Pictures of a pair of steps, after the one of standing still.
const STEPS: usize = 8;
/// Metres covered by a pair of steps.
const STRIDE: f32 = 1.9;
/// Everything above belongs to the head, which looks the same in every step.
const NECK: f32 = -0.2;

#[derive(Component)]
pub struct Other {
    id: PlayerId,
    look: sim::protocol::Look,
    walked: f32,
    speed: f32,
}

/// The parts of a body in one phase of walking.
#[derive(Component)]
pub struct Phase(usize);

#[derive(Component)]
pub struct Gun;

#[expect(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    game: Res<Game>,
    time: Res<Time>,
    props: Res<Kit>,
    mut people: ResMut<People>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bodies: Query<(Entity, &mut Other, &mut Transform, &Children)>,
    mut phases: Query<(&Phase, &mut Visibility)>,
    mut guns: Query<
        (
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Visibility,
        ),
        (With<Gun>, Without<Phase>),
    >,
) {
    let dt = time.delta_secs();
    let mut present = Vec::new();
    for (entity, mut other, mut transform, children) in &mut bodies {
        let view = game.opponents().find(|p| p.id == other.id);
        let Some(view) = view.filter(|p| p.look == other.look) else {
            commands.entity(entity).despawn();
            continue;
        };
        present.push(other.id);
        let target = Vec3::new(view.pos.x, view.height, view.pos.y);
        let blend = 1.0 - (-dt / 0.06).exp();
        let before = transform.translation;
        // Glide between snapshots, but do not glide across the map to a
        // respawn point.
        transform.translation = if before.distance(target) > 3.0 {
            target
        } else {
            before.lerp(target, blend)
        };
        let moved = (transform.translation - before).with_y(0.0);
        // The sign makes legs go backwards when the body does.
        let ahead = moved.dot(Quat::from_rotation_y(view.yaw + PI) * Vec3::Z);
        other.walked += moved.length().min(1.0) * if ahead < 0.0 { -1.0 } else { 1.0 };
        let speed = if dt > 0.0 { moved.length() / dt } else { 0.0 };
        other.speed += (speed - other.speed) * (1.0 - (-dt / 0.1).exp());

        let facing = Quat::from_rotation_y(view.yaw + PI);
        let fallen = if view.alive() {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_x(-1.5)
        };
        transform.rotation = transform.rotation.slerp(facing * fallen, blend);

        let phase = if other.speed > 0.4 && view.alive() {
            1 + (other.walked / STRIDE * STEPS as f32).rem_euclid(STEPS as f32) as usize % STEPS
        } else {
            0
        };
        for child in children {
            if let Ok((shown, mut visibility)) = phases.get_mut(*child) {
                let wanted = if shown.0 == phase {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                visibility.set_if_neq(wanted);
            }
            if let Ok((mut mesh, mut material, mut visibility)) = guns.get_mut(*child) {
                let prop = weapon(&props, view.weapon);
                visibility.set_if_neq(if prop.is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                if let Some(prop) = prop.filter(|prop| prop.mesh != mesh.0) {
                    mesh.0 = prop.mesh.clone();
                    material.0 = prop.material.clone();
                }
            }
        }
    }

    // One at a time, because it takes a moment to make someone.
    let missing = game.opponents().find(|p| !present.contains(&p.id));
    if let Some(view) = missing {
        spawn(
            view,
            &props,
            &mut people,
            &mut commands,
            &mut meshes,
            &mut images,
            &mut materials,
        );
    }
}

fn weapon(props: &Kit, weapon: Weapon) -> Option<&Prop> {
    match weapon {
        Weapon::Knife => None,
        Weapon::Pistol => Some(&props.pistol),
        Weapon::Shotgun => Some(&props.shotgun),
        Weapon::Rifle => Some(&props.rifle),
    }
}

fn spawn(
    view: &PlayerView,
    props: &Kit,
    people: &mut People,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) {
    let look = Look::from_bytes(view.look);
    let fabric = people.fabric(&look, images, materials);
    let kit = &people.kit;
    let person = kit.person(&look);
    let height = kit.eye_height(&person);
    let scale = sim::EYE_HEIGHT / height;
    let waist = model::WAIST * height;
    let outfit = look.outfit as usize;
    let all = f32::NEG_INFINITY;

    // From across a room nobody can tell what they feel. Assume malice.
    let malice = Expression {
        brow_anger: 0.8,
        lids: 0.85,
        ..default()
    };
    let mut head = Vec::new();
    kit.express(&person, &malice, &mut head);
    let mut parts = vec![
        (
            None,
            kit.skin(&kit.bare_skin(outfit, NECK, true), &head, &malice),
            &fabric.skin,
        ),
        (
            None,
            kit.worn(
                Item::Brows(look.brows as usize),
                &kit.cut(Item::Brows(look.brows as usize), all),
                &head,
            ),
            &fabric.brows,
        ),
    ];
    if let Some(hair) = hair_of(&look) {
        let shape = kit.worn(hair, &kit.cut(hair, all), &head);
        parts.push((None, shape, &fabric.hair));
    }
    if let Some(hair) = hair_of(&look) {
        let line = kit.hairline(hair, &head);
        let shape = kit.short_hairs(&line, &head, look.hair_rgb());
        parts.push((None, shape, &fabric.hairline));
    }
    if look.beard > 0 {
        let cut = kit.beard_skin(look.beard);
        let shape = kit.beard(&cut, &head, look.beard, look.hair_rgb());
        parts.push((None, shape, &fabric.beard));
    }

    let clothes = kit.cut(Item::Outfit(outfit), all);
    let shoes = kit.cut(Item::Shoes, all);
    let arms = kit.bare_skin(outfit, NECK, false);
    let mut hand = Vec3::ZERO;
    for phase in 0..=STEPS {
        let step = phase.checked_sub(1).map(|i| i as f32 / STEPS as f32);
        let body = kit.stand(&person, Stance { step });
        hand = kit.right_hand(&body);
        let mut worn = kit.worn(Item::Outfit(outfit), &clothes, &body);
        model::dye(&mut worn, &look, waist);
        parts.push((Some(phase), worn, &fabric.outfit));
        parts.push((
            Some(phase),
            kit.worn(Item::Shoes, &shoes, &body),
            &fabric.shoes,
        ));
        if !arms.is_empty() {
            let skin = kit.skin(&arms, &body, &Expression::default());
            parts.push((Some(phase), skin, &fabric.skin));
        }
    }

    // The bodies have their origin in the head, but stand on the ground.
    let place = Transform::from_xyz(0.0, sim::EYE_HEIGHT - model::EYES_AT.y * scale, 0.0)
        .with_scale(Vec3::splat(scale));
    commands
        .spawn((
            Other {
                id: view.id,
                look: view.look,
                walked: 0.0,
                speed: 0.0,
            },
            Transform::from_xyz(view.pos.x, 0.0, view.pos.y),
            Visibility::default(),
        ))
        .with_children(|body| {
            for (phase, shape, material) in parts {
                if shape.positions.is_empty() {
                    continue;
                }
                let mut part = body.spawn((
                    Mesh3d(meshes.add(to_mesh(shape))),
                    MeshMaterial3d(material.clone()),
                    place,
                ));
                if let Some(phase) = phase {
                    part.insert((Phase(phase), Visibility::Hidden));
                }
            }
            let eye = meshes.add(to_mesh(model::eyeball(1.0, 0.0)));
            for left in [true, false] {
                body.spawn((
                    Mesh3d(eye.clone()),
                    MeshMaterial3d(fabric.eyes.clone()),
                    place * Transform::from_translation(kit.eye(&head, left)),
                ));
            }
            // Guns are modelled pointing along +x.
            body.spawn((
                Gun,
                Mesh3d(props.pistol.mesh.clone()),
                MeshMaterial3d(props.pistol.material.clone()),
                place
                    * Transform::from_translation(hand + Vec3::new(0.0, 0.035, 0.07))
                        .with_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
            ));
        });
}
