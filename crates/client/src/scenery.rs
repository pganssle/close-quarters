//! The map as seen over the avatar's shoulder.

use crate::{
    assets::{self, Surface, model, surface},
    game::Game,
    props,
};
use bevy::{
    asset::RenderAssetUsages,
    light::CascadeShadowConfigBuilder,
    math::{ivec2, vec2, vec3},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{
    Map, Weapon,
    map::{CRATE_HEIGHT, Floor, PickupKind, TILE, Tile, WALL_HEIGHT, tile_center},
};
use std::f32::consts::FRAC_PI_2;

#[derive(Clone)]
pub struct Prop {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
}

/// Everything maps are made from.
#[derive(Resource)]
pub struct Kit {
    surfaces: Vec<Handle<StandardMaterial>>,
    crate_: Prop,
    lamp: Prop,
    medical: Prop,
    ammo: Prop,
    pub pistol: Prop,
    pub shotgun: Prop,
    pub rifle: Prop,
}

pub fn load(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let concrete = surface!("textures/concrete_wall_008");
    let surfaces = MATERIALS
        .map(|material| match material {
            Material::Concrete => surface!("textures/concrete_floor_worn_001"),
            Material::Grass => surface!("textures/aerial_grass_rock"),
            Material::Metal => surface!("textures/metal_plate_02"),
            Material::Iron => surface!("textures/corrugated_iron_02"),
            Material::Stone => surface!("textures/mossy_stone_wall"),
            Material::Brick => surface!("textures/red_brick_03"),
            Material::Ceiling | Material::Water => concrete,
        })
        .into_iter()
        .zip(MATERIALS)
        .map(|(surface, material)| {
            if material == Material::Water {
                return materials.add(StandardMaterial {
                    base_color: Color::srgb(0.03, 0.09, 0.13),
                    perceptual_roughness: 0.08,
                    reflectance: 0.8,
                    ..default()
                });
            }
            materials.add(assets::material(&surface, &mut images))
        })
        .collect();
    let mut prop = |mesh: &[u8], surface: Surface| Prop {
        mesh: meshes.add(assets::mesh(mesh)),
        material: materials.add(assets::material(&surface, &mut images)),
    };
    let crate_ = prop(
        model!("props/wooden_crate_02"),
        surface!("props/wooden_crate_02"),
    );
    let lamp = prop(
        model!("props/hanging_industrial_lamp"),
        surface!("props/hanging_industrial_lamp"),
    );
    let medical = prop(model!("props/medical_box"), surface!("props/medical_box"));
    let ammo = prop(model!("props/ammo_box"), surface!("props/ammo_box"));
    let pistol = prop(
        model!("props/service_pistol"),
        surface!("props/service_pistol"),
    );
    let rifle = prop(
        model!("props/bolt_action_rifle_7_62"),
        surface!("props/bolt_action_rifle_7_62"),
    );
    // Its texture is a patch of the crate's.
    let shotgun = Prop {
        mesh: meshes.add(assets::mesh(model!("props/shotgun"))),
        material: crate_.material.clone(),
    };
    commands.insert_resource(Kit {
        surfaces,
        crate_,
        lamp,
        medical,
        ammo,
        pistol,
        shotgun,
        rifle,
    });
}

#[derive(Component)]
pub struct Scenery;

#[derive(Component)]
pub struct Pickup(usize);

#[derive(Component)]
pub struct Dropped;

/// Shines from a gate that waits for the player.
#[derive(Component)]
pub struct GateLight;

const GATE_COLOR: Color = Color::srgb(0.45, 1.0, 0.8);

pub fn setup(mut commands: Commands) {
    commands.spawn((
        GateLight,
        PointLight {
            intensity: 0.0,
            range: 16.0,
            color: GATE_COLOR,
            ..default()
        },
        Transform::default(),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 5_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(6.0, 7.0, 3.5).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 30.0,
            ..default()
        }
        .build(),
    ));
}

