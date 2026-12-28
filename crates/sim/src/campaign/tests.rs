use super::*;
use crate::{
    Event, Host, Input, Map,
    map::{Tile, tile_center},
    playtest::Player,
};
use glam::{IVec2, Vec2};
use std::collections::HashSet;

const SECOND: usize = 30;

/// Whether a tile can be stood on while every gate is open.
fn open_ground(map: &Map, at: At) -> bool {
    map.gates.contains(&IVec2::from(at)) || map.tile(IVec2::from(at)) != Tile::Wall
}

fn play(number: usize) -> Player {
    Player::new(Host::mission(number, 4))
}

impl Player {
    /// One decision of a player who follows the objective and shoots back.
    fn follow(&mut self) {
        if !self.me().alive() || self.now.own.respawn.is_some() {
            return self.act(Input::default());
        }
        if let Some(at) = self.enemy()
            && self.shoot(at)
        {
            return;
        }
        match self.now.scene.as_ref().and_then(|scene| scene.goal) {
            Some(goal) if goal.distance(self.me().pos) > self.reach(goal) => self.walk_to(goal),
            _ => self.act(Input {
                yaw: self.me().yaw,
                ..Input::default()
            }),
        }
    }

    /// How close to get to a goal. People don't like to be walked into.
    fn reach(&self, goal: Vec2) -> f32 {
        let someone = self.now.players.iter().any(|p| p.pos == goal);
        if someone { 4.0 } else { 0.4 }
    }

    fn follow_until(&mut self, seconds: usize, mut done: impl FnMut(&Self) -> bool) {
        for _ in 0..seconds * SECOND {
            if done(self) {
                return;
            }
            self.follow();
        }
        let scene = self.now.scene.as_ref().unwrap();
        panic!(
            "stuck at {} with {scene:?}",
            self.me().pos / crate::map::TILE
        );
    }

    fn objective(&self) -> &str {
        &self.now.scene.as_ref().unwrap().objective
    }

    /// Up to the loading bay, where Saye can be seen.
    fn reach_saye(&mut self) {
        self.follow_until(120, |p| p.objective() == "Shut the grille");
        while !self.is_in((15, 9)) {
            self.walk_to(tile_center(IVec2::new(15, 9)));
        }
    }

    fn heard(&self, line: &str) -> usize {
        let said = |e: &&Event| matches!(e, Event::Said { text, .. } if text == line);
        self.events.iter().filter(said).count()
    }

    fn checkpoints(&self) -> usize {
        let saved = self.events.iter().filter(|e| **e == Event::Checkpoint);
        saved.count()
    }

    fn position(&self, name: &str) -> Option<Vec2> {
        let p = self.now.players.iter().find(|p| p.name == name)?;
        p.alive().then_some(p.pos)
    }

    fn is_in(&self, at: At) -> bool {
        self.me().pos.distance(tile_center(at.into())) < 0.5
    }
}

#[test]
fn missions_only_refer_to_what_exists() {
    fn check(mission: &Mission, when: &When) {
        match when {
            When::After(beat, _) => drop(mission.beat(beat)),
            When::Near(who, _) | When::Arrived(who) | When::Hurt(who) | When::Down(who) => {
                mission.part(who);
            }
            When::Any(options) => options.iter().for_each(|when| check(mission, when)),
            When::Quiet | When::In(_) => {}
        }
    }
    for (number, mission) in MISSIONS.iter().enumerate() {
        let map = Map::load(Map::CAMPAIGN + number);
        let gate = |at: &At| map.gates.contains(&IVec2::from(*at));
        let mut said = HashSet::new();
        for beat in mission.beats {
            beat.when.iter().for_each(|when| check(mission, when));
            for action in beat.then {
                match action {
                    Do::Say(_, text) => {
                        assert!(said.insert(text), "said twice, so heard once: {text}");
                    }
                    Do::Enter(who, order) | Do::Order(who, order) => {
                        mission.part(who);
                        match order {
                            Order::Go(route, _) => {
                                assert!(route.iter().all(|at| open_ground(&map, *at)));
                            }
                            Order::Follow(leader, _) => drop(mission.part(leader)),
                            Order::Guard(at) => assert!(open_ground(&map, *at)),
                            Order::Wait | Order::Hunt | Order::Warn => {}
                        }
                    }
                    Do::ShootOver(who) => drop(mission.part(who)),
                    Do::Goal(_, Goal::Someone(who)) => drop(mission.part(who)),
                    Do::Goal(_, Goal::At(at)) => assert!(open_ground(&map, *at), "{at:?}"),
                    Do::Open(gates) | Do::Shut(gates) => assert!(gates.iter().all(gate)),
                    _ => {}
                }
            }
        }
        for part in mission.cast {
            assert!(open_ground(&map, part.at), "{} is in a wall", part.name);
        }
        assert!(open_ground(&map, mission.start));
    }
}

