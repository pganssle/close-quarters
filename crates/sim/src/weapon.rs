use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Weapon {
    Knife,
    Pistol,
    Shotgun,
    Rifle,
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub name: &'static str,
    pub damage: f32,
    /// Rays per trigger pull.
    pub pellets: u32,
    /// Largest deviation from the aim direction, in radians.
    pub spread: f32,
    pub range: f32,
    /// Seconds between shots.
    pub interval: f32,
    /// Whether holding the trigger keeps firing.
    pub automatic: bool,
    /// Rounds per magazine. Zero means the weapon uses no ammunition.
    pub magazine: u16,
    pub reload: f32,
    pub max_reserve: u16,
    /// How far away the shot can be heard by bots.
    pub loudness: f32,
}

impl Weapon {
    pub const ALL: [Weapon; 4] = [
        Weapon::Knife,
        Weapon::Pistol,
        Weapon::Shotgun,
        Weapon::Rifle,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub const fn spec(self) -> Spec {
        match self {
            Weapon::Knife => Spec {
                name: "Knife",
                damage: 55.0,
                pellets: 1,
                spread: 0.0,
                range: 1.6,
                interval: 0.5,
                automatic: true,
                magazine: 0,
                reload: 0.0,
                max_reserve: 0,
                loudness: 3.0,
            },
            Weapon::Pistol => Spec {
                name: "Pistol",
                damage: 26.0,
                pellets: 1,
                spread: 0.012,
                range: 45.0,
                interval: 0.22,
                automatic: false,
                magazine: 12,
                reload: 1.3,
                max_reserve: 60,
                loudness: 22.0,
            },
            Weapon::Shotgun => Spec {
                name: "Shotgun",
                damage: 13.0,
                pellets: 9,
                spread: 0.13,
                range: 18.0,
                interval: 0.85,
                automatic: false,
                magazine: 6,
                reload: 2.2,
                max_reserve: 30,
                loudness: 30.0,
            },
            Weapon::Rifle => Spec {
                name: "Rifle",
                damage: 17.0,
                pellets: 1,
                spread: 0.035,
                range: 60.0,
                interval: 0.1,
                automatic: true,
                magazine: 30,
                reload: 1.9,
                max_reserve: 120,
                loudness: 28.0,
            },
        }
    }
}

/// One weapon slot of a player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub owned: bool,
    pub loaded: u16,
    pub reserve: u16,
}
