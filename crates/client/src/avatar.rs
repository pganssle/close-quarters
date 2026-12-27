//! The player's own head, and the camera that stares at it.

use crate::{game::Game, shell};
use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use face::{Expression, Look, geometry};
use std::f32::consts::PI;

/// Distance from the middle of the head to the camera.
const CAMERA_DISTANCE: f32 = 0.74;
const DROPS: usize = 6;

#[derive(Component)]
pub struct Rig;

#[derive(Component)]
pub struct Head;

#[derive(Component)]
pub struct Eye {
    left: bool,
}

/// Parts whose mesh follows the expression.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Part {
    Skin,
    Brows,
    Mouth,
    Hair,
}

#[derive(Component)]
pub struct Drop(usize);

#[derive(Component)]
pub struct Bust;

#[derive(Component)]
pub struct MuzzleLight;

#[derive(Component)]
pub struct FarLight;

pub fn to_mesh(shape: geometry::Shape) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, shape.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, shape.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, shape.colors)
    .with_inserted_indices(Indices::U32(shape.indices))
}

fn part_mesh(part: Part, look: &Look, pose: &Expression) -> Mesh {
    to_mesh(match part {
        Part::Skin => geometry::skin(look, pose),
        Part::Brows => geometry::brows(look, pose),
        Part::Mouth => geometry::mouth(look, pose),
        Part::Hair => geometry::hair(look, pose),
    })
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let look = Look::from_seed(shell::look());
    let pose = Expression::default();
    let mut material = |roughness: f32, reflectance: f32| {
        materials.add(StandardMaterial {
            perceptual_roughness: roughness,
            reflectance,
            ..default()
        })
    };
    let matte = material(0.62, 0.35);
    let hairy = material(0.8, 0.2);
    let wet = material(0.12, 0.6);

    let head = commands
        .spawn((Head, Transform::default(), Visibility::default()))
        .with_children(|head| {
            for (part, material) in [
                (Part::Skin, &matte),
                (Part::Brows, &hairy),
                (Part::Mouth, &matte),
                (Part::Hair, &hairy),
            ] {
                head.spawn((
                    part,
                    Mesh3d(meshes.add(part_mesh(part, &look, &pose))),
                    MeshMaterial3d(material.clone()),
                ));
            }
            for left in [true, false] {
                head.spawn((
                    Eye { left },
                    Mesh3d(meshes.add(to_mesh(geometry::eyeball(&look, 1.0, 0.0)))),
                    MeshMaterial3d(wet.clone()),
                ));
            }
            let drop = meshes.add(Sphere::new(1.0));
            for i in 0..DROPS {
                head.spawn((
                    Drop(i),
                    Mesh3d(drop.clone()),
                    MeshMaterial3d(wet.clone()),
                    Transform::from_scale(Vec3::ZERO),
                ));
            }
        })
        .id();
    commands
        .spawn((Rig, Transform::default(), Visibility::default()))
        .add_child(head)
        .with_children(|rig| {
            rig.spawn((
                Bust,
                Mesh3d(meshes.add(to_mesh(geometry::bust(&look)))),
                MeshMaterial3d(material(0.85, 0.2)),
            ));
            rig.spawn((
                Camera3d::default(),
                Projection::from(PerspectiveProjection {
                    fov: 0.50,
                    near: 0.05,
                    far: 120.0,
                    ..default()
                }),
                bevy::core_pipeline::tonemapping::Tonemapping::AcesFitted,
                Transform::from_xyz(0.0, 0.0, CAMERA_DISTANCE)
                    .looking_at(Vec3::new(0.0, -0.012, 0.0), Vec3::Y),
            ));
            // A soft key light that travels with the face, or it would be
            // unreadable in dark corners.
            rig.spawn((
                PointLight {
                    intensity: 19_000.0,
                    range: 2.0,
                    radius: 0.1,
                    ..default()
                },
                Transform::from_xyz(-0.35, 0.35, 0.62),
            ));
            rig.spawn((
                PointLight {
                    intensity: 9_000.0,
                    range: 2.0,
                    color: Color::srgb(0.6, 0.75, 1.0),
                    ..default()
                },
                Transform::from_xyz(0.45, 0.15, -0.25),
            ));
            rig.spawn((
                MuzzleLight,
                PointLight {
                    intensity: 0.0,
                    range: 6.0,
                    color: Color::srgb(1.0, 0.72, 0.35),
                    ..default()
                },
                Transform::from_xyz(-0.10, -0.22, 0.50),
            ));
        });
    commands.spawn((
        FarLight,
        PointLight {
            intensity: 0.0,
            range: 14.0,
            color: Color::srgb(1.0, 0.8, 0.5),
            ..default()
        },
        Transform::default(),
    ));
}

type Placed<'w, 's, Marker> = Single<'w, 's, &'static mut Transform, With<Marker>>;

