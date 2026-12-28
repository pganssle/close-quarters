//! What a person looks like: a handful of choices, one byte each.

use glam::Vec3;

/// Linear RGB.
pub type Rgb = Vec3;

pub(crate) fn srgb(hex: u32) -> Rgb {
    let channel = |shift: u32| ((hex >> shift & 0xff) as f32 / 255.0).powf(2.2);
    Rgb::new(channel(16), channel(8), channel(0))
}

/// How a look travels between players.
pub type LookBytes = [u8; Look::CHOICES.len()];

/// A first byte that says that the others are the seed of a random look.
pub const RANDOM: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Options {
    /// Named steps.
    Named(&'static [&'static str]),
    /// This many variants that have no name.
    Numbered(u8),
    /// sRGB colours.
    Colors(&'static [u32]),
}

impl Options {
    pub fn len(&self) -> u8 {
        match self {
            Self::Named(names) => names.len() as u8,
            Self::Numbered(count) => *count,
            Self::Colors(colors) => colors.len() as u8,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub struct Choice {
    pub name: &'static str,
    pub group: &'static str,
    pub options: Options,
}

const fn choice(group: &'static str, name: &'static str, options: Options) -> Choice {
    Choice {
        name,
        group,
        options,
    }
}

const HAIR_COLORS: [u32; 12] = [
    0x231d1b, 0x38271f, 0x553524, 0x7d4e2d, 0xa07a4c, 0xc4a670, 0xdccfab, 0x9e3d1b, 0x8a8a8e,
    0xe8e8ea, 0x2f6fb0, 0xc23b7a,
];
/// Skin tones as shown in the designer. What is drawn is a photograph with a
/// tint, see [`Look::skin`].
const SKIN_COLORS: [u32; 8] = [
    0xf3d3bd, 0xe6b594, 0xd09a72, 0xb98055, 0x976240, 0x7a4a31, 0x5a3425, 0x3d2219,
];
const SHIRT_COLORS: [u32; 12] = [
    0xe8e6e0, 0x8d9094, 0x2b2d31, 0x8f2323, 0xc9682a, 0xd3a832, 0x4f6b35, 0x1f6f63, 0x2f5f9e,
    0x25305e, 0x5c3a7c, 0xb7688a,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub sex: u8,
    pub age: u8,
    pub features: u8,
    pub face: u8,
    pub nose: u8,
    pub lips: u8,
    pub skin: u8,
    pub eyes: u8,
    pub brows: u8,
    pub hair: u8,
    pub hair_color: u8,
    pub beard: u8,
    pub outfit: u8,
    pub outfit_color: u8,
}

impl Look {
    /// Decides which recordings someone's voice comes from.
    pub fn is_feminine(&self) -> bool {
        self.sex >= 3
    }

    /// In the order of the bytes.
    pub const CHOICES: [Choice; 14] = [
        choice(
            "Face",
            "Build",
            Options::Named(&[
                "Masculine",
                "Mostly masculine",
                "In between",
                "Mostly feminine",
                "Feminine",
            ]),
        ),
        choice(
            "Face",
            "Age",
            Options::Named(&["Young", "Grown", "Middle-aged", "Old"]),
        ),
        choice("Face", "Features", Options::Numbered(6)),
        choice(
            "Face",
            "Shape",
            Options::Named(&[
                "Natural",
                "Round",
                "Square",
                "Pointed",
                "Oval",
                "Full",
                "Gaunt",
                "Strong jaw",
                "High cheekbones",
                "Long",
                "Heart-shaped",
                "Broad",
            ]),
        ),
        choice(
            "Face",
            "Nose",
            Options::Named(&[
                "Natural",
                "Wide",
                "Narrow",
                "Prominent",
                "Upturned",
                "Hooked",
            ]),
        ),
        choice("Face", "Lips", Options::Named(&["Natural", "Full", "Thin"])),
        choice("Face", "Skin", Options::Colors(&SKIN_COLORS)),
        choice(
            "Face",
            "Eyes",
            Options::Colors(&[
                0x55200f, 0x94652f, 0x3f7a45, 0x33617c, 0x4a4a80, 0x4b8fd0, 0x9fb0ab, 0x8fd9cf,
            ]),
        ),
        choice("Hair", "Eyebrows", Options::Numbered(6)),
        choice(
            "Hair",
            "Hair",
            Options::Named(&[
                "Shaved", "Cropped", "Tousled", "Swept", "Slick", "Afro", "Bob", "Pageboy", "Long",
                "Ponytail", "Braid",
            ]),
        ),
        choice("Hair", "Hair color", Options::Colors(&HAIR_COLORS)),
        choice(
            "Hair",
            "Beard",
            Options::Named(&["None", "Stubble", "Moustache", "Goatee", "Short", "Full"]),
        ),
        choice(
            "Clothes",
            "Outfit",
            Options::Named(&[
                "T-shirt",
                "Striped shirt",
                "Work shirt",
                "Field jacket",
                "Overalls",
                "Suit",
            ]),
        ),
        choice("Clothes", "Color", Options::Colors(&SHIRT_COLORS)),
    ];

    /// Accepts anything, since it may come from another player.
    pub fn from_bytes(bytes: LookBytes) -> Self {
        if bytes[0] == RANDOM {
            let seed = bytes[1..].iter().fold(0u64, |seed, b| {
                seed.wrapping_mul(257).wrapping_add(*b as u64)
            });
            return Self::random(seed);
        }
        let mut i = 0;
        let mut next = || {
            let value = bytes[i] % Self::CHOICES[i].options.len();
            i += 1;
            value
        };
        Self {
            sex: next(),
            age: next(),
            features: next(),
            face: next(),
            nose: next(),
            lips: next(),
            skin: next(),
            eyes: next(),
            brows: next(),
            hair: next(),
            hair_color: next(),
            beard: next(),
            outfit: next(),
            outfit_color: next(),
        }
    }

    pub fn to_bytes(self) -> LookBytes {
        [
            self.sex,
            self.age,
            self.features,
            self.face,
            self.nose,
            self.lips,
            self.skin,
            self.eyes,
            self.brows,
            self.hair,
            self.hair_color,
            self.beard,
            self.outfit,
            self.outfit_color,
        ]
    }

    /// A look whose parts go together, unlike one made of random bytes.
    pub fn random(seed: u64) -> Self {
        let mut state = (seed ^ 0x5bd1_e995).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |from: &[u8]| {
            state = (state ^ (state >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            from[((state >> 33) % from.len() as u64) as usize]
        };
        let sex = pick(&[0, 0, 1, 3, 4, 4]);
        let feminine = sex >= 3;
        let age = pick(&[0, 0, 1, 1, 2, 3]);
        let features = pick(&[0, 1, 2, 3, 4, 5]);
        let skin = match features {
            0 => pick(&[0, 1, 1, 2]),
            1 => pick(&[5, 6, 7]),
            2 => pick(&[0, 1, 2]),
            3 => pick(&[3, 4, 5]),
            4 => pick(&[1, 2, 3]),
            _ => pick(&[2, 3, 4, 5]),
        };
        Self {
            sex,
            age,
            features,
            face: pick(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
            nose: pick(&[0, 0, 1, 2, 3, 4, 5]),
            lips: pick(&[0, 0, 1, 2]),
            skin,
            eyes: if skin > 2 {
                pick(&[0, 0, 1])
            } else {
                pick(&[0, 1, 2, 3, 4, 5, 6])
            },
            brows: if feminine {
                pick(&[1, 2, 4])
            } else {
                pick(&[0, 3, 5])
            },
            hair: if feminine {
                pick(&[1, 5, 7, 8, 9, 10])
            } else {
                pick(&[0, 1, 2, 3, 4, 5])
            },
            hair_color: match (age, skin) {
                (3, _) => pick(&[8, 9]),
                (_, 3..) => pick(&[0, 0, 1]),
                _ => pick(&[0, 1, 2, 3, 4, 5, 7]),
            },
            beard: if feminine {
                0
            } else {
                pick(&[0, 0, 1, 1, 2, 3, 4, 5])
            },
            outfit: pick(&[0, 1, 2, 3, 4, 5]),
            outfit_color: pick(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        }
    }

    /// Whether to use the darker of the two photographs, and how to tint it.
    pub fn skin(&self) -> (bool, Rgb) {
        [
            (false, Rgb::new(1.04, 1.06, 1.10)),
            (false, Rgb::new(0.95, 0.90, 0.86)),
            (false, Rgb::new(0.76, 0.66, 0.55)),
            (false, Rgb::new(0.58, 0.46, 0.35)),
            (true, Rgb::new(2.0, 2.0, 1.9)),
            (true, Rgb::new(1.30, 1.30, 1.25)),
            (true, Rgb::new(0.85, 0.88, 0.90)),
            (true, Rgb::new(0.48, 0.52, 0.60)),
        ][self.skin as usize]
    }

    pub fn hair_rgb(&self) -> Rgb {
        srgb(HAIR_COLORS[self.hair_color as usize])
    }

    pub fn outfit_rgb(&self) -> Rgb {
        srgb(SHIRT_COLORS[self.outfit_color as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_survive_the_trip_to_other_players() {
        for seed in 0..200 {
            let look = Look::random(seed);
            assert_eq!(Look::from_bytes(look.to_bytes()), look);
        }
    }

    #[test]
    fn any_bytes_make_a_valid_look() {
        for fill in 0..=255 {
            let look = Look::from_bytes([fill; 14]).to_bytes();
            for (byte, choice) in look.iter().zip(&Look::CHOICES) {
                assert!(*byte < choice.options.len(), "{}", choice.name);
            }
        }
    }

    #[test]
    fn random_looks_differ() {
        let seeded = |n: u8| {
            let mut bytes = [n; 14];
            bytes[0] = RANDOM;
            Look::from_bytes(bytes)
        };
        let different = (1..50).filter(|n| seeded(*n) != seeded(0)).count();
        assert_eq!(different, 49);
    }
}