#[test]
fn morning_check_can_be_completed() {
    let mut player = play(0);
    player.follow_until(180, Player::finished);
    assert_eq!(player.checkpoints(), 1);
    assert!(player.position("Saye").is_some());
    assert_eq!(player.heard("I can feel the kick. I can't let go."), 1);
}

#[test]
fn visiting_hours_can_be_completed() {
    let mut player = play(1);
    player.follow_until(240, Player::finished);
    assert_eq!(player.checkpoints(), 1);
    assert!(player.position("Porter").is_some() && player.position("Orderly").is_some());
    let wheels = |e: &&Event| matches!(e, Event::Sound { name, .. } if name == "wheels");
    assert!(player.events.iter().filter(wheels).count() > 3);
}

#[test]
fn the_stretcher_crew_waits_for_vale() {
    let mut player = play(1);
    let start = player.position("Porter").unwrap();
    let corner = tile_center(IVec2::new(1, 13));
    for _ in 0..60 * SECOND {
        let at = player.enemy();
        if at.is_none_or(|at| !player.shoot(at)) {
            player.walk_to(corner);
        }
    }
    assert_eq!(player.position("Southeast"), None);
    assert_eq!(player.position("Porter"), Some(start));
    player.follow_until(60, |p| p.position("Porter") != Some(start));
}

#[test]
fn losing_the_stretcher_crew_leads_back_to_the_pool() {
    let mut player = play(1);
    player.follow_until(120, |p| p.checkpoints() == 1);
    while player.now.own.respawn.is_none() {
        let porter = player.position("Porter").unwrap();
        if !player.shoot(porter) {
            player.walk_to(porter);
        }
    }
    let failure = &player.now.scene.as_ref().unwrap().failure;
    assert_eq!(failure, "The stretcher crew is down");
    while player.now.own.respawn.is_some() {
        player.follow();
    }
    let porter = player.position("Porter").unwrap();
    assert!(porter.distance(tile_center(IVec2::new(9, 7))) < 1.0);
    player.follow_until(240, Player::finished);
}

#[test]
fn vale_dying_leads_back_to_the_pool_too() {
    let mut player = play(1);
    player.follow_until(120, |p| p.checkpoints() == 1);
    // Runs into the arches with the trigger alone.
    let mut ticks = 0;
    while player.now.own.respawn.is_none() {
        let far = tile_center(IVec2::new(1, 5));
        player.walk_to(far);
        ticks += 1;
        assert!(ticks < 300 * SECOND, "nobody attacks");
    }
    while player.now.own.respawn.is_some() {
        player.follow();
    }
    assert_eq!(player.me().health, crate::MAX_HEALTH);
    player.follow_until(240, Player::finished);
}

#[test]
fn the_long_way_home_can_be_completed() {
    let mut player = play(2);
    player.follow_until(240, |p| !p.now.scene.as_ref().unwrap().radio);
    player.follow_until(240, |p| p.objective() == "Hold the roof");
    let rung = player.events.len();
    player.follow_until(240, Player::finished);
    let ring = |e: &&Event| matches!(e, Event::Sound { name, .. } if name == "ring");
    assert!(player.events[rung..].iter().filter(ring).count() >= 9);
    assert!(player.now.scene.as_ref().unwrap().radio);
    assert_eq!(player.checkpoints(), 3);
}

#[test]
fn dying_on_the_roof_starts_the_call_over() {
    let mut player = play(2);
    player.follow_until(240, |p| p.objective() == "Hold the roof");
    let mut ticks = 0;
    while player.now.own.respawn.is_none() {
        player.act(Input::default());
        ticks += 1;
        assert!(ticks < 180 * SECOND, "nobody attacks");
    }
    while player.now.own.respawn.is_some() {
        player.follow();
    }
    assert_eq!(player.objective(), "Hold the roof");
    assert!(player.position("Wave 1").is_none());
    let phone = tile_center(IVec2::new(8, 1));
    assert!(player.me().pos.distance(phone) < 1.5);
    let before = player.events.len();
    player.follow_until(240, Player::finished);
    let answer = |e: &&Event| matches!(e, Event::Sound { name, .. } if name == "ring");
    assert!(player.events[before..].iter().filter(answer).count() >= 9);
}

#[test]
fn lost_property_can_be_completed() {
    let mut player = play(3);
    player.follow_until(300, Player::finished);
    assert_eq!(player.checkpoints(), 3);
    assert_eq!(
        player.heard("Tell me when I get there. I've shut my eyes."),
        1
    );
}