#[expect(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut placed: ParamSet<(
        Placed<Rig>,
        Placed<Head>,
        Query<(&Eye, &Mesh3d, &mut Transform)>,
        Query<(&Drop, &mut Transform)>,
        Placed<FarLight>,
    )>,
    parts: Query<(&Part, &Mesh3d)>,
    bust: Single<&Mesh3d, With<Bust>>,
    mut lights: ParamSet<(
        Single<&mut PointLight, With<MuzzleLight>>,
        Single<&mut PointLight, With<FarLight>>,
    )>,
    mut shown_look: Local<Option<u32>>,
) {
    let seed = game.own_view().map_or_else(shell::look, |p| p.look);
    let look = Look::from_seed(seed);
    let new_look = shown_look.replace(seed) != Some(seed);

    let situation = game.situation();
    let mut pose = game.mood.update(&situation, time.delta_secs());
    if let Some(name) = shell::pose() {
        pose = named_pose(&name).unwrap_or(pose);
    }

    for (part, mesh) in &parts {
        // Hair only moves where it is a beard on a moving jaw.
        if *part != Part::Hair || look.beard || new_look {
            // Replacing an existing asset can only fail for stale handles.
            let _ = meshes.insert(&mesh.0, part_mesh(*part, &look, &pose));
        }
    }
    if new_look {
        let _ = meshes.insert(&bust.0, to_mesh(geometry::bust(&look)));
    }
    for (eye, mesh, mut transform) in &mut placed.p2() {
        let _ = meshes.insert(
            &mesh.0,
            to_mesh(geometry::eyeball(&look, pose.pupil, pose.blood)),
        );
        let gaze = pose.gaze.clamp(
            Vec2::splat(-geometry::MAX_GAZE),
            Vec2::splat(geometry::MAX_GAZE),
        );
        *transform = Transform::from_translation(geometry::eye_center(&look, eye.left))
            .with_rotation(Quat::from_euler(EulerRot::YXZ, gaze.x, -gaze.y, 0.0));
    }
    let drops: Vec<_> = geometry::sweat(&look, &pose, time.elapsed_secs()).collect();
    for (drop, mut transform) in &mut placed.p3() {
        let (at, size) = drops.get(drop.0).copied().unwrap_or_default();
        *transform = Transform::from_translation(at).with_scale(Vec3::new(0.8, 1.15, 0.7) * size);
    }

    // Face space looks along +z, the simulation's yaw 0 along -z.
    **placed.p0() = Transform::from_translation(sim::world::eye(game.pos))
        .with_rotation(Quat::from_rotation_y(game.yaw + PI));
    // The head turns on the neck, not around its own middle.
    let neck = Vec3::new(0.0, -0.09, -0.03);
    let turn = Quat::from_euler(EulerRot::YXZ, pose.head.x, -pose.head.y, -pose.head.z);
    **placed.p1() =
        Transform::from_translation(neck + turn * -neck + pose.shake).with_rotation(turn);

    lights.p0().intensity = game.flash * 150_000.0;
    let (at, brightness) = game.far_flash;
    lights.p1().intensity = brightness * 2_000_000.0;
    placed.p4().translation = Vec3::new(at.x, 1.4, at.y);
}

/// Fixed expressions for `?pose=`.
fn named_pose(name: &str) -> Option<Expression> {
    let calm = Expression::default();
    Some(match name {
        "calm" => calm,
        "fear" => Expression {
            brow_raise: Vec2::splat(0.7),
            brow_anger: -1.0,
            lids: 1.35,
            pupil: 1.5,
            mouth_open: 0.2,
            smile: -0.6,
            teeth: 0.7,
            sweat: 1.0,
            pallor: 0.5,
            ..calm
        },
        "pain" => Expression {
            brow_raise: Vec2::splat(-0.6),
            brow_anger: 0.8,
            lids: 0.2,
            squint: 1.0,
            mouth_open: 0.5,
            mouth_width: 0.8,
            smile: -0.6,
            teeth: 0.8,
            flush: 0.6,
            blood: 0.6,
            head: Vec3::new(-0.25, 0.1, 0.1),
            ..calm
        },
        "joy" => Expression {
            brow_raise: Vec2::new(0.5, 0.3),
            lids: 0.75,
            squint: 0.6,
            mouth_open: 0.55,
            mouth_width: 0.9,
            smile: 1.0,
            ..calm
        },
        "aim" => Expression {
            brow_raise: Vec2::splat(-0.2),
            brow_anger: 0.55,
            lids: 0.62,
            squint: 0.7,
            pupil: 0.65,
            smirk: 0.8,
            ..calm
        },
        "fire" => Expression {
            brow_raise: Vec2::splat(-0.35),
            brow_anger: 1.0,
            lids: 0.6,
            squint: 0.6,
            mouth_width: 0.6,
            teeth: 1.0,
            ..calm
        },
        "left" => Expression {
            gaze: Vec2::new(0.42, 0.0),
            head: Vec3::new(0.2, 0.0, 0.0),
            ..calm
        },
        "wrecked" => Expression {
            blood: 0.98,
            pallor: 0.7,
            brow_anger: -0.5,
            lids: 0.75,
            smile: -0.4,
            ..calm
        },
        "dead" => Expression {
            lids: 0.12,
            gaze: Vec2::new(0.1, 0.5),
            mouth_open: 0.3,
            head: Vec3::new(0.12, -0.3, 0.38),
            pallor: 0.8,
            blood: 1.0,
            ..calm
        },
        _ => return None,
    })
}
