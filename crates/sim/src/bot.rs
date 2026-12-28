//! Computer-controlled players.
//!
//! They are deliberately mediocre. Their human opponents cannot see where they
//! are going, so bots react slowly, turn slowly and aim with a wandering error.

use crate::{
    Input, Map, PlayerId, Stand, bearing,
    map::PickupKind,
    rng::Rng,
    weapon::{Slot, Weapon},
    wrap_angle,
};
use glam::Vec2;

const FIELD_OF_VIEW: f32 = 2.2;
const SIGHT: f32 = 26.0;
const TURN_RATE: f32 = 2.8;
/// Seconds an enemy must be in view before the bot shoots.
const REACTION: f32 = 0.7;
const AIM_ERROR: f32 = 0.16;

#[derive(Clone, Debug, Default)]
pub struct Brain {
    target: Option<PlayerId>,
    /// How long the current target has been in view.
    seen_for: f32,
    goal: Option<Vec2>,
    /// Phase of the slow sway in the bot's aim.
    sway: f32,
    stuck_for: f32,
    last_pos: Vec2,
    strafe: f32,
}

/// What a bot may base its decision on.
pub struct Senses<'a> {
    pub map: &'a Map,
    pub pickups: &'a [bool],
    pub pos: Vec2,
    pub stand: Stand,
    pub medpacks: u8,
    /// Reloading or using a med pack.
    pub busy: bool,
    pub yaw: f32,
    pub health: f32,
    pub weapon: Weapon,
    pub slots: &'a [Slot; 4],
    /// Living opponents.
    pub enemies: &'a [(PlayerId, Stand)],
    /// The nearest gunshot or attacker noticed since the last decision.
    pub noise: Option<Vec2>,
}

impl Brain {
    /// Goes somewhere, unless there is someone to fight.
    pub fn seek(&mut self, goal: Vec2) {
        if self.target.is_none() {
            self.goal = Some(goal);
        }
    }

    pub fn has_target(&self) -> bool {
        self.target.is_some()
    }

    pub fn think(&mut self, s: &Senses, rng: &mut Rng, dt: f32) -> Input {
        self.sway += dt * 1.7;
        if let Some(noise) = s.noise
            && self.target.is_none()
        {
            self.goal = Some(noise);
        }

        let visible = s
            .enemies
            .iter()
            .filter(|(_, stand)| {
                let at = &stand.pos;
                at.distance(s.pos) < SIGHT
                    && bearing(s.pos, s.yaw, *at).abs() < FIELD_OF_VIEW / 2.0
                    && s.map.sees(&s.stand, stand)
            })
            .min_by(|a, b| a.1.pos.distance(s.pos).total_cmp(&b.1.pos.distance(s.pos)));

        let mut input = Input {
            yaw: s.yaw,
            select: best_weapon(s).filter(|w| *w != s.weapon),
            ..Input::default()
        };
        match visible {
            Some(&(id, Stand { pos: at, .. })) => {
                if self.target != Some(id) {
                    self.target = Some(id);
                    self.seen_for = 0.0;
                    self.strafe = rng.signed();
                }
                self.seen_for += dt;
                // Remember where the enemy was, to give chase if it vanishes.
                self.goal = Some(at);
                self.fight(s, at, &mut input, dt);
            }
            None => {
                self.target = None;
                self.travel(s, rng, &mut input, dt);
                input.heal = s.medpacks > 0 && s.health < 45.0;
            }
        }
        input.duck = s.busy && s.map.has_cover(s.pos);
        if input.duck {
            input.walk = Vec2::ZERO;
        }
        input
    }

    fn fight(&self, s: &Senses, at: Vec2, input: &mut Input, dt: f32) {
        let error = (self.sway.sin() + (self.sway * 2.3).sin() * 0.5) * AIM_ERROR;
        let off = bearing(s.pos, s.yaw, at) + error;
        input.yaw = wrap_angle(s.yaw + off.clamp(-TURN_RATE * dt, TURN_RATE * dt));

        let spec = s.weapon.spec();
        let distance = at.distance(s.pos);
        let reach = spec.range.min(20.0);
        let advance = if distance > reach * 0.6 {
            1.0
        } else if distance < 3.0 && spec.magazine > 0 {
            -0.5
        } else {
            0.0
        };
        input.walk = Vec2::new(self.strafe * 0.5, advance);

        // Tap semi-automatic weapons, and fire automatic ones in bursts.
        let rhythm = (self.sway * 3.0).sin() > 0.0;
        input.fire = self.seen_for > REACTION && off.abs() < 0.25 && distance < reach && rhythm;
    }

    fn travel(&mut self, s: &Senses, rng: &mut Rng, input: &mut Input, dt: f32) {
        let slot = s.slots[s.weapon.index()];
        input.reload = slot.loaded < s.weapon.spec().magazine / 2 && slot.reserve > 0;

        self.stuck_for = if s.pos.distance(self.last_pos) < 0.2 * dt {
            self.stuck_for + dt
        } else {
            0.0
        };
        self.last_pos = s.pos;
        if self.stuck_for > 1.0 {
            self.goal = None;
            self.stuck_for = 0.0;
        }

        let goal = *self.goal.get_or_insert_with(|| choose_goal(s, rng));
        let Some(next) = s.map.next_step(s.pos, goal) else {
            self.goal = None;
            return;
        };
        let off = bearing(s.pos, s.yaw, next);
        input.yaw = wrap_angle(s.yaw + off.clamp(-TURN_RATE * dt, TURN_RATE * dt));
        // Slow down for corners, or the bot orbits its next waypoint.
        input.walk.y = off.cos().max(0.0).powi(4) * 0.9;
    }
}

fn best_weapon(s: &Senses) -> Option<Weapon> {
    [
        Weapon::Rifle,
        Weapon::Shotgun,
        Weapon::Pistol,
        Weapon::Knife,
    ]
    .into_iter()
    .find(|w| {
        let slot = s.slots[w.index()];
        slot.owned && (w.spec().magazine == 0 || slot.loaded + slot.reserve > 0)
    })
}

fn choose_goal(s: &Senses, rng: &mut Rng) -> Vec2 {
    let useful = |kind: PickupKind| match kind {
        PickupKind::Health => s.health < 60.0 && s.medpacks == 0,
        PickupKind::Ammo => false,
        PickupKind::Gun(gun) => !s.slots[gun.index()].owned,
    };
    let wanted: Vec<Vec2> = std::iter::zip(&s.map.pickups, s.pickups)
        .filter(|(pickup, there)| **there && useful(pickup.kind))
        .map(|(pickup, _)| pickup.pos)
        .collect();
    let places = if wanted.is_empty() || rng.unit() < 0.4 {
        &s.map.spawns
    } else {
        &wanted
    };
    places[rng.below(places.len())]
}
