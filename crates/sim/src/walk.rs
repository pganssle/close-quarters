//! How people move. The host and the players' browsers run the same rules, so
//! that players can see their own steps before the host confirms them.

use crate::{Input, Map, PLAYER_RADIUS, forward, right};
use glam::Vec2;

pub const WALK_SPEED: f32 = 3.6;
const SPRINT_FACTOR: f32 = 1.6;
/// Enough to get onto a crate, in metres per second.
const JUMP_SPEED: f32 = 5.2;
const GRAVITY: f32 = 13.0;
/// Seconds of sprinting in a full tank, and seconds to refill it.
pub const SPRINT_DRAIN: f32 = 4.0;
const SPRINT_REFILL: f32 = 6.0;
/// Seconds to get all the way down, or back up.
const DUCK_TIME: f32 = 0.22;
/// Walking speed when ducked or using a med pack, relative to a normal walk.
pub const CREEP: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub pos: Vec2,
    /// Of the feet above the floor.
    pub height: f32,
    /// Upward speed.
    pub rise: f32,
    /// 0 standing, 1 fully ducked.
    pub duck: f32,
    /// How full the sprinting tank is.
    pub sprint: f32,
    /// Set when the tank runs dry; sprinting needs a breather after that.
    pub winded: bool,
}

/// What happened during a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Pushed against something.
    pub blocked: bool,
    pub jumped: bool,
    pub landed: bool,
}

impl Body {
    /// `slow` is for those who are busy with a med pack, and `others` are the
    /// places of everyone who is in the way.
    pub fn step(
        &mut self,
        map: &Map,
        input: &Input,
        slow: bool,
        others: impl Iterator<Item = Vec2>,
        dt: f32,
    ) -> Outcome {
        let walk = input.walk.clamp_length_max(1.0);
        let moving = walk.length() > 0.1;

        // Being able to duck in the air would be a way to dodge.
        let down = input.duck && self.height <= map.ground(self.pos);
        let change = dt / DUCK_TIME;
        self.duck = (self.duck + if down { change } else { -change }).clamp(0.0, 1.0);
        let creeping = self.duck > 0.5 || slow;

        let sprinting = input.sprint
            && !creeping
            && moving
            && walk.y > 0.0
            && !self.winded
            && self.sprint > 0.0;
        if sprinting {
            self.sprint = (self.sprint - dt / SPRINT_DRAIN).max(0.0);
            self.winded = self.sprint == 0.0;
        } else {
            self.sprint = (self.sprint + dt / SPRINT_REFILL).min(1.0);
            self.winded &= self.sprint < 0.35;
        }
        let speed = WALK_SPEED
            * if sprinting { SPRINT_FACTOR } else { 1.0 }
            * if creeping { CREEP } else { 1.0 }
            * map.floor_at(self.pos).speed_factor();
        let step = (right(input.yaw) * walk.x + forward(input.yaw) * walk.y) * speed * dt;
        let (pos, blocked) = map.slide(self.pos, step, self.height);
        self.pos = pos;
        for other in others {
            let away = self.pos - other;
            let gap = away.length();
            if gap < PLAYER_RADIUS * 2.0 && gap > 1e-4 {
                let apart = away / gap * (PLAYER_RADIUS * 2.0 - gap);
                self.pos = map.slide(self.pos, apart, self.height).0;
            }
        }
        let (jumped, landed) = self.jump(map, input, dt);
        Outcome {
            blocked: moving && blocked > 0.6,
            jumped,
            landed,
        }
    }

    fn jump(&mut self, map: &Map, input: &Input, dt: f32) -> (bool, bool) {
        let ground = map.ground(self.pos);
        let standing = self.height <= ground && self.rise <= 0.0;
        let jumped = standing && input.jump && !input.duck && self.duck < 0.5;
        if jumped {
            self.rise = JUMP_SPEED;
        } else if standing {
            // Up a crate that was all but cleared.
            self.height = ground;
            return (false, false);
        }
        self.height += self.rise * dt - GRAVITY * dt * dt / 2.0;
        self.rise -= GRAVITY * dt;
        let landed = self.height <= ground && self.rise <= 0.0;
        if landed {
            self.height = ground;
            self.rise = 0.0;
        }
        (jumped, landed)
    }
}
