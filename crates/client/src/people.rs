//! What the avatar and the other players have in common: the parts they are
//! made of and what those look like.

use crate::assets;
use bevy::{asset::RenderAssetUsages, mesh::Indices, mesh::PrimitiveTopology, prelude::*};
use face::{
    Look,
    model::{BROWS, HAIRSTYLES, Item, Kit, OUTFITS, Shape},
};
use std::collections::HashMap;

macro_rules! photos {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../../assets/people/", $name)) as &[u8])),*]
    };
}

const SKINS: [(&str, &[u8]); 8] = photos![
    "young_caucasian_male.jpg",
    "young_caucasian_female.jpg",
    "old_caucasian_male.jpg",
    "old_caucasian_female.jpg",
    "young_african_male.jpg",
    "young_african_female.jpg",
    "old_african_male.jpg",
    "old_african_female.jpg",
];
const HAIR: [(&str, &[u8]); HAIRSTYLES] = photos![
    "short01.webp",
    "short02.webp",
    "short03.webp",
    "short04.webp",
    "afro01.webp",
    "bob01.webp",
    "bob02.webp",
    "long01.webp",
    "ponytail01.webp",
    "braid01.webp",
];
const HAIR_NORMAL: [(&str, &[u8]); HAIRSTYLES] = photos![
    "short01_normal.jpg",
    "short02_normal.jpg",
    "short03_normal.jpg",
    "short04_normal.jpg",
    "afro01_normal.jpg",
    "bob01_normal.jpg",
    "bob02_normal.jpg",
    "long01_normal.jpg",
    "ponytail01_normal.jpg",
    "braid01_normal.jpg",
];
const BROW: [(&str, &[u8]); BROWS] = photos![
    "eyebrow001.webp",
    "eyebrow002.webp",
    "eyebrow006.webp",
    "eyebrow009.webp",
    "eyebrow010.webp",
    "eyebrow012.webp",
];
const IRIS: [(&str, &[u8]); 8] = photos![
    "eye_brown.jpg",
    "eye_brownlight.jpg",
    "eye_green.jpg",
    "eye_bluegreen.jpg",
    "eye_blue.jpg",
    "eye_lightblue.jpg",
    "eye_grey.jpg",
    "eye_ice.jpg",
];
const OUTFIT: [(&str, &[u8]); OUTFITS] = photos![
    "male_casualsuit06.jpg",
    "male_casualsuit03.jpg",
    "male_casualsuit01.jpg",
    "male_casualsuit05.jpg",
    "male_worksuit01.jpg",
    "male_elegantsuit01.jpg",
];
/// The suit is smooth enough to do without.
const OUTFIT_NORMAL: [(&str, &[u8]); OUTFITS - 1] = photos![
    "male_casualsuit06_normal.jpg",
    "male_casualsuit03_normal.jpg",
    "male_casualsuit01_normal.jpg",
    "male_casualsuit05_normal.jpg",
    "male_worksuit01_normal.jpg",
];
const OTHER: [(&str, &[u8]); 7] = photos![
    "skin_normal.jpg",
    "wounds.png",
    "fur.png",
    "lashes.webp",
    "teeth.jpg",
    "tongue.jpg",
    "shoes.jpg",
];

#[derive(Resource)]
pub struct People {
    pub kit: Kit,
    /// Textures are only decoded once someone needs them.
    textures: HashMap<&'static str, Handle<Image>>,
}

pub fn setup(mut commands: Commands) {
    commands.insert_resource(People {
        kit: Kit::load(include_bytes!("../../../assets/people/people.bin")),
        textures: HashMap::new(),
    });
}

/// What a person's parts are made of.
pub struct Fabric {
    pub skin: Handle<StandardMaterial>,
    pub hair: Handle<StandardMaterial>,
    pub hairline: Handle<StandardMaterial>,
    pub brows: Handle<StandardMaterial>,
    pub lashes: Handle<StandardMaterial>,
    pub beard: Handle<StandardMaterial>,
    pub outfit: Handle<StandardMaterial>,
    pub shoes: Handle<StandardMaterial>,
    pub teeth: Handle<StandardMaterial>,
    pub tongue: Handle<StandardMaterial>,
    pub eyes: Handle<StandardMaterial>,
}

