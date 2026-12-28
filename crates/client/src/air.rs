//! What is between the walls: the sky over the city, haze, drifting ash, and
//! the traces that shots leave.

use crate::game::Game;
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::vec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::map::Theme;
use std::f32::consts::{PI, TAU};

const SKY_RADIUS: f32 = 56.0;
const SKY_SIZE: UVec2 = UVec2::new(768, 160);
const MOTES: usize = 90;
/// Half the size of the box around the avatar that motes stay in.
const REACH: Vec3 = Vec3::new(7.0, 1.6, 7.0);
const SPARKS: usize = 60;
const TRACERS: usize = 16;
const TRACER_TIME: f32 = 0.09;
/// How high guns are held.
const MUZZLE: f32 = 1.35;

/// A shot whose traces are still to be drawn.
#[derive(Clone, Copy)]
pub struct Trace {
    pub from: Vec2,
    pub to: Vec2,
    pub height: f32,
}

#[derive(Component)]
pub struct Sky;

#[derive(Component)]
pub struct Mote {
    offset: Vec3,
    drift: Vec3,
    phase: f32,
    size: f32,
    /// Glows on maps that burn.
    ember: bool,
}

#[derive(Component)]
pub struct Spark {
    speed: Vec3,
    left: f32,
    life: f32,
    size: f32,
}

#[derive(Component)]
pub struct Tracer {
    from: Vec3,
    to: Vec3,
    left: f32,
}

#[derive(Resource)]
pub struct Air {
    sky: Handle<StandardMaterial>,
    ash: Handle<StandardMaterial>,
    ember: Handle<StandardMaterial>,
    next_spark: usize,
    next_tracer: usize,
    /// Seconds until something far away blows up.
    next_blast: f32,
    blasts: u32,
    glow: f32,
    shown: u32,
}

/// Something between 0 and 1 that looks random.
fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

fn chances(n: u32) -> Vec3 {
    Vec3::from_array([0, 1, 2].map(|i| chance(n * 3 + i) * 2.0 - 1.0))
}

/// Smooth noise that repeats after `period` along x.
fn noise(at: Vec2, period: i32) -> f32 {
    let cell = at.floor().as_ivec2();
    let t = at - at.floor();
    let t = t * t * (3.0 - 2.0 * t);
    let corner = |dx: i32, dy: i32| {
        let x = (cell.x + dx).rem_euclid(period) as u32;
        let y = (cell.y + dy) as u32;
        chance(x.wrapping_mul(7919).wrapping_add(y.wrapping_mul(104_729)))
    };
    let row = |dy: i32| corner(0, dy).lerp(corner(1, dy), t.x);
    row(0).lerp(row(1), t.y)
}

fn clouds(at: Vec2, period: i32) -> f32 {
    (0..5)
        .map(|octave| {
            let scale = 1 << octave;
            noise(at * scale as f32, period * scale) * 0.5 / scale as f32
        })
        .sum()
}

