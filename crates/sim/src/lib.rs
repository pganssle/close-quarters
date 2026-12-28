//! The game itself: maps, weapons, movement, combat and bots.
//!
//! Nothing here knows about rendering, browsers or sockets. A [`Host`] steps
//! the [`World`]; clients only see [`protocol`] messages.
//!
//! Conventions: the floor is the xz-plane, in metres. Yaw 0 faces -z and
//! increases counter-clockwise seen from above, so turning left adds yaw.

pub mod bot;
pub mod campaign;
pub mod host;
pub mod map;
#[cfg(test)]
mod playtest;
pub mod predict;
pub mod protocol;
pub mod rng;
mod tutorial;
pub mod walk;
pub mod weapon;
pub mod world;

pub use host::Host;
pub use map::Map;
pub use protocol::{ClientMsg, Event, Input, PlayerId, PlayerView, ServerMsg, Snapshot};
pub use weapon::Weapon;
pub use world::World;

use glam::Vec2;

pub const PLAYER_RADIUS: f32 = 0.35;
pub const EYE_HEIGHT: f32 = 1.6;
pub const MAX_HEALTH: f32 = 100.0;
/// How much lower a player's head is when fully ducked. Leaves it below the
/// top of a crate.
pub const DUCK_DEPTH: f32 = 0.95;

/// Where someone is, as far as seeing and shooting are concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    pub pos: Vec2,
    /// Of the feet above the floor.
    pub height: f32,
    /// 0 standing, 1 fully ducked.
    pub duck: f32,
}

impl Stand {
    /// Height of the eyes. Guns are held about there too.
    pub fn eyes(&self) -> f32 {
        self.height + EYE_HEIGHT - self.duck * DUCK_DEPTH
    }

    /// Height of the top of the head.
    pub fn top(&self) -> f32 {
        self.eyes() + 0.1
    }
}

/// The direction a yaw faces, as (x, z).
pub fn forward(yaw: f32) -> Vec2 {
    Vec2::new(-yaw.sin(), -yaw.cos())
}

/// The direction to the right of a yaw, as (x, z).
pub fn right(yaw: f32) -> Vec2 {
    Vec2::new(yaw.cos(), -yaw.sin())
}

/// The yaw that faces along `dir`.
pub fn yaw_towards(dir: Vec2) -> f32 {
    (-dir.x).atan2(-dir.y)
}

/// Wraps an angle to -π..π.
pub fn wrap_angle(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

/// How far `target` is to the left (positive) or right (negative) of where
/// someone at `from` facing `yaw` is looking, in radians.
pub fn bearing(from: Vec2, yaw: f32, target: Vec2) -> f32 {
    wrap_angle(yaw_towards(target - from) - yaw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn yaw_round_trips_through_direction() {
        for i in -30..30 {
            let yaw = i as f32 * 0.1;
            assert!((yaw_towards(forward(yaw)) - yaw).abs() < 1e-4);
        }
    }

    #[test]
    fn turning_left_adds_yaw() {
        let left = -right(0.0);
        assert!((yaw_towards(left) - FRAC_PI_2).abs() < 1e-5);
        assert!(bearing(Vec2::ZERO, 0.0, left) > 0.0);
        assert!(bearing(Vec2::ZERO, 0.0, right(0.0)) < 0.0);
    }

    #[test]
    fn wrap_angle_takes_the_short_way() {
        assert!((wrap_angle(3.5) - (3.5 - std::f32::consts::TAU)).abs() < 1e-5);
        assert!((wrap_angle(-0.5) + 0.5).abs() < 1e-5);
    }
}