pub fn hair_of(look: &Look) -> Option<Item> {
    look.hair.checked_sub(1).map(|i| Item::Hair(i as usize))
}

impl People {
    fn texture(
        &mut self,
        (name, bytes): (&'static str, &[u8]),
        colors: bool,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        let load = || images.add(assets::texture(bytes, colors));
        self.textures.entry(name).or_insert_with(load).clone()
    }

    pub fn wounds(&mut self, images: &mut Assets<Image>) -> Handle<Image> {
        self.texture(OTHER[1], true, images)
    }

    pub fn fabric(
        &mut self,
        look: &Look,
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Fabric {
        let (dark, tint) = look.skin();
        let skin = SKINS
            [usize::from(look.sex >= 3) + 2 * usize::from(look.age >= 2) + 4 * usize::from(dark)];
        let rgb = |c: Vec3| Color::linear_rgb(c.x, c.y, c.z);
        let hair_color = look.hair_rgb();
        let photo = |texture, roughness| StandardMaterial {
            base_color_texture: Some(texture),
            perceptual_roughness: roughness,
            reflectance: 0.35,
            ..default()
        };
        let strands = |texture, color| StandardMaterial {
            base_color: rgb(color),
            alpha_mode: AlphaMode::AlphaToCoverage,
            double_sided: true,
            cull_mode: None,
            reflectance: 0.12,
            ..photo(texture, 0.6)
        };
        let mut texture = |photo, colors| self.texture(photo, colors, images);
        Fabric {
            skin: materials.add(StandardMaterial {
                base_color: rgb(tint),
                normal_map_texture: Some(texture(OTHER[0], false)),
                ..photo(texture(skin, true), 0.52)
            }),
            // The pictures of hair are grey, of about medium brightness.
            hair: materials.add(if look.hair > 0 {
                let style = look.hair as usize - 1;
                StandardMaterial {
                    normal_map_texture: Some(texture(HAIR_NORMAL[style], false)),
                    reflectance: 0.1,
                    perceptual_roughness: 0.62,
                    ..strands(texture(HAIR[style], true), hair_color * 2.0)
                }
            } else {
                default()
            }),
            hairline: materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..photo(texture(OTHER[2], false), 0.8)
            }),
            brows: materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..strands(texture(BROW[look.brows as usize], true), hair_color * 0.8)
            }),
            lashes: materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..strands(texture(OTHER[3], true), Vec3::splat(0.03))
            }),
            beard: materials.add(StandardMaterial {
                // Stubble is too fine to make out single hairs.
                alpha_mode: if look.beard == 1 {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Mask(0.5)
                },
                ..photo(texture(OTHER[2], false), 0.8)
            }),
            outfit: materials.add(StandardMaterial {
                normal_map_texture: OUTFIT_NORMAL
                    .get(look.outfit as usize)
                    .map(|photo| texture(*photo, false)),
                double_sided: true,
                cull_mode: None,
                ..photo(texture(OUTFIT[look.outfit as usize], true), 0.9)
            }),
            shoes: materials.add(photo(texture(OTHER[6], true), 0.6)),
            teeth: materials.add(photo(texture(OTHER[4], true), 0.3)),
            tongue: materials.add(photo(texture(OTHER[5], true), 0.35)),
            eyes: materials.add(StandardMaterial {
                reflectance: 0.6,
                ..photo(texture(IRIS[look.eyes as usize], true), 0.12)
            }),
        }
    }
}

pub fn to_mesh(shape: Shape) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, shape.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, shape.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, shape.tangents)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, shape.uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, shape.colors)
    .with_inserted_indices(Indices::U32(shape.indices))
}