/// Paints the sky from the horizon up: haze, clouds, and smoke over the parts
/// of the city that are burning.
fn paint_sky(theme: &Theme) -> Image {
    let haze = Vec3::from(theme.sky);
    let zenith = haze * vec3(0.42, 0.5, 0.62);
    let mut data = Vec::with_capacity((SKY_SIZE.x * SKY_SIZE.y * 4) as usize);
    for y in 0..SKY_SIZE.y {
        // 0 at the horizon, 1 overhead.
        let up = 1.0 - y as f32 / (SKY_SIZE.y - 1) as f32;
        for x in 0..SKY_SIZE.x {
            let around = x as f32 / SKY_SIZE.x as f32;
            let mut color = haze.lerp(zenith, (up * 1.5).min(1.0).powf(0.7));
            let cover = clouds(Vec2::new(around * 10.0, up * 5.0), 10);
            let lit = clouds(Vec2::new(around * 10.0 + 0.15, up * 5.0 + 0.25), 10);
            let thick = smooth(0.42, 0.68, cover);
            let shade = 0.75 + (cover - lit) * 2.2;
            color = color.lerp(haze * shade, thick * 0.75);
            for plume in 0..5 {
                let base = (plume as f32 + chance(plume + 40) * 0.7) / 5.0;
                // Smoke leans with the wind and spreads as it rises.
                let lean = up * (0.05 + 0.05 * chance(plume + 50));
                let mut across = (around - base - lean).rem_euclid(1.0);
                if across > 0.5 {
                    across -= 1.0;
                }
                let curl =
                    clouds(Vec2::new(around * 30.0, up * 14.0 - plume as f32 * 3.0), 30) - 0.5;
                let width = 0.008 + up * 0.055 + 0.01 * chance(plume + 60);
                let edge = (across + curl * width * 1.6).abs() / width;
                let top = 0.55 + 0.4 * chance(plume + 70);
                let smoke = smooth(1.0, 0.35, edge) * smooth(top, top * 0.4, up);
                color = color.lerp(haze * (0.24 + curl * 0.35), smoke * 0.85);
                let fire = smooth(0.16, 0.0, up) * smooth(3.0, 0.0, across.abs() / width);
                color += vec3(0.5, 0.17, 0.03) * fire * 0.55;
            }
            // Meets the haze between the walls without a seam.
            color = color.lerp(haze, smooth(0.10, 0.0, up) * 0.7);
            data.extend(color.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
            data.push(255);
        }
    }
    Image::new(
        Extent3d {
            width: SKY_SIZE.x,
            height: SKY_SIZE.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dome() -> Mesh {
    const AROUND: u32 = 48;
    const UP: u32 = 10;
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    for j in 0..=UP {
        let up = j as f32 / UP as f32;
        // Starts below the horizon, where walls don't quite reach.
        let height = (up * PI / 2.0 * 1.05 - 0.07).min(PI / 2.0);
        for i in 0..=AROUND {
            let around = i as f32 / AROUND as f32;
            let (s, c) = (around * TAU).sin_cos();
            let flat = height.cos();
            positions.push([
                s * flat * SKY_RADIUS,
                height.sin() * SKY_RADIUS,
                c * flat * SKY_RADIUS,
            ]);
            uvs.push([around, 1.0 - (height / (PI / 2.0)).clamp(0.005, 0.995)]);
            if i > 0 && j > 0 {
                let here = j * (AROUND + 1) + i;
                let below = here - AROUND - 1;
                indices.extend([below - 1, here - 1, here, below - 1, here, below]);
            }
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// A soft round dot.
fn dot() -> Image {
    const SIZE: u32 = 32;
    let data = (0..SIZE * SIZE)
        .flat_map(|i| {
            let at = Vec2::new((i % SIZE) as f32, (i / SIZE) as f32) + 0.5 - SIZE as f32 / 2.0;
            let solid = smooth(1.0, 0.0, at.length() / (SIZE as f32 / 2.0));
            [255, 255, 255, (solid * 255.0) as u8]
        })
        .collect();
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dot = images.add(dot());
    let mut glow = |color: LinearRgba, alpha_mode| {
        materials.add(StandardMaterial {
            base_color: color.into(),
            base_color_texture: Some(dot.clone()),
            alpha_mode,
            unlit: true,
            cull_mode: None,
            ..default()
        })
    };
    let ash = glow(LinearRgba::new(0.6, 0.58, 0.55, 0.5), AlphaMode::Blend);
    let ember = glow(LinearRgba::new(3.0, 0.9, 0.15, 1.0), AlphaMode::Add);
    let hot = glow(LinearRgba::new(4.0, 2.2, 0.8, 1.0), AlphaMode::Add);
    let sky = materials.add(StandardMaterial {
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Sky,
        Mesh3d(meshes.add(dome())),
        MeshMaterial3d(sky.clone()),
        NotShadowCaster,
    ));
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    for i in 0..MOTES as u32 {
        let ember = i % 5 == 0;
        commands.spawn((
            Mote {
                offset: chances(i) * REACH,
                drift: chances(i + 500) * vec3(0.16, 0.05, 0.16) - Vec3::Y * 0.05,
                phase: chance(i + 900) * TAU,
                size: 0.007 + 0.013 * chance(i + 1300).powi(2),
                ember,
            },
            Mesh3d(quad.clone()),
            MeshMaterial3d(ash.clone()),
            NotShadowCaster,
            Transform::default(),
        ));
    }
    for _ in 0..SPARKS {
        commands.spawn((
            Spark {
                speed: Vec3::ZERO,
                left: 0.0,
                life: 1.0,
                size: 0.0,
            },
            Mesh3d(quad.clone()),
            MeshMaterial3d(hot.clone()),
            NotShadowCaster,
            Transform::from_scale(Vec3::ZERO),
        ));
    }
    let streak = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    for _ in 0..TRACERS {
        commands.spawn((
            Tracer {
                from: Vec3::ZERO,
                to: Vec3::ZERO,
                left: 0.0,
            },
            Mesh3d(streak.clone()),
            MeshMaterial3d(hot.clone()),
            NotShadowCaster,
            Transform::from_scale(Vec3::ZERO),
        ));
    }
    commands.insert_resource(Air {
        sky,
        ash,
        ember,
        next_spark: 0,
        next_tracer: 0,
        next_blast: 5.0,
        blasts: 0,
        glow: 0.0,
        shown: 0,
    });
}

/// Paints the sky of a new map, and lets the haze take its colour.
pub fn change(
    game: Res<Game>,
    mut air: ResMut<Air>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut hazes: Query<&mut DistanceFog>,
    mut motes: Query<(&Mote, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if air.shown == game.map_version {
        return;
    }
    air.shown = game.map_version;
    let theme = game.map.theme;
    if let Some(mut sky) = materials.get_mut(&air.sky) {
        sky.base_color_texture = Some(images.add(paint_sky(&theme)));
    }
    let [r, g, b] = theme.sky;
    for mut haze in &mut hazes {
        haze.color = Color::srgb(r, g, b);
        haze.falloff = FogFalloff::Exponential {
            density: if theme.indoor { 0.035 } else { 0.022 },
        };
    }
    for (mote, mut material) in &mut motes {
        material.0 = if mote.ember && !theme.indoor {
            air.ember.clone()
        } else {
            air.ash.clone()
        };
    }
}

#[expect(clippy::type_complexity)]
pub fn update(
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut air: ResMut<Air>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut placed: ParamSet<(
        Single<&mut Transform, With<Sky>>,
        Query<(&mut Mote, &mut Transform)>,
        Query<(&mut Spark, &mut Transform)>,
        Query<(&mut Tracer, &mut Transform)>,
    )>,
) {
    let dt = time.delta_secs().min(0.1);
    let now = time.elapsed_secs();
    let eye = sim::world::eye(game.pos) + Vec3::Y * game.height;
    // Dots only have to face the camera roughly.
    let facing = Quat::from_rotation_y(game.yaw);
    placed.p0().translation = vec3(eye.x, 0.0, eye.z);

    air.next_blast -= dt;
    if air.next_blast < 0.0 {
        air.blasts += 1;
        let n = air.blasts;
        air.next_blast = 7.0 + 14.0 * chance(n + 3000);
        air.glow = 1.0;
        game.distant_blast(chance(n + 4000) * TAU, 0.3 + 0.7 * chance(n + 5000));
    }
    if air.glow > 0.001 {
        air.glow *= (-dt / 0.25).exp();
        let light = 1.0 + air.glow * 0.5;
        if let Some(mut sky) = materials.get_mut(&air.sky) {
            sky.base_color = Color::linear_rgb(light * 1.02, light, light * 0.97);
        }
    }

    for (mut mote, mut transform) in &mut placed.p1() {
        let sway = vec3(
            (now * 0.7 + mote.phase).sin(),
            0.0,
            (now * 0.5 + mote.phase).cos(),
        );
        let shaken = 1.0 + game.shake * 6.0;
        let moved = (mote.drift * shaken + sway * 0.05) * dt;
        mote.offset += moved;
        // Whatever leaves the box on one side comes back on the other.
        let away = mote.offset - eye * vec3(1.0, 0.0, 1.0) + REACH;
        let wrapped = away.rem_euclid(REACH * 2.0) - REACH;
        *transform = Transform::from_translation(vec3(eye.x, REACH.y, eye.z) + wrapped)
            .with_rotation(facing)
            .with_scale(Vec3::splat(mote.size));
    }

    let traces = std::mem::take(&mut game.traces);
    if !traces.is_empty() {
        let mut tracers = placed.p3();
        let mut tracers: Vec<_> = tracers.iter_mut().collect();
        for trace in &traces {
            let to = vec3(trace.to.x, trace.height + MUZZLE, trace.to.y);
            let from = vec3(trace.from.x, trace.height + MUZZLE, trace.from.y);
            let at = air.next_tracer % tracers.len();
            *tracers[at].0 = Tracer {
                from,
                to,
                left: TRACER_TIME,
            };
            air.next_tracer += 1;
        }
    }
    let mut sparks = placed.p2();
    let mut sparks: Vec<_> = sparks.iter_mut().collect();
    for trace in &traces {
        let back = (trace.from - trace.to).normalize_or_zero();
        for _ in 0..5 {
            let n = air.next_spark as u32;
            let at = air.next_spark % sparks.len();
            air.next_spark += 1;
            let spread = chances(n + 7000) * vec3(1.6, 1.8, 1.6);
            let life = 0.18 + 0.3 * chance(n + 8000);
            let (spark, transform) = &mut sparks[at];
            **spark = Spark {
                speed: vec3(back.x, 0.5, back.y) * 1.8 + spread,
                left: life,
                life,
                size: 0.02 + 0.03 * chance(n + 9000),
            };
            transform.translation = vec3(trace.to.x, trace.height + MUZZLE, trace.to.y)
                + vec3(back.x, 0.0, back.y) * 0.03;
        }
    }
    for (spark, transform) in &mut sparks {
        if spark.left <= 0.0 {
            transform.scale = Vec3::ZERO;
            continue;
        }
        spark.left -= dt;
        spark.speed.y -= 9.0 * dt;
        transform.translation += spark.speed * dt;
        transform.rotation = facing;
        transform.scale = Vec3::splat(spark.size * (spark.left / spark.life).max(0.0));
    }
    for (mut tracer, mut transform) in &mut placed.p3() {
        if tracer.left <= 0.0 {
            transform.scale = Vec3::ZERO;
            continue;
        }
        tracer.left -= dt;
        let line = tracer.to - tracer.from;
        let done = 1.0 - (tracer.left / TRACER_TIME).clamp(0.0, 1.0);
        let head = (done * 1.3).min(1.0);
        let tail = (done * 1.3 - 0.35).clamp(0.0, 1.0);
        let length = line.length() * (head - tail);
        *transform = Transform::from_translation(tracer.from + line * (head + tail) / 2.0)
            .with_rotation(Quat::from_rotation_arc(Vec3::Z, line.normalize_or(Vec3::Z)))
            .with_scale(vec3(0.012, 0.012, length.max(0.001)));
    }
}