/// Replaces the scenery when a match starts on another map.
#[expect(clippy::too_many_arguments)]
pub fn rebuild(
    game: Res<Game>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    kit: Res<Kit>,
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
    ambient.brightness = if theme.indoor { 1_200.0 } else { 1_900.0 } * theme.ambient;
    ambient.color = Color::srgb(0.85, 0.9, 1.0);
    sun.illuminance = if theme.indoor {
        2_500.0
    } else {
        13_000.0 * theme.ambient
    };
    // The sun has only just come up.
    sun.color = Color::srgb(1.0, 0.84, 0.66);

    for (surface, shape) in build(&game.map) {
        if shape.positions.is_empty() {
            continue;
        }
        commands.spawn((
            Scenery,
            Mesh3d(meshes.add(shape.into_mesh())),
            MeshMaterial3d(kit.surfaces[surface as usize].clone()),
        ));
    }

    let tiles = (0..game.map.size.y).flat_map(|z| (0..game.map.size.x).map(move |x| ivec2(x, z)));
    for at in tiles {
        let center = tile_center(at);
        let odd = (at.x * 5 + at.y * 3) % 4;
        match game.map.tile(at) {
            Tile::Crate => {
                // Two crates side by side fill a tile.
                let turn = Quat::from_rotation_y(odd as f32 * FRAC_PI_2);
                for side in [-0.5, 0.5] {
                    commands.spawn((
                        Scenery,
                        Mesh3d(kit.crate_.mesh.clone()),
                        MeshMaterial3d(kit.crate_.material.clone()),
                        Transform::from_translation(
                            vec3(center.x, 0.0, center.y) + turn * vec3(side, 0.0, 0.0),
                        )
                        .with_rotation(turn)
                        .with_scale(vec3(
                            1.0 / 0.53,
                            CRATE_HEIGHT / 0.46,
                            2.0 / 1.17,
                        )),
                    ));
                }
            }
            Tile::Floor(_) if theme.indoor && at.x % 5 == 2 && at.y % 5 == 2 => {
                commands.spawn((
                    Scenery,
                    Mesh3d(kit.lamp.mesh.clone()),
                    MeshMaterial3d(kit.lamp.material.clone()),
                    Transform::from_xyz(center.x, WALL_HEIGHT, center.y),
                ));
                commands.spawn((
                    Scenery,
                    PointLight {
                        intensity: 130_000.0 * theme.ambient,
                        range: 11.0,
                        color: Color::srgb(1.0, 0.82, 0.6),
                        ..default()
                    },
                    Transform::from_xyz(center.x, WALL_HEIGHT - 1.0, center.y),
                ));
            }
            _ => {}
        }
    }

    if let Some(mission) = game.map.mission {
        props::furnish(
            mission,
            &game.map,
            &mut commands,
            &mut meshes,
            &mut materials,
        );
    }
    for (i, gate) in game.map.gates.iter().enumerate() {
        if game.map.mission.is_some() {
            break;
        }
        let at = tile_center(*gate);
        // An open gate is a glowing frame, a shut one a dull slab.
        let (size, y, color, glow) = if game.map.gate_open(i) {
            let size = Vec3::new(TILE * 0.3, 0.15, TILE);
            (size, WALL_HEIGHT - 0.1, GATE_COLOR, 6.0)
        } else {
            let size = Vec3::new(TILE + 0.04, WALL_HEIGHT * 0.9, TILE * 0.8);
            (size, WALL_HEIGHT * 0.45, Color::srgb(0.16, 0.17, 0.2), 0.0)
        };
        commands.spawn((
            Scenery,
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                emissive: color.to_linear() * glow,
                ..default()
            })),
            Transform::from_xyz(at.x, y, at.y),
        ));
    }
    for (i, pickup) in game.map.pickups.iter().enumerate() {
        let (prop, scale) = match pickup.kind {
            PickupKind::Health => (&kit.medical, 0.9),
            PickupKind::Ammo => (&kit.ammo, 1.6),
            PickupKind::Gun(Weapon::Shotgun) => (&kit.shotgun, 1.0),
            PickupKind::Gun(Weapon::Rifle) => (&kit.rifle, 1.0),
            PickupKind::Gun(_) => (&kit.pistol, 2.0),
        };
        commands.spawn((
            Scenery,
            Pickup(i),
            Mesh3d(prop.mesh.clone()),
            MeshMaterial3d(prop.material.clone()),
            Transform::from_xyz(pickup.pos.x, 0.8, pickup.pos.y).with_scale(Vec3::splat(scale)),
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

/// Lays out what the dead have left behind.
pub fn show_drops(
    mut commands: Commands,
    game: Res<Game>,
    kit: Res<Kit>,
    mut boxes: Query<(Entity, &mut Transform), With<Dropped>>,
) {
    let drops = game.snapshot.as_ref().map_or(&[][..], |s| &s.drops);
    let mut left = drops.iter().map(|at| {
        let turn = Quat::from_rotation_y(at.x * 7.0 + at.y * 3.0);
        Transform::from_xyz(at.x, game.map.ground(*at) + 0.05, at.y).with_rotation(turn)
    });
    for (entity, mut transform) in &mut boxes {
        match left.next() {
            Some(place) => *transform = place,
            None => commands.entity(entity).despawn(),
        }
    }
    for place in left {
        commands.spawn((
            Dropped,
            Mesh3d(kit.ammo.mesh.clone()),
            MeshMaterial3d(kit.ammo.material.clone()),
            place,
        ));
    }
}

pub fn show_gate(
    game: Res<Game>,
    time: Res<Time>,
    light: Single<(&mut PointLight, &mut Transform), With<GateLight>>,
) {
    let (mut light, mut transform) = light.into_inner();
    let Some(at) = game.beacon() else {
        light.intensity = 0.0;
        return;
    };
    let (color, intensity) = if game.map.mission.is_some() {
        // Not in Vale's face.
        let near = ((at.distance(game.pos) - 1.5) / 3.0).clamp(0.0, 1.0);
        (Color::srgb(1.0, 0.7, 0.35), 90_000.0 * near)
    } else {
        (GATE_COLOR, 300_000.0)
    };
    light.color = color;
    light.intensity = intensity * (1.0 + 0.35 * (time.elapsed_secs() * 2.8).sin());
    transform.translation = Vec3::new(at.x, 1.7, at.y);
}

/// What a part of the map is made of. Indexes [`Kit::surfaces`].
#[derive(Clone, Copy, PartialEq)]
enum Material {
    Concrete,
    Grass,
    Metal,
    Water,
    Iron,
    Stone,
    Brick,
    Ceiling,
}

const MATERIALS: [Material; 8] = [
    Material::Concrete,
    Material::Grass,
    Material::Metal,
    Material::Water,
    Material::Iron,
    Material::Stone,
    Material::Brick,
    Material::Ceiling,
];

#[derive(Default)]
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Shape {
    fn into_mesh(self) -> Mesh {
        assets::with_tangents(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices)),
        )
    }

    /// Corners run counter-clockwise from the bottom left. `shade` darkens the
    /// lower and upper pair. The texture is laid out by position, so that it
    /// continues from one quad to the next.
    fn quad(&mut self, corners: [Vec3; 4], normal: Vec3, [low, high]: [f32; 2]) {
        let base = self.positions.len() as u32;
        self.positions.extend(corners.map(|c| c.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        self.uvs.extend(corners.map(|c| {
            let uv = if normal.y != 0.0 {
                vec2(c.x, c.z)
            } else {
                vec2(c.x * normal.z - c.z * normal.x, -c.y)
            };
            (uv / TEXTURE_SIZE).to_array()
        }));
        self.colors
            .extend([low, low, high, high].map(|c| [c, c, c, 1.0]));
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }

    fn flat(&mut self, at: IVec2, y: f32, shade: f32) {
        let min = at.as_vec2() * TILE;
        let corner = |dx: f32, dz: f32| vec3(min.x + dx * TILE, y, min.y + dz * TILE);
        let up = y < WALL_HEIGHT;
        let mut corners = [
            corner(0.0, 1.0),
            corner(1.0, 1.0),
            corner(1.0, 0.0),
            corner(0.0, 0.0),
        ];
        if !up {
            corners.reverse();
        }
        self.quad(corners, if up { Vec3::Y } else { Vec3::NEG_Y }, [shade; 2]);
    }
}

/// Metres covered by one repetition of a texture.
const TEXTURE_SIZE: f32 = 2.4;

/// The geometry of a map, by material.
fn build(map: &Map) -> impl Iterator<Item = (Material, Shape)> {
    let mut shapes = MATERIALS.map(|material| (material, Shape::default()));
    let walls = match map.theme.surface {
        sim::map::Surface::Iron => Material::Iron,
        sim::map::Surface::Stone => Material::Stone,
        sim::map::Surface::Brick => Material::Brick,
        sim::map::Surface::Concrete => Material::Ceiling,
    };
    for (x, z) in (0..map.size.y).flat_map(|z| (0..map.size.x).map(move |x| (x, z))) {
        let at = ivec2(x, z);
        // A little variation hides that the texture repeats, and gives the
        // eye something to judge turning speed by.
        let vary = 0.85 + ((x * 7 + z * 13) % 5) as f32 * 0.05;
        let tile = map.tile(at);
        if solid(map, at) {
            wall(&mut shapes[walls as usize].1, map, at, vary);
            continue;
        }
        let floor = match tile {
            Tile::Floor(Floor::Grass) => Material::Grass,
            Tile::Floor(Floor::Metal) => Material::Metal,
            Tile::Floor(Floor::Water) => Material::Water,
            _ => Material::Concrete,
        };
        shapes[floor as usize].1.flat(at, 0.0, vary);
        if map.theme.indoor {
            shapes[Material::Ceiling as usize]
                .1
                .flat(at, WALL_HEIGHT, 0.4 * vary);
        }
    }
    shapes.into_iter()
}

/// Whether a tile is filled up to the top. What shuts a doorway in a mission
/// is thinner than that.
fn solid(map: &Map, at: IVec2) -> bool {
    map.tile(at) == Tile::Wall && !(map.mission.is_some() && map.gates.contains(&at))
}

/// The sides of a wall tile that can be seen, and its top.
fn wall(shape: &mut Shape, map: &Map, at: IVec2, shade: f32) {
    let min = at.as_vec2() * TILE;
    let (a, b) = (min, min + TILE);
    let up = Vec3::Y * WALL_HEIGHT;
    for (side, from, to) in [
        (IVec2::Y, vec2(a.x, b.y), vec2(b.x, b.y)),
        (IVec2::NEG_Y, vec2(b.x, a.y), vec2(a.x, a.y)),
        (IVec2::X, vec2(b.x, b.y), vec2(b.x, a.y)),
        (IVec2::NEG_X, vec2(a.x, a.y), vec2(a.x, b.y)),
    ] {
        if solid(map, at + side) {
            continue;
        }
        let (from, to) = (vec3(from.x, 0.0, from.y), vec3(to.x, 0.0, to.y));
        let normal = vec3(side.x as f32, 0.0, side.y as f32);
        // Darker towards the floor, where less light would reach.
        shape.quad([from, to, to + up, from + up], normal, [shade * 0.6, shade]);
    }
    if !map.theme.indoor {
        shape.flat(at, WALL_HEIGHT - 0.001, shade);
    }
}
