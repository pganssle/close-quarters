//! Everyone else, for the moments they turn up behind the avatar.

use crate::{avatar::to_mesh, game::Game};
use bevy::prelude::*;
use face::{Expression, Look, geometry};
use sim::PlayerId;
use std::f32::consts::PI;

#[derive(Component)]
pub struct Other(PlayerId);

#[derive(Resource)]
pub struct Parts {
    torso: Handle<Mesh>,
    leg: Handle<Mesh>,
    gun: Handle<Mesh>,
    metal: Handle<StandardMaterial>,
    trousers: Handle<StandardMaterial>,
    painted: Handle<StandardMaterial>,
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Parts {
        torso: meshes.add(Capsule3d::new(0.21, 0.36)),
        leg: meshes.add(Capsule3d::new(0.085, 0.62)),
        gun: meshes.add(Cuboid::new(0.05, 0.08, 0.55)),
        metal: materials.add(Color::srgb(0.12, 0.12, 0.13)),
        trousers: materials.add(Color::srgb(0.16, 0.17, 0.2)),
        painted: materials.add(StandardMaterial {
            perceptual_roughness: 0.7,
            ..default()
        }),
    });
}

pub fn update(
    game: Res<Game>,
    time: Res<Time>,
    parts: Res<Parts>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bodies: Query<(Entity, &Other, &mut Transform)>,
) {
    let mut present = Vec::new();
    for (entity, other, mut transform) in &mut bodies {
        let Some(view) = game.opponents().find(|p| p.id == other.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        present.push(other.0);
        let target = Vec3::new(view.pos.x, 0.0, view.pos.y);
        let blend = 1.0 - (-time.delta_secs() / 0.06).exp();
        // Glide between snapshots, but do not glide across the map to a
        // respawn point.
        transform.translation = if transform.translation.distance(target) > 3.0 {
            target
        } else {
            transform.translation.lerp(target, blend)
        };
        let facing = Quat::from_rotation_y(view.yaw + PI);
        let fallen = if view.alive() {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_x(-1.5)
        };
        transform.rotation = transform.rotation.slerp(facing * fallen, blend);
    }

    for view in game.opponents().filter(|p| !present.contains(&p.id)) {
        let look = Look::from_seed(view.look);
        // From across a room nobody can tell what they feel. Assume malice.
        let pose = Expression {
            brow_anger: 0.7,
            smile: 0.4,
            ..default()
        };
        let shirt = materials.add(Color::linear_rgb(look.shirt.x, look.shirt.y, look.shirt.z));
        commands
            .spawn((
                Other(view.id),
                Transform::from_xyz(view.pos.x, 0.0, view.pos.y),
                Visibility::default(),
            ))
            .with_children(|body| {
                body.spawn((
                    Mesh3d(parts.torso.clone()),
                    MeshMaterial3d(shirt),
                    Transform::from_xyz(0.0, 1.12, 0.0).with_scale(Vec3::new(1.0, 1.0, 0.7)),
                ));
                for side in [-0.1, 0.1] {
                    body.spawn((
                        Mesh3d(parts.leg.clone()),
                        MeshMaterial3d(parts.trousers.clone()),
                        Transform::from_xyz(side, 0.42, 0.0),
                    ));
                }
                body.spawn((
                    Mesh3d(parts.gun.clone()),
                    MeshMaterial3d(parts.metal.clone()),
                    Transform::from_xyz(-0.12, 1.25, 0.38),
                ));
                for shape in [
                    geometry::skin(&look, &pose),
                    geometry::hair(&look, &pose),
                    geometry::brows(&look, &pose),
                    geometry::mouth(&look, &pose),
                ] {
                    if shape.positions.is_empty() {
                        continue;
                    }
                    body.spawn((
                        Mesh3d(meshes.add(to_mesh(shape))),
                        MeshMaterial3d(parts.painted.clone()),
                        Transform::from_xyz(0.0, sim::EYE_HEIGHT, 0.0),
                    ));
                }
                let eye = meshes.add(to_mesh(geometry::eyeball(&look, 1.0, 0.0)));
                for left in [true, false] {
                    body.spawn((
                        Mesh3d(eye.clone()),
                        MeshMaterial3d(parts.painted.clone()),
                        Transform::from_translation(
                            Vec3::Y * sim::EYE_HEIGHT + geometry::eye_center(&look, left),
                        ),
                    ));
                }
            });
    }
}
