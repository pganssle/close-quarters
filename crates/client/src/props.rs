//! What missions of the campaign put on their maps: grilles, doors, switches.

use crate::{game::Game, scenery::Scenery};
use bevy::{
    asset::RenderAssetUsages,
    math::{ivec2, vec3},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{
    Map,
    campaign::{Gate, Mission, Prop},
    map::{TILE, Tile, WALL_HEIGHT, tile_center},
};
use std::f32::consts::FRAC_PI_2;

/// Boxes of one colour, given by their size and centre.
type Boxes = Vec<(Vec3, Vec3)>;

/// The turn after which the x axis runs along the wall that a doorway is in.
fn along_the_wall(map: &Map, at: IVec2) -> Quat {
    let shut = |at| map.tile(at) == Tile::Wall || map.gates.contains(&at);
    if shut(at + IVec2::X) && shut(at - IVec2::X) {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_y(FRAC_PI_2)
    }
}

/// The turn after which z points away from the wall next to a tile.
fn against_the_wall(map: &Map, at: IVec2) -> Quat {
    let walls = [
        (IVec2::NEG_Y, 0.0),
        (IVec2::NEG_X, FRAC_PI_2),
        (IVec2::Y, 2.0 * FRAC_PI_2),
        (IVec2::X, 3.0 * FRAC_PI_2),
    ];
    let wall = walls
        .into_iter()
        .find(|(side, _)| map.tile(at + *side) == Tile::Wall && !map.gates.contains(&(at + *side)));
    Quat::from_rotation_y(wall.map_or(0.0, |(_, turn)| turn))
}

fn bars() -> Boxes {
    let upright = (0..9).map(|i| {
        let x = (i as f32 + 0.5) / 9.0 * TILE - TILE / 2.0;
        (
            vec3(0.035, WALL_HEIGHT, 0.035),
            vec3(x, WALL_HEIGHT / 2.0, 0.0),
        )
    });
    let across = (0..7).map(|i| {
        let y = 0.1 + i as f32 * 0.5;
        (vec3(TILE, 0.05, 0.05), vec3(0.0, y, 0.0))
    });
    upright.chain(across).collect()
}

fn planks() -> Boxes {
    let height = WALL_HEIGHT / 4.0;
    (0..4)
        .map(|i| {
            let size = vec3(TILE, height - 0.03, if i % 2 == 0 { 0.16 } else { 0.12 });
            (size, vec3(0.0, (i as f32 + 0.5) * height, 0.0))
        })
        .collect()
}

pub fn furnish(
    mission: &Mission,
    map: &Map,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let cube = meshes.add(Cuboid::from_length(1.0));
    let mut paint = |color: Color, metallic: f32, glow: f32| {
        materials.add(StandardMaterial {
            base_color: color,
            metallic,
            perceptual_roughness: 0.55,
            emissive: color.to_linear() * glow,
            ..default()
        })
    };
    let steel = paint(Color::srgb(0.36, 0.38, 0.4), 0.7, 0.0);
    let yellow = paint(Color::srgb(0.75, 0.52, 0.1), 0.1, 0.0);
    let olive = paint(Color::srgb(0.2, 0.23, 0.13), 0.2, 0.0);
    let paper = paint(Color::srgb(0.8, 0.77, 0.68), 0.0, 0.0);
    let black = paint(Color::srgb(0.03, 0.03, 0.03), 0.0, 0.0);
    let lamp = paint(Color::srgb(1.0, 0.55, 0.15), 0.0, 6.0);
    let build = |commands: &mut Commands,
                 boxes: Boxes,
                 material: &Handle<StandardMaterial>,
                 place: Transform| {
        for (size, at) in boxes {
            commands.spawn((
                Scenery,
                Mesh3d(cube.clone()),
                MeshMaterial3d(material.clone()),
                place * Transform::from_translation(at).with_scale(size),
            ));
        }
    };

    let litter = Litter::new(meshes, materials);

    for (at, gate, _) in mission.gates {
        let at = IVec2::from(*at);
        let index = map.gates.iter().position(|other| *other == at);
        let open = index.is_some_and(|i| map.gate_open(i));
        let middle = tile_center(at);
        let place =
            Transform::from_xyz(middle.x, 0.0, middle.y).with_rotation(along_the_wall(map, at));
        if *gate == Gate::Barrier {
            let post = (vec3(0.22, 1.15, 0.22), vec3(-TILE / 2.0 + 0.12, 0.57, 0.0));
            build(commands, vec![post], &steel, place);
            if open {
                let raised = (vec3(0.09, 2.4, 0.09), vec3(-TILE / 2.0 + 0.12, 2.2, 0.0));
                build(commands, vec![raised], &yellow, place);
                continue;
            }
        }
        // What rolls up ends in a box under the ceiling.
        let housing = (vec3(TILE, 0.3, 0.36), vec3(0.0, WALL_HEIGHT - 0.15, 0.0));
        if *gate != Gate::Barrier {
            build(commands, vec![housing], &yellow, place);
        }
        if !open {
            let shut = match gate {
                Gate::Grille => bars(),
                Gate::Door => planks(),
                Gate::Barrier => boom(),
            };
            let material = if *gate == Gate::Barrier {
                &yellow
            } else {
                &steel
            };
            build(commands, shut, material, place);
        }
    }

    for (prop, at) in mission.props {
        let at = ivec2(at.0, at.1);
        let middle = tile_center(at);
        let turn = against_the_wall(map, at);
        let wall = middle + (turn * vec3(0.0, 0.0, -TILE / 2.0)).xz();
        let place = Transform::from_xyz(wall.x, 0.0, wall.y).with_rotation(turn);
        match prop {
            Prop::Switch => {
                let case = (vec3(0.34, 0.5, 0.14), vec3(0.0, 1.35, 0.07));
                let pipe = (vec3(0.05, 1.6, 0.05), vec3(0.0, 2.4, 0.04));
                build(commands, vec![case, pipe], &yellow, place);
                build(
                    commands,
                    vec![(vec3(0.05, 0.22, 0.12), vec3(0.0, 1.35, 0.18))],
                    &steel,
                    place,
                );
                build(
                    commands,
                    vec![(vec3(0.09, 0.09, 0.06), vec3(0.0, 1.72, 0.05))],
                    &lamp,
                    place,
                );
            }
            Prop::Key => {
                let board = (vec3(0.5, 0.3, 0.03), vec3(0.0, 1.5, 0.02));
                let hooks = (-1..=1).map(|i| {
                    let x = i as f32 * 0.15;
                    (vec3(0.02, 0.02, 0.05), vec3(x, 1.57, 0.05))
                });
                let tag = (vec3(0.07, 0.11, 0.012), vec3(0.0, 1.5, 0.07));
                build(commands, vec![board], &olive, place);
                build(commands, hooks.collect(), &steel, place);
                build(commands, vec![tag], &yellow, place);
            }
            Prop::Switchboard => {
                let mut frame = Vec::new();
                let mut lamps = Vec::new();
                let mut jacks = Vec::new();
                for bank in -2..=2 {
                    let x = bank as f32 * 0.82;
                    frame.push((vec3(0.78, 1.9, 0.3), vec3(x, 0.95, 0.15)));
                    frame.push((vec3(0.78, 0.05, 0.6), vec3(x, 0.8, 0.45)));
                    for i in 0..40 {
                        let at = vec3(
                            x - 0.31 + (i % 8) as f32 * 0.088,
                            1.05 + (i / 8) as f32 * 0.15,
                            0.31,
                        );
                        let lit = (i * 7 + bank * 3) % 11 == 0;
                        if lit { &mut lamps } else { &mut jacks }.push((Vec3::splat(0.03), at));
                    }
                }
                build(commands, frame, &olive, place);
                build(commands, lamps, &lamp, place);
                build(commands, jacks, &steel, place);
            }
            Prop::Register => {
                let top = (vec3(1.5, 0.06, 0.6), vec3(0.0, 0.86, 0.34));
                let sides = [-0.68, 0.68].map(|x| (vec3(0.06, 0.84, 0.56), vec3(x, 0.42, 0.34)));
                let book = (vec3(0.44, 0.07, 0.32), vec3(0.0, 0.92, 0.36));
                let pages = (vec3(0.4, 0.02, 0.29), vec3(0.0, 0.965, 0.36));
                build(commands, vec![top, sides[0], sides[1]], &olive, place);
                build(commands, vec![book], &black, place);
                build(commands, vec![pages], &paper, place);
            }
            Prop::Stretcher => {
                let place = Transform::from_xyz(middle.x, PARKED, middle.y);
                let stretcher = litter.build(commands);
                commands.entity(stretcher).insert(place);
            }
            Prop::Telephone => {
                let case = (vec3(0.3, 0.42, 0.16), vec3(0.0, 1.4, 0.08));
                let bells = (vec3(0.2, 0.07, 0.07), vec3(0.0, 1.66, 0.09));
                let cradle = (vec3(0.09, 0.05, 0.1), vec3(-0.2, 1.52, 0.1));
                let handset = (vec3(0.05, 0.26, 0.06), vec3(-0.2, 1.42, 0.15));
                let crank = (vec3(0.08, 0.03, 0.03), vec3(0.19, 1.36, 0.1));
                let line = (vec3(0.03, 1.6, 0.03), vec3(0.06, 2.45, 0.03));
                build(commands, vec![case, line], &olive, place);
                build(commands, vec![bells, cradle, crank], &steel, place);
                build(commands, vec![handset], &black, place);
            }
        }
    }
    let cloth = materials.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.79, 0.76),
        perceptual_roughness: 0.95,
        reflectance: 0.1,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let hung = meshes.add(sheet());
    for (from, to) in mission.rails {
        let (from, to) = (tile_center((*from).into()), tile_center((*to).into()));
        let middle = (from + to) / 2.0;
        let length = from.distance(to);
        let place = Transform::from_xyz(middle.x, SHEET_TOP + 0.05, middle.y)
            .with_rotation(Quat::from_rotation_y(sim::yaw_towards(to - from)));
        let pipe = (vec3(0.05, 0.05, length), Vec3::ZERO);
        build(commands, vec![pipe], &steel, place);
    }
    for i in 0..map.sheets().count() + mission.rails.len() {
        commands.spawn((
            Scenery,
            Sheet(i),
            Mesh3d(hung.clone()),
            MeshMaterial3d(cloth.clone()),
            Transform::from_scale(Vec3::ZERO),
        ));
    }
    if let (Some(from), Some(to)) = (mission.truck.first(), mission.truck.last()) {
        let (from, to) = (tile_center((*from).into()), tile_center((*to).into()));
        // A pair of rails in either lane.
        let middle = (from + to) / 2.0;
        let place = Transform::from_xyz(middle.x, 0.0, middle.y);
        let rails = [-0.55, 0.55, TILE - 0.55, TILE + 0.55];
        let rails = rails.map(|z| {
            let size = vec3(from.distance(to) + TILE, 0.04, 0.07);
            (size, vec3(0.0, 0.02, z))
        });
        build(commands, rails.to_vec(), &steel, place);
        let body = commands
            .spawn((Scenery, Truck, Transform::default(), Visibility::Hidden))
            .id();
        let mut load = |boxes: Boxes, material: &Handle<StandardMaterial>| {
            for (size, at) in boxes {
                let part = commands.spawn((
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(at).with_scale(size),
                ));
                let part = part.id();
                commands.entity(body).add_child(part);
            }
        };
        // Drives along the x axis.
        load(
            vec![
                (vec3(1.5, 1.5, 1.8), vec3(1.75, 1.35, 0.0)),
                (vec3(0.7, 0.8, 1.7), vec3(2.6, 0.95, 0.0)),
                (vec3(3.3, 0.25, 1.9), vec3(-0.7, 0.9, 0.0)),
                (vec3(3.2, 1.3, 1.85), vec3(-0.7, 1.7, 0.0)),
            ],
            &olive,
        );
        let wheels = [-1.8, -0.9, 2.2]
            .into_iter()
            .flat_map(|x| [-0.8, 0.8].map(|z| (vec3(0.75, 0.75, 0.28), vec3(x, 0.38, z))));
        load(wheels.collect(), &black);
        let lights = [-0.6, 0.6].map(|z| (vec3(0.05, 0.16, 0.2), vec3(2.96, 0.95, z)));
        load(lights.to_vec(), &lamp);
    }
    for carriers in mission.stretchers {
        let stretcher = litter.build(commands);
        let carried = Carried {
            carriers: *carriers,
        };
        commands.entity(stretcher).insert(carried);
    }
}

