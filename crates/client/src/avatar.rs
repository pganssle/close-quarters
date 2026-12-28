//! The player's own head, and the camera that stares at it.

use crate::{
    game::{self, Game},
    people::{Fabric, People, hair_of, to_mesh},
    shell,
};
use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    prelude::*,
    render::render_resource::TextureFormat,
};
use face::{
    Expression, Look,
    model::{self, Cut, Groom, Item, Kit, Shape},
};
use std::f32::consts::PI;

/// Distance from the middle of the head to the camera.
const CAMERA_DISTANCE: f32 = 0.74;
const DROPS: usize = 6;
/// Where the camera goes to show the clothes in the avatar designer.
const FAR_CAMERA: Vec3 = Vec3::new(0.0, -0.13, 1.55);
/// Nothing further down than this is ever in the picture.
const FLOOR: f32 = -0.62;

/// The avatar itself is on a layer of its own, because it does not see itself.
const SELF: RenderLayers = RenderLayers::layer(1);
/// Half the angle that the reflection in the eyes covers, across and up.
const MIRROR_ANGLE: Vec2 = Vec2::new(1.12, 0.85);

#[derive(Component)]
pub struct Rig;

/// A part of the avatar whose mesh follows the expression.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Skin,
    Wounds,
    Catchlights,
    Beard,
    Hairline,
    Wisps,
    Hair,
    Brows,
    Lashes,
    Outfit,
    Teeth,
    Tongue,
    Eye {
        left: bool,
    },
    /// The wet surface of the eye, which mirrors what is in front.
    Mirror {
        left: bool,
    },
}

const PARTS: [Part; 16] = [
    Part::Skin,
    Part::Wounds,
    Part::Catchlights,
    Part::Beard,
    Part::Hairline,
    Part::Wisps,
    Part::Hair,
    Part::Brows,
    Part::Lashes,
    Part::Outfit,
    Part::Teeth,
    Part::Tongue,
    Part::Eye { left: true },
    Part::Eye { left: false },
    Part::Mirror { left: true },
    Part::Mirror { left: false },
];

#[derive(Component)]
pub struct MainCamera;

#[derive(Component)]
pub struct Drop(usize);

/// A piece of the headset that holds the camera in front of the face.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Mount {
    /// Sits over the left ear.
    Pod,
    Light,
    /// From the pod to the joint, and from there to below the camera.
    Upper,
    Joint,
    Lower,
}

#[derive(Component)]
pub struct MuzzleLight;

#[derive(Component)]
pub struct FarLight;

/// What does not change as long as the look stays the same.
pub struct Person {
    look: Look,
    rest: Vec<Vec3>,
    waist: f32,
    /// Of half the head.
    width: f32,
    skin: Cut,
    portrait: model::Portrait,
    cloth: model::Portrait,
    tailoring: model::Tailoring,
    cloth_uv: Vec<[f32; 2]>,
    face: Cut,
    wounds: model::Portrait,
    beard: Groom,
    hair: Option<Shape>,
    wisps: Option<Shape>,
    hairline: Option<Groom>,
    brows: Cut,
    lashes: Cut,
    outfit: Cut,
    teeth: Cut,
    tongue: Cut,
}

