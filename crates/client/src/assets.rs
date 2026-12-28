//! Models and textures. They are part of the binary, because a page opened from
//! disk can't load any other files. See `assets/source` for where they are from.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use image::imageops::FilterType;

/// The files of a surface: colour, normals, and occlusion with roughness and
/// metalness.
#[derive(Clone, Copy)]
pub struct Surface {
    pub color: &'static [u8],
    pub normal: &'static [u8],
    pub arm: &'static [u8],
}

macro_rules! surface {
    ($path:literal) => {
        crate::assets::Surface {
            color: include_bytes!(concat!("../../../assets/", $path, "_diff.jpg")),
            normal: include_bytes!(concat!("../../../assets/", $path, "_nor_gl.jpg")),
            arm: include_bytes!(concat!("../../../assets/", $path, "_arm.jpg")),
        }
    };
}
macro_rules! model {
    ($path:literal) => {
        include_bytes!(concat!("../../../assets/", $path, ".mesh"))
    };
}
pub(crate) use {model, surface};

/// Decodes a texture and gives it the smaller versions that keep it from
/// flickering in the distance. `colors` is false for textures that hold
/// numbers.
pub fn texture(bytes: &[u8], colors: bool) -> Image {
    let level = image::load_from_memory(bytes)
        .expect("the built-in textures are valid")
        .into_rgba8();
    mipmapped(level, colors)
}

pub fn mipmapped(mut level: image::RgbaImage, colors: bool) -> Image {
    let size = Extent3d {
        width: level.width(),
        height: level.height(),
        depth_or_array_layers: 1,
    };
    let mut data = Vec::new();
    let mut levels = 0;
    loop {
        data.extend_from_slice(&level);
        levels += 1;
        let (width, height) = level.dimensions();
        if width == 1 && height == 1 {
            break;
        }
        let (width, height) = ((width / 2).max(1), (height / 2).max(1));
        level = image::imageops::resize(&level, width, height, FilterType::Triangle);
    }
    let format = if colors {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut texture = Image::new_uninit(
        size,
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    texture.data = Some(data);
    texture.texture_descriptor.mip_level_count = levels;
    texture.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    texture
}

pub fn material(surface: &Surface, images: &mut Assets<Image>) -> StandardMaterial {
    let arm = images.add(texture(surface.arm, false));
    StandardMaterial {
        base_color_texture: Some(images.add(texture(surface.color, true))),
        normal_map_texture: Some(images.add(texture(surface.normal, false))),
        occlusion_texture: Some(arm.clone()),
        metallic_roughness_texture: Some(arm),
        perceptual_roughness: 1.0,
        metallic: 1.0,
        ..default()
    }
}

/// Reads the format written by `assets/source/props.py`.
pub fn mesh(bytes: &[u8]) -> Mesh {
    let word = |at: usize| <[u8; 4]>::try_from(&bytes[at..at + 4]).expect("four bytes");
    let vertices = u32::from_le_bytes(word(0)) as usize;
    let indices = u32::from_le_bytes(word(4)) as usize;
    let number = |vertex: usize, i: usize| f32::from_le_bytes(word(8 + vertex * 32 + i * 4));
    let triple = |first: usize| -> Vec<[f32; 3]> {
        (0..vertices)
            .map(|v| [0, 1, 2].map(|i| number(v, first + i)))
            .collect()
    };
    let uvs: Vec<[f32; 2]> = (0..vertices)
        .map(|v| [number(v, 6), number(v, 7)])
        .collect();
    let start = 8 + vertices * 32;
    let indices = (0..indices)
        .map(|i| u32::from_le_bytes(word(start + i * 4)))
        .collect();
    with_tangents(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, triple(0))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, triple(3))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

/// Normal maps do not work without tangents.
pub fn with_tangents(mesh: Mesh) -> Mesh {
    mesh.with_generated_tangents()
        .expect("the mesh has positions, normals, texture coordinates and indices")
}