/// The boom of a barrier. Its post is on the left.
fn boom() -> Boxes {
    vec![
        (vec3(TILE, 0.12, 0.08), vec3(0.0, 1.0, 0.0)),
        (vec3(TILE, 0.05, 0.05), vec3(0.0, 0.55, 0.0)),
    ]
}

#[derive(Component)]
pub struct Truck;

pub fn drive(
    game: Res<Game>,
    time: Res<Time>,
    truck: Option<Single<(&mut Transform, &mut Visibility), With<Truck>>>,
) {
    let Some(truck) = truck else {
        return;
    };
    let (mut transform, mut visibility) = truck.into_inner();
    let Some(at) = game.scene().and_then(|scene| scene.truck) else {
        *visibility = Visibility::Hidden;
        return;
    };
    let target = vec3(at.x, 0.0, at.y);
    let blend = if *visibility == Visibility::Hidden || transform.translation.distance(target) > 3.0
    {
        1.0
    } else {
        1.0 - (-time.delta_secs() / 0.06).exp()
    };
    *visibility = Visibility::Inherited;
    transform.translation = transform.translation.lerp(target, blend);
}

/// Where the camera ends up when Vale folds it away, relative to the head.
const FOLDED: Vec3 = vec3(0.05, -0.27, 0.27);
/// Seconds after the release until Vale reaches for it, and how long it takes.
const FOLD_AFTER: f32 = 2.4;
const FOLD_TIME: f32 = 2.2;