impl Person {
    fn new(kit: &Kit, look: Look) -> Self {
        let outfit = look.outfit as usize;
        let rest = kit.person(&look);
        let item = hair_of(&look);
        let hair = item.map(|i| kit.worn(i, &kit.cut(i, FLOOR), &rest));
        let wisps = hair
            .as_ref()
            .map(|h| model::wisps(h, look.hair as usize - 1, look.hair_rgb()));
        let skin = kit.bare_skin(outfit, FLOOR, true);
        let face = kit.bare_skin(outfit, -0.13, true);
        let garment = kit.cut(Item::Outfit(outfit), FLOOR);
        let (portrait, cloth) = model::Portrait::pair(
            kit.skin(&skin, &rest, &Expression::default()),
            kit.worn(Item::Outfit(outfit), &garment, &rest),
        );
        // Keep the weave anchored to the rest pose even as the shoulders move.
        let drape = cloth.apply(kit.worn(Item::Outfit(outfit), &garment, &rest));
        let tailoring = model::Tailoring::new(&drape, outfit);
        let cloth_uv = tailoring
            .apply(drape)
            .positions
            .into_iter()
            .map(|[x, y, z]| [x * 30.0, (z * 0.52 - y) * 30.0])
            .collect();
        Self {
            cloth_uv,
            tailoring,
            portrait,
            cloth,
            look,
            hairline: item.map(|hair| kit.hairline(hair, &rest)),
            waist: model::WAIST * kit.eye_height(&rest),
            width: kit.half_width(&rest),
            hair,
            wisps,
            skin,
            wounds: model::Portrait::new(&kit.skin(&face, &rest, &Expression::default())),
            face,
            rest,
            beard: kit.beard(look.beard),
            brows: kit.cut(Item::Brows(look.brows as usize), FLOOR),
            lashes: kit.cut(Item::Lashes, FLOOR),
            outfit: garment,
            teeth: kit.cut(Item::Teeth, FLOOR),
            tongue: kit.cut(Item::Tongue, FLOOR),
        }
    }

    fn shape(&self, part: Part, kit: &Kit, mesh: &[Vec3], pose: &Expression, lag: Vec3) -> Shape {
        match part {
            Part::Skin => self.portrait.apply(kit.skin(&self.skin, mesh, pose)),
            Part::Catchlights => catchlights(kit, mesh, pose),
            Part::Wounds => {
                if pose.blood <= 0.0 {
                    return Shape::default();
                }
                let mut shape =
                    self.wounds
                        .apply(kit.skin(&self.face, mesh, &Expression::default()));
                for (at, normal) in std::iter::zip(&mut shape.positions, &shape.normals) {
                    *at = (Vec3::from(*at) + Vec3::from(*normal) * 0.0003).to_array();
                }
                shape
            }
            Part::Beard => self.beard.draw(mesh, self.look.hair_rgb()),
            Part::Hair | Part::Wisps => {
                let piece = if part == Part::Hair {
                    &self.hair
                } else {
                    &self.wisps
                };
                let Some(mut hair) = piece.clone() else {
                    return Shape::default();
                };
                let turn = head_turn(pose);
                let center = (kit.eye(mesh, true) + kit.eye(mesh, false)) * 0.5;
                for ((point, normal), tangent) in hair
                    .positions
                    .iter_mut()
                    .zip(&mut hair.normals)
                    .zip(&mut hair.tangents)
                {
                    let rest = Vec3::from(*point) - model::EYES_AT;
                    let free = ((0.048 - rest.y) / 0.18).clamp(0.0, 1.0);
                    let swing = lag * free * free;
                    *point = (center + turn * rest + swing).to_array();
                    *normal = (turn * Vec3::from(*normal)).to_array();
                    let t = Vec4::from(*tangent);
                    *tangent = (turn * t.truncate()).extend(t.w).to_array();
                }
                hair
            }
            Part::Hairline => self
                .hairline
                .as_ref()
                .map(|line| line.draw(mesh, self.look.hair_rgb()))
                .unwrap_or_default(),
            Part::Brows => kit.worn(Item::Brows(self.look.brows as usize), &self.brows, mesh),
            Part::Lashes => kit.worn(Item::Lashes, &self.lashes, mesh),
            Part::Outfit => {
                let mut shape =
                    kit.worn(Item::Outfit(self.look.outfit as usize), &self.outfit, mesh);
                model::dye(&mut shape, &self.look, self.waist);
                self.tailoring.apply(self.cloth.apply(shape))
            }
            Part::Teeth => kit.worn(Item::Teeth, &self.teeth, mesh),
            Part::Tongue => kit.worn(Item::Tongue, &self.tongue, mesh),
            Part::Eye { .. } => model::eyeball(pose.pupil, pose.blood),
            Part::Mirror { left } => mirror(kit.eye(mesh, left), gaze(pose)),
        }
    }
}

