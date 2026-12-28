//! What missions of the campaign put on their maps: grilles, doors, switches.

use crate::scenery::Scenery;
use bevy::{
    math::{ivec2, vec3},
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
    let lamp = paint(Color::srgb(1.0, 0.55, 0.15), 0.0, 6.0);
    let mut build = |boxes: Boxes, material: &Handle<StandardMaterial>, place: Transform| {
        for (size, at) in boxes {
            commands.spawn((
                Scenery,
                Mesh3d(cube.clone()),
                MeshMaterial3d(material.clone()),
                place * Transform::from_translation(at).with_scale(size),
            ));
        }
    };

    for (at, gate, _) in mission.gates {
        let at = IVec2::from(*at);
        let index = map.gates.iter().position(|other| *other == at);
        let open = index.is_some_and(|i| map.gate_open(i));
        let middle = tile_center(at);
        let place =
            Transform::from_xyz(middle.x, 0.0, middle.y).with_rotation(along_the_wall(map, at));
        // What rolls up ends in a box under the ceiling.
        let housing = (vec3(TILE, 0.3, 0.36), vec3(0.0, WALL_HEIGHT - 0.15, 0.0));
        build(vec![housing], &yellow, place);
        if !open {
            let shut = match gate {
                Gate::Grille => bars(),
                Gate::Door => planks(),
            };
            build(shut, &steel, place);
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
                build(vec![case, pipe], &yellow, place);
                build(
                    vec![(vec3(0.05, 0.22, 0.12), vec3(0.0, 1.35, 0.18))],
                    &steel,
                    place,
                );
                build(
                    vec![(vec3(0.09, 0.09, 0.06), vec3(0.0, 1.72, 0.05))],
                    &lamp,
                    place,
                );
            }
            Prop::Telephone | Prop::Stretcher => {}
        }
    }
}