/// Once released, Vale folds the camera down to their chest.
#[expect(clippy::type_complexity)]
pub fn fold_camera(
    game: Res<Game>,
    time: Res<Time>,
    camera: Single<&mut Transform, (With<Camera3d>, With<DistanceFog>, With<Children>)>,
    mut since: Local<f32>,
) {
    if !game.released() {
        *since = 0.0;
        return;
    }
    *since += time.delta_secs();
    let t = ((*since - FOLD_AFTER) / FOLD_TIME).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let mut transform = camera.into_inner();
    let folded = Transform::from_translation(FOLDED).looking_at(vec3(0.0, 0.0, 0.03), Vec3::Y);
    transform.translation = transform.translation.lerp(folded.translation, t);
    transform.rotation = transform.rotation.slerp(folded.rotation, t);
}

/// How high sheets hang, and how far down they reach.
const SHEET_TOP: f32 = 2.6;
const SHEET_BOTTOM: f32 = 0.35;

/// One of the sheets that are in the room, counted along the rails.
#[derive(Component)]
pub struct Sheet(usize);

/// A piece of cloth in folds, one metre long and high, hanging down from the
/// origin along the x axis.
fn sheet() -> Mesh {
    const FOLDS: u32 = 32;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=FOLDS {
        let x = i as f32 / FOLDS as f32;
        let phase = x * 26.0;
        // The folds open out towards the hem.
        for (y, depth) in [(0.0, 0.025), (-1.0, 0.07)] {
            positions.push([x - 0.5, y, phase.sin() * depth]);
            let slope = phase.cos() * depth * 26.0 / 1.9;
            normals.push(vec3(-slope, 0.0, 1.0).normalize().to_array());
        }
        if i > 0 {
            let at = i * 2;
            indices.extend([at - 2, at - 1, at, at, at - 1, at + 1]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

pub fn move_sheets(game: Res<Game>, mut hung: Query<(&Sheet, &mut Transform)>) {
    let sheets: Vec<(Vec2, Vec2)> = game.map.sheets().collect();
    for (sheet, mut transform) in &mut hung {
        let Some((from, to)) = sheets.get(sheet.0).copied() else {
            transform.scale = Vec3::ZERO;
            continue;
        };
        let middle = (from + to) / 2.0;
        let turn = sim::yaw_towards(to - from) + FRAC_PI_2;
        let length = from.distance(to).max(0.001);
        *transform = Transform::from_xyz(middle.x, SHEET_TOP, middle.y)
            .with_rotation(Quat::from_rotation_y(turn))
            .with_scale(vec3(length, SHEET_TOP - SHEET_BOTTOM, 1.0));
    }
}

/// Height of a stretcher that stands on its own legs.
const PARKED: f32 = 0.45;
/// Height at which it is carried.
const HELD: f32 = 0.78;

/// A stretcher on its way, between the one in front and the one behind.
#[derive(Component)]
pub struct Carried {
    carriers: (&'static str, &'static str),
}

/// What stretchers are made of. They lie along the z axis, head first.
struct Litter {
    parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>, Transform)>,
}

impl Litter {
    fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        let mut cloth = |r, g, b| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                perceptual_roughness: 0.95,
                reflectance: 0.1,
                ..default()
            })
        };
        let (canvas, blanket) = (cloth(0.32, 0.35, 0.22), cloth(0.42, 0.13, 0.11));
        let (steel, skin) = (cloth(0.4, 0.4, 0.42), cloth(0.5, 0.33, 0.25));
        let (hair, pillow) = (cloth(0.07, 0.05, 0.04), cloth(0.7, 0.69, 0.64));
        let cube = meshes.add(Cuboid::from_length(1.0));
        let pole = meshes.add(Cylinder::new(0.022, 2.3));
        let body = meshes.add(Capsule3d::new(0.5, 1.0));
        let ball = meshes.add(Sphere::new(0.5));
        let along = Quat::from_rotation_x(FRAC_PI_2);
        let part = |mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>, place| {
            (mesh.clone(), material.clone(), place)
        };
        let mut parts = vec![
            part(
                &cube,
                &canvas,
                Transform::from_scale(vec3(0.54, 0.025, 1.85)),
            ),
            // Legs and trunk under a blanket.
            part(
                &body,
                &blanket,
                Transform::from_xyz(0.0, 0.1, 0.12)
                    .with_rotation(along)
                    .with_scale(vec3(0.44, 0.76, 0.24)),
            ),
            part(
                &body,
                &blanket,
                Transform::from_xyz(0.0, 0.13, -0.28)
                    .with_rotation(along)
                    .with_scale(vec3(0.5, 0.3, 0.3)),
            ),
            part(
                &cube,
                &pillow,
                Transform::from_xyz(0.0, 0.05, -0.76).with_scale(vec3(0.42, 0.08, 0.28)),
            ),
            part(
                &ball,
                &skin,
                Transform::from_xyz(0.0, 0.17, -0.72).with_scale(vec3(0.17, 0.2, 0.23)),
            ),
            part(
                &ball,
                &hair,
                Transform::from_xyz(0.0, 0.165, -0.76).with_scale(vec3(0.185, 0.185, 0.2)),
            ),
        ];
        for side in [-0.29, 0.29] {
            parts.push(part(
                &pole,
                &steel,
                Transform::from_xyz(side, 0.0, 0.0).with_rotation(along),
            ));
            for end in [-0.7, 0.7] {
                parts.push(part(
                    &cube,
                    &steel,
                    Transform::from_xyz(side, -PARKED / 2.0, end)
                        .with_scale(vec3(0.03, PARKED, 0.03)),
                ));
            }
        }
        Self { parts }
    }

    fn build(&self, commands: &mut Commands) -> Entity {
        let mut stretcher = commands.spawn((Scenery, Transform::default(), Visibility::default()));
        stretcher.with_children(|stretcher| {
            for (mesh, material, place) in &self.parts {
                stretcher.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    *place,
                ));
            }
        });
        stretcher.id()
    }
}

/// Keeps stretchers between those who carry them.
pub fn carry(
    game: Res<Game>,
    time: Res<Time>,
    mut stretchers: Query<(&Carried, &mut Transform, &mut Visibility)>,
) {
    for (carried, mut transform, mut visibility) in &mut stretchers {
        let (front, rear) = carried.carriers;
        let find = |name| game.opponents().find(|p| p.name == name);
        let Some((front, rear)) = find(front).zip(find(rear)) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let height = if front.alive() && rear.alive() {
            HELD
        } else {
            0.06
        };
        let middle = (front.pos + rear.pos) / 2.0;
        let way = front.pos - rear.pos;
        let target = vec3(middle.x, height, middle.y);
        // Glides like the people who carry it, unless a checkpoint moved them.
        let first = *visibility == Visibility::Hidden;
        let blend = if first || transform.translation.distance(target) > 3.0 {
            1.0
        } else {
            1.0 - (-time.delta_secs() / 0.06).exp()
        };
        *visibility = Visibility::Inherited;
        transform.translation = transform.translation.lerp(target, blend);
        let turn = Quat::from_rotation_y(sim::yaw_towards(way));
        transform.rotation = transform.rotation.slerp(turn, blend);
    }
}