fn material(part: Part, fabric: &Fabric) -> Option<&Handle<StandardMaterial>> {
    Some(match part {
        Part::Skin => &fabric.skin,
        Part::Beard => &fabric.beard,
        Part::Hair => &fabric.hair,
        Part::Hairline | Part::Wisps => &fabric.hairline,
        Part::Brows => &fabric.brows,
        Part::Lashes => &fabric.lashes,
        Part::Outfit => &fabric.outfit,
        Part::Teeth => &fabric.teeth,
        Part::Tongue => &fabric.tongue,
        Part::Eye { .. } => &fabric.eyes,
        // These are the same for everyone.
        Part::Catchlights | Part::Wounds | Part::Mirror { .. } => return None,
    })
}

fn head_turn(pose: &Expression) -> Quat {
    Quat::from_euler(EulerRot::YXZ, pose.head.x, -pose.head.y, -pose.head.z)
}

/// The key light reflected on the curved surface of each eye. The highlight
/// stays on the lit side as the iris turns beneath it.
fn catchlights(kit: &Kit, mesh: &[Vec3], pose: &Expression) -> Shape {
    let mut shape = Shape::default();
    for left in [true, false] {
        let center = kit.eye(mesh, left);
        let view = (Vec3::Z * CAMERA_DISTANCE - center).normalize();
        let light = (Vec3::new(-0.42, 0.098, 0.70) - center).normalize();
        let normal = (view + light).normalize();
        let axis = gaze(pose) * Vec3::Z;
        let alignment = normal.dot(axis);
        let strength =
            (pose.lids * 1.8 - 0.4).clamp(0.0, 1.0) * (alignment * 2.0 - 0.8).clamp(0.0, 1.0);
        let base = shape.positions.len() as u32;
        for i in 0..=12 {
            let (s, c) = (i as f32 * PI / 6.0).sin_cos();
            let offset = if i == 0 {
                Vec3::ZERO
            } else {
                Vec3::new(c * 0.00142, s * 0.00120, 0.0)
            };
            let at = center + normal * model::EYE_RADIUS * 1.084 + offset;
            shape.positions.push(at.to_array());
            shape.normals.push(normal.to_array());
            shape.tangents.push([1.0, 0.0, 0.0, 1.0]);
            shape.uvs.push([0.0; 2]);
            shape
                .colors
                .push([5.0, 4.65, 4.4, if i == 0 { strength } else { 0.0 }]);
            if i > 0 {
                shape.indices.extend([base, base + i, base + 1 + i % 12]);
            }
        }
    }
    shape
}

/// Which way the eyes point.
fn gaze(pose: &Expression) -> Quat {
    let limit = Vec2::splat(model::MAX_GAZE);
    let gaze = pose.gaze.clamp(-limit, limit);
    let head = head_turn(pose);
    head * Quat::from_euler(EulerRot::YXZ, gaze.x, -gaze.y, 0.0)
}

