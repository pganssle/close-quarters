/// Linear RGB.
pub type Rgb = glam::Vec3;

pub(crate) fn srgb(hex: u32) -> Rgb {
    let channel = |shift: u32| ((hex >> shift & 0xff) as f32 / 255.0).powf(2.2);
    Rgb::new(channel(16), channel(8), channel(0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hair {
    Bald,
    Short,
    Mohawk,
    Curly,
    Beanie,
}

/// The permanent features of a face, all derived from one number so that they
/// can be sent to other players cheaply.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub skin: Rgb,
    pub hair_color: Rgb,
    pub iris: Rgb,
    pub shirt: Rgb,
    pub hair: Hair,
    pub beard: bool,
    pub brow_thickness: f32,
    pub nose: f32,
    pub width: f32,
}

impl Look {
    pub fn from_seed(seed: u32) -> Self {
        // Consecutive digits of a hashed seed pick each feature.
        let mut state = (seed as u64 ^ 0x5bd1_e995).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |n: usize| {
            state = (state ^ (state >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            ((state >> 33) % n as u64) as usize
        };
        const SKIN: [u32; 7] = [
            0xf2cdb0, 0xe5b48f, 0xd29a70, 0xb57c52, 0x94603c, 0x70452c, 0x543220,
        ];
        const HAIR: [u32; 7] = [
            0x1d1613, 0x3b2519, 0x6b4226, 0xa8743a, 0xd8b468, 0x9c3f1d, 0x8f8f94,
        ];
        const IRIS: [u32; 5] = [0x4a2c17, 0x7a5a26, 0x3f7a4a, 0x3c78a8, 0x7b8a94];
        const SHIRT: [u32; 6] = [0x4a5d3a, 0x7a2e2e, 0x2f4a73, 0x8a6a2a, 0x5a3a6e, 0x2f6b66];
        let skin = pick(SKIN.len());
        Self {
            skin: srgb(SKIN[skin]),
            // Keep the hair from vanishing against a dark skin tone.
            hair_color: srgb(HAIR[pick(if skin > 3 { 3 } else { HAIR.len() })]),
            iris: srgb(IRIS[pick(IRIS.len())]),
            shirt: srgb(SHIRT[pick(SHIRT.len())]),
            hair: [
                Hair::Bald,
                Hair::Short,
                Hair::Short,
                Hair::Mohawk,
                Hair::Curly,
                Hair::Beanie,
            ][pick(6)],
            beard: pick(3) == 0,
            brow_thickness: 0.8 + pick(5) as f32 * 0.15,
            nose: 0.75 + pick(5) as f32 * 0.15,
            width: 0.94 + pick(5) as f32 * 0.035,
        }
    }
}
