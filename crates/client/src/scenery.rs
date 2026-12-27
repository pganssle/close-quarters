//! The map as seen over the avatar's shoulder.

use crate::{avatar::to_mesh, game::Game};
use bevy::prelude::*;
use face::geometry::Shape;
use sim::{
    Map,
    map::{CRATE_HEIGHT, Floor, PickupKind, TILE, Tile, WALL_HEIGHT},
};

#[derive(Component)]
pub struct Scenery;

#[derive(Component)]
pub struct Pickup(usize);

pub fn setup(mut commands: Commands) {
    commands.spawn((
        DirectionalLight {
            illuminance: 5_000.0,
            ..default()
        },
        Transform::from_xyz(4.0, 9.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Replaces the scenery when a match starts on another map.
#[expect(clippy::too_many_arguments)]
pub fn rebuild(
    game: Res<Game>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun: Single<&mut DirectionalLight>,
    old: Query<Entity, With<Scenery>>,
    mut built: Local<u32>,
) {
    if *built == game.map_version {
        return;
    }
    *built = game.map_version;
    for entity in &old {
        commands.entity(entity).despawn();
    }

    let theme = game.map.theme;
    let [r, g, b] = theme.sky;
    clear.0 = Color::srgb(r, g, b);
    ambient.brightness = 1_100.0 * theme.ambient;
    ambient.color = Color::srgb(0.85, 0.9, 1.0);
    sun.illuminance = if theme.indoor {
        2_500.0
    } else {
        6_000.0 * theme.ambient
    };

    let material = materials.add(StandardMaterial {
        perceptual_roughness: 0.95,
        reflectance: 0.15,
        ..default()
    });
    commands.spawn((
        Scenery,
        Mesh3d(meshes.add(to_mesh(build(&game.map)))),
        MeshMaterial3d(material),
    ));
    let cube = meshes.add(Cuboid::new(0.36, 0.36, 0.36));
    for (i, pickup) in game.map.pickups.iter().enumerate() {
        let color = match pickup.kind {
            PickupKind::Health => Color::srgb(0.9, 0.15, 0.2),
            PickupKind::Ammo => Color::srgb(0.85, 0.7, 0.2),
            PickupKind::Gun(_) => Color::srgb(0.25, 0.6, 0.95),
        };
        commands.spawn((
            Scenery,
            Pickup(i),
            Mesh3d(cube.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                emissive: color.to_linear() * 0.6,
                ..default()
            })),
            Transform::from_xyz(pickup.pos.x, 0.6, pickup.pos.y),
        ));
    }
}

pub fn show_pickups(
    game: Res<Game>,
    time: Res<Time>,
    mut pickups: Query<(&Pickup, &mut Transform, &mut Visibility)>,
) {
    for (pickup, mut transform, mut visibility) in &mut pickups {
        transform.rotation = Quat::from_rotation_y(time.elapsed_secs() * 1.5);
        let there = game
            .snapshot
            .as_ref()
            .and_then(|s| s.pickups.get(pickup.0).copied());
        *visibility = if there.unwrap_or(true) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn build(map: &Map) -> Shape {
    let mut shape = Shape::default();
    let wall = Vec3::from_array(map.theme.wall).powf(2.2);
    for z in 0..map.size.y {
        for x in 0..map.size.x {
            let at = IVec2::new(x, z);
            // A little variation keeps large surfaces from looking flat, and
            // gives the eye something to judge turning speed by.
            let vary = 0.85 + ((x * 7 + z * 13) % 5) as f32 * 0.06;
            let min = at.as_vec2() * TILE;
            match map.tile(at) {
                Tile::Floor(floor) => {
                    let color = match floor {
                        Floor::Concrete => Vec3::new(0.16, 0.155, 0.15),
                        Floor::Grass => Vec3::new(0.07, 0.17, 0.04),
                        Floor::Metal => Vec3::new(0.10, 0.13, 0.17),
                        Floor::Water => Vec3::new(0.03, 0.14, 0.24),
                    };
                    top(&mut shape, min, 0.0, color * vary);
                    if map.theme.indoor {
                        ceiling(&mut shape, min, wall * 0.35 * vary);
                    }
                }
                Tile::Wall => block(&mut shape, map, at, WALL_HEIGHT, wall * vary),
                Tile::Crate => {
                    top(&mut shape, min, 0.0, Vec3::splat(0.05));
                    block(
                        &mut shape,
                        map,
                        at,
                        CRATE_HEIGHT,
                        Vec3::new(0.30, 0.17, 0.07) * vary,
                    );
                }
            }
        }
    }
    shape
}

/// A box filling one tile, without the sides that face an equal box.
fn block(shape: &mut Shape, map: &Map, at: IVec2, height: f32, color: Vec3) {
    let min = at.as_vec2() * TILE;
    let (a, b) = (min, min + TILE);
    let tile = map.tile(at);
    let up = Vec3::Y * height;
    for (side, from, to) in [
        (IVec2::Y, Vec2::new(a.x, b.y), Vec2::new(b.x, b.y)),
        (IVec2::NEG_Y, Vec2::new(b.x, a.y), Vec2::new(a.x, a.y)),
        (IVec2::X, Vec2::new(b.x, b.y), Vec2::new(b.x, a.y)),
        (IVec2::NEG_X, Vec2::new(a.x, a.y), Vec2::new(a.x, b.y)),
    ] {
        let next = map.tile(at + side);
        if next == tile || next == Tile::Wall {
            continue;
        }
        let (from, to) = (Vec3::new(from.x, 0.0, from.y), Vec3::new(to.x, 0.0, to.y));
        let normal = Vec3::new(side.x as f32, 0.0, side.y as f32);
        // Darker towards the floor, where less light would reach.
        quad(
            shape,
            [from, to, to + up, from + up],
            normal,
            [color * 0.55, color],
        );
    }
    top(shape, min, height, color * 1.1);
}

fn top(shape: &mut Shape, min: Vec2, y: f32, color: Vec3) {
    let corner = |dx: f32, dz: f32| Vec3::new(min.x + dx * TILE, y, min.y + dz * TILE);
    let corners = [
        corner(0.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, 0.0),
        corner(0.0, 0.0),
    ];
    quad(shape, corners, Vec3::Y, [color, color]);
}

fn ceiling(shape: &mut Shape, min: Vec2, color: Vec3) {
    let corner = |dx: f32, dz: f32| Vec3::new(min.x + dx * TILE, WALL_HEIGHT, min.y + dz * TILE);
    let corners = [
        corner(0.0, 0.0),
        corner(1.0, 0.0),
        corner(1.0, 1.0),
        corner(0.0, 1.0),
    ];
    quad(shape, corners, Vec3::NEG_Y, [color, color]);
}

/// Corners run counter-clockwise from the bottom left. The colours are for
/// the lower and upper pair.
fn quad(shape: &mut Shape, corners: [Vec3; 4], normal: Vec3, [low, high]: [Vec3; 2]) {
    let base = shape.positions.len() as u32;
    shape.positions.extend(corners.map(|c| c.to_array()));
    shape.normals.extend([normal.to_array(); 4]);
    shape
        .colors
        .extend([low, low, high, high].map(|c| c.extend(1.0).to_array()));
    shape.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
}
