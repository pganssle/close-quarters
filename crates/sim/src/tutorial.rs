//! How the harmless characters of the tutorial behave, and a proof that the
//! tutorial can be completed.

use crate::{
    Input, Map, bearing,
    map::{Actor, tile_of},
    wrap_angle, yaw_towards,
};
use glam::Vec2;

/// Turning speed in radians per second. Slow enough to be a little unsettling.
const TURN_RATE: f32 = 1.2;
/// How far the player has to get past the double before it follows.
const HEAD_START: f32 = 9.0;
/// How close the double comes.
const PERSONAL_SPACE: f32 = 3.2;

/// Decides what a character does. `visitor` is where the player is.
pub fn act(actor: Actor, map: &Map, pos: Vec2, yaw: f32, visitor: Option<Vec2>, dt: f32) -> Input {
    let turn_to = |target: Vec2| {
        let off = bearing(pos, yaw, target);
        wrap_angle(yaw + off.clamp(-TURN_RATE * dt, TURN_RATE * dt))
    };
    let still = Input {
        yaw,
        ..Input::default()
    };
    let Some(visitor) = visitor else {
        return still;
    };
    match actor {
        Actor::Still | Actor::Fighter | Actor::Cast(_) => Input {
            yaw: if map.can_see(pos, visitor) {
                turn_to(visitor)
            } else {
                yaw
            },
            ..still
        },
        Actor::Pacer => {
            // Turns round on reaching a wall, so its heading is its memory.
            let heading = if crate::forward(yaw).x > 0.0 {
                Vec2::X
            } else {
                Vec2::NEG_X
            };
            let ahead = tile_of(pos + heading * 1.2);
            let heading = if map.walkable(ahead) {
                heading
            } else {
                -heading
            };
            Input {
                yaw: yaw_towards(heading),
                walk: Vec2::new(0.0, 0.55),
                ..still
            }
        }
        Actor::Double => {
            let started = tile_of(pos) != home(map);
            if !started && visitor.x < pos.x + HEAD_START {
                return still;
            }
            let next = map
                .next_step(pos, visitor)
                .filter(|_| !map.can_see(pos, visitor))
                .unwrap_or(visitor);
            let close = map.can_see(pos, visitor) && pos.distance(visitor) < PERSONAL_SPACE;
            Input {
                yaw: yaw_towards(next - pos),
                walk: Vec2::new(0.0, if close { 0.0 } else { 0.8 }),
                ..still
            }
        }
    }
}

fn home(map: &Map) -> glam::IVec2 {
    let double = map.actors.iter().find(|(actor, _)| *actor == Actor::Double);
    double.map_or(glam::IVec2::NEG_ONE, |(_, pos)| tile_of(*pos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Host, Weapon, map::tile_center, playtest::Player};
    use glam::IVec2;

    /// The middle of the tile before a gate, seen from the west.
    fn before(gate: IVec2) -> Vec2 {
        tile_center(gate - IVec2::X)
    }

    fn start() -> Player {
        Player::new(Host::tutorial(4))
    }

    impl Player {
        /// One decision of a player who knows what to do.
        fn play(&mut self) {
            let (pos, weapon) = (self.me().pos, self.me().weapon);
            if !self.me().alive() {
                return self.act(Input::default());
            }
            let enemy = self.enemy();
            let gate = self.now.gates.iter().rposition(|open| *open).unwrap();
            let exit = tile_center(self.map.gates[gate] + IVec2::X * 2);
            if let Some(at) = enemy
                && self.shoot(at)
            {
                return;
            }
            if pos.x < exit.x - 0.5 {
                self.walk_to(exit);
            } else if let Some(at) = enemy.filter(|_| weapon == Weapon::Knife) {
                self.walk_to(at.pos);
            } else {
                self.walk_to(before(self.map.gates[gate + 1]));
            }
        }
    }

    #[test]
    fn the_player_starts_with_the_exit_at_their_back_and_only_a_knife() {
        let player = start();
        let gate = tile_center(player.map.gates[0]);
        assert!(bearing(player.me().pos, player.me().yaw, gate).abs() > 3.0);
        assert!(player.now.gates[0] && !player.now.gates[1]);
        assert_eq!(player.me().weapon, Weapon::Knife);
        assert!(!player.now.own.slots[Weapon::Pistol.index()].owned);
    }

    #[test]
    fn walking_backwards_leads_out_of_the_first_room() {
        let mut player = start();
        let yaw = player.me().yaw;
        for _ in 0..60 {
            player.act(Input {
                walk: Vec2::NEG_Y,
                yaw,
                ..Input::default()
            });
        }
        assert!(player.me().pos.x > tile_center(player.map.gates[0]).x);
    }

    #[test]
    fn the_tutorial_can_be_completed() {
        let mut player = start();
        let mut steps = 0;
        while !player.finished() {
            player.play();
            steps += 1;
            assert!(steps < 30 * 240, "stuck at {}", player.me().pos);
        }
        let owned = player.now.own.slots.map(|slot| slot.owned);
        assert_eq!(owned, [true, true, true, false]);
        assert!(player.now.gates.iter().all(|open| *open));
    }

    #[test]
    fn only_the_fighter_hurts_the_player() {
        let mut player = start();
        while !player.finished() {
            player.play();
        }
        let hits: Vec<_> = player
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Hurt { victim, from, .. } if *victim == player.me => Some(from.x),
                _ => None,
            })
            .collect();
        let room = |i: usize| tile_center(player.map.gates[i]).x;
        assert!(
            hits.iter().all(|x| (room(4)..room(5)).contains(x)),
            "{hits:?}"
        );
    }

    #[test]
    fn the_double_has_the_players_face_and_follows_without_attacking() {
        let mut player = start();
        // Play up to the last hall, then stop fighting.
        while !player.now.gates[5] {
            player.play();
        }
        let end = before(player.map.gates[6]);
        for _ in 0..30 * 25 {
            player.walk_to(end);
        }
        let me = player.me().clone();
        let double = player
            .now
            .players
            .iter()
            .find(|p| p.id != me.id && p.look == [77; 14])
            .unwrap();
        let distance = double.pos.distance(me.pos);
        assert!((1.0..4.0).contains(&distance), "{distance}");
        assert!(!player.now.gates[6]);
    }

    #[test]
    fn dying_leads_back_to_the_last_gate_with_the_weapons_kept() {
        let mut player = start();
        while !player.now.gates[4] {
            player.play();
        }
        // Stand in front of the fighter and take it.
        let mut died = false;
        for _ in 0..30 * 120 {
            let goal = before(player.map.gates[5]);
            player.walk_to(goal);
            died |= !player.me().alive();
            if died && player.me().alive() {
                break;
            }
        }
        assert!(died, "the fighter is harmless");
        let gate = tile_center(player.map.gates[4]).x;
        assert!((player.me().pos.x - gate - 2.0).abs() < 1.0);
        assert!(player.now.own.slots[Weapon::Shotgun.index()].owned);
    }
}