#[test]
fn dying_in_the_cage_leads_back_to_the_first_number() {
    let mut player = play(3);
    player.follow_until(300, |p| p.objective() == "Hold the door");
    let mut ticks = 0;
    while player.now.own.respawn.is_none() {
        player.act(Input::default());
        ticks += 1;
        assert!(ticks < 180 * SECOND, "nobody attacks");
    }
    while player.now.own.respawn.is_some() {
        player.follow();
    }
    assert_eq!(player.objective(), "Hold the door");
    assert!(player.position("Door 1").is_none());
    player.follow_until(300, Player::finished);
}

#[test]
fn sheets_hide_people_for_a_second_or_so() {
    let mut map = Map::load(Map::CAMPAIGN + 3);
    let (from, to) = (IVec2::new(2, 5), IVec2::new(12, 5));
    let (from, to) = (tile_center(from), tile_center(to));
    let hidden = (0..600).filter(|tick| {
        map.time = *tick as f32 / 60.0;
        !map.can_see(from, to)
    });
    // Out of ten seconds.
    assert!((180..260).contains(&hidden.count()));
}

#[test]
fn a_bell_rings_before_the_presses_drown_out_steps() {
    let mut player = play(3);
    let sounds = |p: &Player, sound: &str| {
        let made = |e: &&Event| matches!(e, Event::Sound { name, .. } if name == sound);
        p.events.iter().filter(made).count()
    };
    while sounds(&player, "bell") == 0 {
        assert!(!player.now.scene.as_ref().unwrap().loud);
        player.act(Input::default());
    }
    assert_eq!(sounds(&player, "press"), 0);
    for _ in 0..3 * SECOND {
        player.act(Input::default());
    }
    assert!(player.now.scene.as_ref().unwrap().loud && sounds(&player, "press") > 0);
}

#[test]
fn the_first_shot_goes_over_vales_head() {
    let mut player = play(0);
    let from = player.me().pos;
    while player.heard("That's Saye. Don't hit him.") == 0 {
        player.act(Input::default());
    }
    let shots = |e: &&Event| matches!(e, Event::Shot { .. });
    assert_eq!(player.events.iter().filter(shots).count(), 1);
    assert_eq!(player.me().health, crate::MAX_HEALTH);
    assert!(player.me().pos.distance(from) < 0.1);
}

#[test]
fn the_first_enemy_holds_fire_until_vale_does_not() {
    let mut player = play(0);
    player.follow_until(60, |p| p.position("First").is_some());
    let before = player.events.len();
    for _ in 0..8 * SECOND {
        player.act(Input::default());
    }
    let shots = |e: &&Event| matches!(e, Event::Shot { .. });
    assert_eq!(player.events[before..].iter().filter(shots).count(), 0);
    for _ in 0..10 * SECOND {
        player.act(Input::default());
    }
    assert!(player.events[before..].iter().filter(shots).count() > 0);
}

#[test]
fn shooting_saye_leads_back_to_the_checkpoint() {
    let mut player = play(0);
    player.reach_saye();
    let conversation = player.heard("That's Saye. Don't hit him.");
    while player.now.own.respawn.is_none() {
        let saye = player.position("Saye").unwrap();
        let stand = crate::Stand {
            pos: saye,
            ..Default::default()
        };
        if !player.shoot(stand) {
            player.walk_to(saye);
        }
    }
    assert_eq!(player.now.scene.as_ref().unwrap().failure, "Saye is dead");
    while player.now.own.respawn.is_some() {
        player.follow();
    }
    assert!(player.position("Saye").is_some());
    assert!(player.position("First").is_none());
    assert!(!player.is_in((15, 9)));
    // Nobody wants to hear the same conversation again.
    player.follow_until(120, Player::finished);
    assert_eq!(player.heard("That's Saye. Don't hit him."), conversation);
}

#[test]
fn whoever_steps_where_saye_says_gets_hurt() {
    let hurt = |word: &str, step: Vec2| {
        let mut player = play(0);
        player.reach_saye();
        let saye = player.position("Saye").unwrap();
        let yaw = crate::yaw_towards(saye - player.me().pos);
        let warned = player.heard(word);
        let mut health = player.me().health;
        let mut lost = 0.0;
        for tick in 0..12 * SECOND {
            // Right after a warning, take one step, or stay.
            let fresh = player.heard(word) > warned;
            let walk = if fresh && lost == 0.0 && tick % 30 < 9 {
                step
            } else {
                Vec2::ZERO
            };
            player.act(Input {
                walk,
                yaw,
                ..Input::default()
            });
            lost += (health - player.me().health).max(0.0);
            health = player.me().health;
        }
        lost > 0.0
    };
    assert!(!hurt("Left!", Vec2::ZERO));
    assert!(hurt("Left!", Vec2::NEG_X));
}