/// The cornea, with the picture of what lies ahead laid over it the way that
/// a small round mirror would show it to the camera.
fn mirror(center: Vec3, gaze: Quat) -> Shape {
    const RINGS: usize = 9;
    const AROUND: usize = 28;
    const EDGE: f32 = 0.60;
    let camera = Vec3::new(0.0, 0.0, CAMERA_DISTANCE);
    let mut shape = Shape::default();
    for ring in 0..=RINGS {
        for i in 0..=AROUND {
            let angle = ring as f32 / RINGS as f32 * EDGE;
            let (sin, cos) = (i as f32 / AROUND as f32 * PI * 2.0).sin_cos();
            let normal = gaze * Vec3::new(angle.sin() * cos, angle.sin() * sin, angle.cos());
            let at = center + normal * model::EYE_RADIUS * 1.056;
            let view = (camera - at).normalize();
            let seen = normal * (2.0 * normal.dot(view)) - view;
            let spot = Vec2::new(-seen.x, -seen.y)
                / seen.z.max(0.05)
                / Vec2::new(MIRROR_ANGLE.x.tan(), MIRROR_ANGLE.y.tan());
            // Fades out towards its rim and that of the picture.
            let rim = 1.0 - (angle / EDGE).powi(4);
            let edge = (1.0 - spot.abs().max_element()).clamp(0.0, 0.15) / 0.15;
            shape.positions.push(at.to_array());
            shape.normals.push(normal.to_array());
            shape.tangents.push([1.0, 0.0, 0.0, 1.0]);
            shape.uvs.push((spot * 0.5 + 0.5).to_array());
            shape.colors.push([1.0, 1.0, 1.0, rim * edge]);
            if ring > 0 && i > 0 {
                let here = (ring * (AROUND + 1) + i) as u32;
                let inner = here - AROUND as u32 - 1;
                shape
                    .indices
                    .extend([inner - 1, here - 1, here, inner - 1, here, inner]);
            }
        }
    }
    shape
}

fn lens(near: f32) -> Projection {
    Projection::from(PerspectiveProjection {
        fov: 0.42,
        near,
        far: 120.0,
        ..default()
    })
}

pub fn setup(
    mut commands: Commands,
    mut people: ResMut<People>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let picture = images.add(Image::new_target_texture(
        512,
        320,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let glints = materials.add(StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let mirrors = materials.add(StandardMaterial {
        base_color: Color::linear_rgba(1.0, 1.0, 1.0, 0.135),
        base_color_texture: Some(picture.clone()),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    let wounds = materials.add(StandardMaterial {
        base_color_texture: Some(people.wounds(&mut images)),
        alpha_mode: AlphaMode::Mask(1.0),
        perceptual_roughness: 0.25,
        reflectance: 0.6,
        ..default()
    });
    let wet = materials.add(StandardMaterial {
        base_color: Color::srgba(0.8, 0.85, 0.9, 0.45),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.05,
        reflectance: 0.8,
        ..default()
    });
    let drop = meshes.add(Sphere::new(1.0));
    let pod = meshes.add(Capsule3d::new(0.5, 0.9));
    let rod = meshes.add(Cylinder::new(1.0, 1.0));
    let plastic = materials.add(StandardMaterial {
        base_color: Color::srgb(0.055, 0.06, 0.065),
        perceptual_roughness: 0.42,
        reflectance: 0.5,
        ..default()
    });
    let led = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(0.2, 5.0, 3.2),
        ..default()
    });
    let both = RenderLayers::from_layers(&[0, 1]);
    commands
        .spawn((Rig, Transform::default(), Visibility::default()))
        .with_children(|rig| {
            for part in PARTS {
                let material = match part {
                    Part::Mirror { .. } => mirrors.clone(),
                    Part::Wounds => wounds.clone(),
                    Part::Catchlights => glints.clone(),
                    _ => default(),
                };
                rig.spawn((
                    part,
                    SELF,
                    Mesh3d(meshes.add(to_mesh(mirror(Vec3::ZERO, Quat::IDENTITY)))),
                    MeshMaterial3d(material),
                    bevy::camera::visibility::NoFrustumCulling,
                ));
            }
            for (part, mesh, material) in [
                (Mount::Pod, &pod, &plastic),
                (Mount::Light, &drop, &led),
                (Mount::Upper, &rod, &plastic),
                (Mount::Joint, &drop, &plastic),
                (Mount::Lower, &rod, &plastic),
            ] {
                rig.spawn((
                    part,
                    SELF,
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_scale(Vec3::ZERO),
                    bevy::camera::visibility::NoFrustumCulling,
                ));
            }
            for i in 0..DROPS {
                rig.spawn((
                    Drop(i),
                    SELF,
                    Mesh3d(drop.clone()),
                    MeshMaterial3d(wet.clone()),
                    Transform::from_scale(Vec3::ZERO),
                ));
            }
            rig.spawn((
                MainCamera,
                Camera3d::default(),
                // Walls and people can get between the camera and the avatar.
                // Whatever is that close is left out.
                lens(CAMERA_DISTANCE),
                DistanceFog::default(),
                bevy::core_pipeline::tonemapping::Tonemapping::AcesFitted,
                Transform::from_xyz(0.0, 0.0, CAMERA_DISTANCE)
                    .looking_at(Vec3::new(0.0, -0.018, 0.0), Vec3::Y),
                // The avatar is drawn on top, so nothing ever hides it.
                children![(
                    Camera3d::default(),
                    Camera {
                        order: 1,
                        clear_color: ClearColorConfig::None,
                        ..default()
                    },
                    SELF,
                    lens(0.05),
                    bevy::core_pipeline::tonemapping::Tonemapping::AcesFitted,
                )],
            ));
            // What the avatar sees, for the reflection in its eyes.
            rig.spawn((
                Camera3d::default(),
                Camera {
                    order: -1,
                    ..default()
                },
                RenderTarget::from(picture),
                DistanceFog::default(),
                Msaa::Off,
                bevy::core_pipeline::tonemapping::Tonemapping::AcesFitted,
                Projection::from(PerspectiveProjection {
                    fov: MIRROR_ANGLE.y * 2.0,
                    aspect_ratio: MIRROR_ANGLE.x.tan() / MIRROR_ANGLE.y.tan(),
                    near: 0.05,
                    far: 60.0,
                    ..default()
                }),
                Transform::from_translation(model::EYES_AT).looking_to(Vec3::Z, Vec3::Y),
            ));
            // A soft key light that travels with the face, or it would be
            // unreadable in dark corners.
            rig.spawn((
                SpotLight {
                    intensity: 31_000.0,
                    range: 2.5,
                    radius: 0.06,
                    color: Color::srgb(1.0, 0.95, 0.88),
                    outer_angle: 0.5,
                    inner_angle: 0.35,
                    shadow_maps_enabled: true,
                    shadow_map_near_z: 0.3,
                    shadow_depth_bias: 0.004,
                    shadow_normal_bias: 0.6,
                    ..default()
                },
                both.clone(),
                Transform::from_xyz(-0.60, 0.39, 0.56).looking_at(Vec3::ZERO, Vec3::Y),
            ));
            for (at, intensity, color) in [
                (
                    Vec3::new(0.50, 0.12, 0.45),
                    1_850.0,
                    Color::srgb(0.88, 0.92, 1.0),
                ),
                (
                    Vec3::new(0.36, 0.16, -0.28),
                    13_000.0,
                    Color::srgb(0.69, 0.81, 1.0),
                ),
                (
                    Vec3::new(-0.42, 0.20, -0.30),
                    5_000.0,
                    Color::srgb(1.0, 0.8, 0.6),
                ),
            ] {
                rig.spawn((
                    PointLight {
                        intensity,
                        range: 2.0,
                        color,
                        ..default()
                    },
                    both.clone(),
                    Transform::from_translation(at),
                ));
            }
            rig.spawn((
                MuzzleLight,
                PointLight {
                    intensity: 0.0,
                    range: 6.0,
                    color: Color::srgb(1.0, 0.72, 0.35),
                    ..default()
                },
                both.clone(),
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
        both,
        Transform::default(),
    ));
}

/// Damped follow-through of the loose ends. Substeps keep the spring
/// stable when a tab resumes or a slow frame spans several simulation ticks.
#[derive(Default)]
pub struct HairMotion {
    position: Vec3,
    velocity: Vec3,
}

impl HairMotion {
    fn update(&mut self, pose: &Expression, dt: f32) -> Vec3 {
        let target = pose.shake + Vec3::new(pose.head.z, pose.head.y * 0.3, pose.head.x) * 0.08;
        let mut left = dt.min(0.1);
        while left > 0.0 {
            let step = left.min(1.0 / 120.0);
            self.velocity += ((target - self.position) * 185.0 - self.velocity * 18.0) * step;
            self.position += self.velocity * step;
            left -= step;
        }
        (self.position - target).clamp_length_max(0.026)
    }
}

type Placed<'w, 's, Marker> = Single<'w, 's, &'static mut Transform, With<Marker>>;

#[expect(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut people: ResMut<People>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut placed: ParamSet<(
        Placed<Rig>,
        Query<(
            &Part,
            &Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Transform,
            &mut Visibility,
        )>,
        Query<(&Drop, &mut Transform)>,
        Placed<FarLight>,
        Placed<MainCamera>,
        Query<(&Mount, &mut Transform)>,
    )>,
    mut lights: ParamSet<(
        Single<&mut PointLight, With<MuzzleLight>>,
        Single<&mut PointLight, With<FarLight>>,
    )>,
    mut person: Local<Option<Person>>,
    mut mesh: Local<Vec<Vec3>>,
    mut distance: Local<f32>,
    mut hair_motion: Local<HairMotion>,
) {
    let look = game
        .own_view()
        .map_or_else(game::chosen_look, |p| Look::from_bytes(p.look));
    let changed = person.as_ref().is_none_or(|p| p.look != look);
    if changed {
        *person = Some(Person::new(&people.kit, look));
        let fabric = people.fabric(&look, &mut images, &mut materials);
        let mut cloth = materials.get_mut(&fabric.outfit).unwrap();
        cloth.normal_map_channel = bevy::mesh::UvChannel::Uv1;
        cloth.normal_map_texture = Some(people.weave(&mut images));
        cloth.perceptual_roughness = 0.76;
        cloth.reflectance = 0.46;
        for (part, _, mut shown, _, _) in &mut placed.p1() {
            if let Some(material) = material(*part, &fabric) {
                shown.0 = material.clone();
            }
        }
    }
    let Some(person) = person.as_ref() else {
        return;
    };

    let situation = game.situation();
    let mut pose = game.mood.update(&situation, time.delta_secs());
    if let Some(name) = shell::pose() {
        pose = named_pose(&name).unwrap_or(pose);
    }

    let kit = &people.kit;
    kit.express(&person.rest, &pose, &mut mesh);
    let lag = hair_motion.update(&pose, time.delta_secs());
    for (part, handle, shown, mut transform, mut visibility) in &mut placed.p1() {
        // Optional hair and beard pieces can disappear between looks. Hide
        // their old mesh instead of sending an empty mesh to the renderer.
        // Roots above the temples follow the skull rigidly. Upload them
        // once per look, even though the rest of the face morphs every frame.
        let shape = if *part == Part::Hairline {
            let center = (kit.eye(&mesh, true) + kit.eye(&mesh, false)) * 0.5;
            let turn = head_turn(&pose);
            *transform =
                Transform::from_translation(center - turn * model::EYES_AT).with_rotation(turn);
            if !changed {
                continue;
            }
            person.shape(*part, kit, &person.rest, &pose, lag)
        } else {
            person.shape(*part, kit, &mesh, &pose, lag)
        };
        if shape.positions.is_empty() {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        let mut surface = to_mesh(shape);
        if *part == Part::Outfit {
            let weave = person.cloth_uv.clone();
            surface.insert_attribute(Mesh::ATTRIBUTE_UV_1, weave);
        }
        let _ = meshes.insert(&handle.0, surface);
        match *part {
            Part::Eye { left } => {
                *transform =
                    Transform::from_translation(kit.eye(&mesh, left)).with_rotation(gaze(&pose));
            }
            Part::Wounds => {
                if let Some(mut material) = materials.get_mut(&shown.0) {
                    // The picture says how much has to be lost for each spot.
                    material.alpha_mode = AlphaMode::Mask((1.0 - pose.blood).max(0.01));
                }
            }
            _ => {}
        }
    }
    let drops: Vec<_> = kit.sweat(&mesh, &pose, time.elapsed_secs()).collect();
    for (drop, mut transform) in &mut placed.p2() {
        let (at, size) = drops.get(drop.0).copied().unwrap_or_default();
        *transform = Transform::from_translation(at).with_scale(Vec3::new(0.8, 1.15, 0.7) * size);
    }

    let head = head_turn(&pose);
    let eyes = (kit.eye(&mesh, true) + kit.eye(&mesh, false)) / 2.0;
    let ear = eyes + head * Vec3::new(person.width + 0.004, 0.004, -0.062);
    let hinge = ear + head * Vec3::new(0.008, -0.004, 0.016);
    let joint = hinge + head * Vec3::new(0.022, -0.045, 0.13);
    let lens = Vec3::new(0.05, -0.17, CAMERA_DISTANCE - 0.12);
    let rod = |from: Vec3, to: Vec3, thick: f32| {
        Transform::from_translation((from + to) / 2.0)
            .with_rotation(Quat::from_rotation_arc(
                Vec3::Y,
                (to - from).normalize_or(Vec3::Y),
            ))
            .with_scale(Vec3::new(thick, from.distance(to), thick))
    };
    for (part, mut transform) in &mut placed.p5() {
        *transform = match part {
            Mount::Pod => Transform::from_translation(ear)
                .with_rotation(head * Quat::from_rotation_x(0.35))
                .with_scale(Vec3::new(0.017, 0.027, 0.030)),
            Mount::Light => {
                Transform::from_translation(ear + head * Vec3::new(0.007, 0.012, 0.010))
                    .with_scale(Vec3::splat(0.0021))
            }
            Mount::Upper => rod(hinge, joint, 0.0030),
            Mount::Joint => Transform::from_translation(joint).with_scale(Vec3::splat(0.0052)),
            Mount::Lower => rod(joint, lens, 0.0026),
        };
    }

    // Face space looks along +z, the simulation's yaw 0 along -z.
    **placed.p0() = Transform::from_translation(sim::world::eye(game.pos) + Vec3::Y * game.height)
        .with_rotation(Quat::from_rotation_y(game.yaw + PI));

    let wanted = if shell::designing() { 1.0 } else { 0.0 };
    *distance += (wanted - *distance) * (1.0 - (-time.delta_secs() / 0.18).exp());
    // The camera is a little slow to follow a jump.
    let lag = Vec3::NEG_Y * game.rise * 0.011;
    // It is on a boom, which trembles with the ground and the shots.
    let t = time.elapsed_secs();
    let shake = game.shake * 0.006 + game.flash * 0.004;
    let sway = Vec3::new((t * 0.83).sin(), (t * 1.17).sin(), 0.0) * 0.0016;
    let lag = lag + sway + Vec3::new((t * 71.0).sin(), (t * 83.0).cos(), 0.0) * shake;
    let near = Vec3::new(0.0, 0.0, CAMERA_DISTANCE);
    **placed.p4() = Transform::from_translation(near.lerp(FAR_CAMERA, *distance) + lag).looking_at(
        Vec3::new(0.0, -0.018, 0.0).lerp(FAR_CAMERA.with_z(0.0), *distance) + lag,
        Vec3::Y,
    );

    lights.p0().intensity = game.flash * 150_000.0;
    let (at, brightness) = game.far_flash;
    lights.p1().intensity = brightness * 2_000_000.0;
    placed.p3().translation = Vec3::new(at.x, 1.4, at.y);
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
