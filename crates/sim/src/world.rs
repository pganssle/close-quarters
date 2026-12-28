use crate::{
    EYE_HEIGHT, Input, MAX_HEALTH, Map, PLAYER_RADIUS, PlayerId, PlayerView, Snapshot, Stand,
    bearing,
    bot::{Brain, Senses},
    forward,
    map::{Actor, PickupKind},
    protocol::Look,
    protocol::{Event, Own, clean_name},
    right,
    rng::Rng,
    tutorial,
    weapon::{Slot, Weapon},
};
use glam::Vec2;
use stage::Stage;

mod stage;

const WALK_SPEED: f32 = 3.6;
const SPRINT_FACTOR: f32 = 1.6;
/// Enough to get onto a crate, in metres per second.
const JUMP_SPEED: f32 = 5.2;
const GRAVITY: f32 = 13.0;
/// Seconds of sprinting in a full tank, and seconds to refill it.
const SPRINT_DRAIN: f32 = 4.0;
const SPRINT_REFILL: f32 = 6.0;
const RESPAWN_DELAY: f32 = 4.0;
const PICKUP_DELAY: f32 = 15.0;
const PICKUP_REACH: f32 = 1.0;
/// Seconds until dropped ammunition disappears in a match.
const DROP_LIFETIME: f32 = 30.0;
/// Targets are a little wider than bodies. Everyone is shooting blind.
const HIT_RADIUS: f32 = 0.5;
const KNIFE_ARC: f32 = 1.2;
const HEALTH_PACK: f32 = 50.0;
const MAX_MEDPACKS: u8 = 2;
/// Seconds it takes to use a med pack.
const HEAL_TIME: f32 = 2.0;
/// Seconds to get all the way down, or back up.
const DUCK_TIME: f32 = 0.22;
/// Walking speed when ducked or using a med pack, relative to a normal walk.
const CREEP: f32 = 0.5;
/// A crouch steadies the gun.
const DUCKED_SPREAD: f32 = 0.6;
const INTERMISSION: f32 = 10.0;
/// Seconds after which a silent client's last input no longer counts. Browsers
/// stop running a page in a background tab, possibly with a key held down.
const INPUT_LIFETIME: f32 = 0.5;

const BOT_NAMES: [&str; 12] = [
    "Squinty", "Grimace", "Dimples", "Jowls", "Brow", "Scowl", "Smirk", "Wink", "Freckles", "Pout",
    "Sneer", "Chins",
];

#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Bots fill the match up to this many players and leave as humans join.
    pub fill_to: usize,
    pub match_seconds: f32,
    pub first_map: usize,
    pub seed: u64,
}

#[derive(Clone, Debug)]
struct Player {
    id: PlayerId,
    name: String,
    look: Look,
    brain: Option<Brain>,
    /// The part this player has in the tutorial, if any.
    actor: Option<Actor>,
    input: Input,
    input_age: f32,
    /// Presses that arrived since the last step. Kept apart from `input` so
    /// that a click shorter than a step still counts.
    clicked: bool,
    reload_pressed: bool,
    jump_pressed: bool,
    heal_pressed: bool,
    pos: Vec2,
    /// Of the feet above the floor.
    height: f32,
    /// Upward speed.
    rise: f32,
    duck: f32,
    yaw: f32,
    health: f32,
    weapon: Weapon,
    slots: [Slot; 4],
    cooldown: f32,
    reload_left: Option<f32>,
    medpacks: u8,
    heal_left: Option<f32>,
    sprint: f32,
    /// Set when the tank runs dry; sprinting needs a breather after that.
    winded: bool,
    respawn: f32,
    bump_cooldown: f32,
    noise: Option<Vec2>,
    kills: u16,
    deaths: u16,
}

impl Player {
    fn alive(&self) -> bool {
        self.health > 0.0
    }

    fn stand(&self) -> Stand {
        Stand {
            pos: self.pos,
            height: self.height,
            duck: self.duck,
        }
    }

    fn slot(&mut self) -> &mut Slot {
        &mut self.slots[self.weapon.index()]
    }

    fn equip_basics(&mut self) {
        self.slots = [Slot::default(); 4];
        self.slots[Weapon::Knife.index()].owned = true;
        self.slots[Weapon::Pistol.index()] = Slot {
            owned: true,
            loaded: Weapon::Pistol.spec().magazine,
            reserve: 36,
        };
        self.weapon = Weapon::Pistol;
        self.cooldown = 0.0;
        self.reload_left = None;
        self.medpacks = 1;
        self.heal_left = None;
        self.sprint = 1.0;
        self.winded = false;
    }
}

/// What someone still had on them when they died.
#[derive(Clone)]
struct Drop {
    pos: Vec2,
    /// Per weapon.
    rounds: [u16; 4],
    left: f32,
}

pub struct World {
    config: Config,
    map_index: usize,
    match_number: u32,
    map: Map,
    players: Vec<Player>,
    next_id: PlayerId,
    /// Seconds until each pickup is back; zero when it is there.
    pickups: Vec<f32>,
    drops: Vec<Drop>,
    time_left: f32,
    intermission: bool,
    events: Vec<Event>,
    rng: Rng,
    /// Progress through the tutorial, when that is what is being played.
    tutorial: Option<Progress>,
    /// The mission of the campaign that is being played, if any.
    stage: Option<Box<Stage>>,
}

#[derive(Clone, Copy, Debug)]
struct Progress {
    /// Where the player starts over after dying.
    checkpoint: Vec2,
    finished: bool,
}

impl World {
    pub fn new(config: Config) -> Self {
        let map = Map::load(config.first_map);
        let is_tutorial = config.first_map == Map::TUTORIAL;
        let stage = map.mission.map(|mission| Box::new(Stage::new(mission)));
        let mut world = Self {
            config,
            map_index: if is_tutorial || stage.is_some() {
                config.first_map
            } else {
                config.first_map % Map::COUNT
            },
            tutorial: is_tutorial.then(|| Progress {
                checkpoint: map.spawns[0],
                finished: false,
            }),
            match_number: 0,
            pickups: vec![0.0; map.pickups.len()],
            drops: Vec::new(),
            map,
            players: Vec::new(),
            next_id: 1,
            time_left: config.match_seconds,
            intermission: false,
            events: Vec::new(),
            rng: Rng::new(config.seed),
            stage,
        };
        if is_tutorial {
            world.place_actors();
        }
        world.balance_bots();
        world
    }

    pub fn map_index(&self) -> usize {
        self.map_index
    }

    /// Goes up each time a new match starts.
    pub fn match_number(&self) -> u32 {
        self.match_number
    }

    pub fn join(&mut self, name: &str, look: Look) -> PlayerId {
        let patient = self.stage.as_ref().map(|stage| stage.patient_name());
        let id = self.add(clean_name(patient.unwrap_or(name)), look, None);
        for p in &mut self.players {
            if p.actor == Some(Actor::Double) {
                p.look = look;
            }
        }
        self.balance_bots();
        id
    }

    pub fn leave(&mut self, id: PlayerId) {
        self.players.retain(|p| p.id != id);
        self.balance_bots();
    }

    pub fn set_input(&mut self, id: PlayerId, input: Input) {
        let Some(p) = self.players.iter_mut().find(|p| p.id == id) else {
            return;
        };
        // One NaN from a client would spread to everyone's positions.
        if !input.yaw.is_finite() || !input.walk.is_finite() {
            return;
        }
        p.clicked |= input.fire && !p.input.fire;
        p.reload_pressed |= input.reload;
        p.jump_pressed |= input.jump;
        p.heal_pressed |= input.heal;
        let select = input.select.or(p.input.select);
        p.input = Input { select, ..input };
        p.input_age = 0.0;
    }

    pub fn step(&mut self, dt: f32) {
        self.time_left -= dt;
        if self.time_left <= 0.0 {
            if self.intermission {
                self.start_match();
            } else {
                self.intermission = true;
                self.time_left = INTERMISSION;
            }
        }
        for left in &mut self.pickups {
            *left = (*left - dt).max(0.0);
        }
        if self.intermission {
            return;
        }
        if !self.on_stage(dt) {
            return;
        }
        self.drops.retain_mut(|drop| {
            drop.left -= dt;
            drop.left > 0.0
        });
        self.think(dt);
        for p in self.players.iter_mut().filter(|p| p.brain.is_none()) {
            p.input_age += dt;
            if p.input_age > INPUT_LIFETIME {
                p.input = Input {
                    yaw: p.yaw,
                    ..Input::default()
                };
            }
        }
        for i in 0..self.players.len() {
            if self.players[i].alive() {
                self.walk(i, dt);
                if !self.hands_full(i) {
                    self.heal(i, dt);
                    self.handle_weapon(i, dt);
                }
                if !matches!(self.players[i].actor, Some(Actor::Cast(_))) {
                    self.collect(i);
                    self.scavenge(i);
                }
            } else if self.players[i].actor.is_none() {
                self.players[i].respawn -= dt;
                if self.players[i].respawn <= 0.0 {
                    self.spawn(i);
                }
            }
            let p = &mut self.players[i];
            p.clicked = false;
            p.reload_pressed = false;
            p.jump_pressed = false;
            p.heal_pressed = false;
            p.input.select = None;
        }
        if self.tutorial.is_some() {
            self.direct();
        }
        self.direct_stage(dt);
    }

    /// Removes and returns everything that happened since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// The state as shown to one player, or `None` if they have left.
    pub fn snapshot(&self, id: PlayerId, events: &[Event]) -> Option<Snapshot> {
        let own = self.players.iter().find(|p| p.id == id)?;
        Some(Snapshot {
            time_left: self.time_left,
            intermission: self.intermission,
            players: self
                .players
                .iter()
                .map(|p| PlayerView {
                    id: p.id,
                    name: p.name.clone(),
                    look: p.look,
                    bot: p.brain.is_some(),
                    pos: p.pos,
                    height: p.height,
                    duck: p.duck,
                    yaw: p.yaw,
                    health: p.health,
                    weapon: p.weapon,
                    healing: p.heal_left.is_some(),
                    kills: p.kills,
                    deaths: p.deaths,
                })
                .collect(),
            pickups: self.pickups.iter().map(|left| *left == 0.0).collect(),
            drops: self.drops.iter().map(|drop| drop.pos).collect(),
            gates: (0..self.map.gates.len())
                .map(|i| self.map.gate_open(i))
                .collect(),
            events: events.to_vec(),
            own: Own {
                slots: own.slots,
                reloading: own
                    .reload_left
                    .map(|left| 1.0 - left / own.weapon.spec().reload),
                respawn: self
                    .stage_restart()
                    .or((!own.alive()).then_some(own.respawn.max(0.0))),
                sprint: own.sprint,
                medpacks: own.medpacks,
                healing: own.heal_left.map(|left| 1.0 - left / HEAL_TIME),
            },
            scene: self.scene(),
        })
    }

    fn add(&mut self, name: String, look: Look, brain: Option<Brain>) -> PlayerId {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.players.push(Player {
            id,
            name,
            look,
            brain,
            actor: None,
            input: Input::default(),
            input_age: 0.0,
            clicked: false,
            reload_pressed: false,
            jump_pressed: false,
            heal_pressed: false,
            pos: Vec2::ZERO,
            height: 0.0,
            rise: 0.0,
            duck: 0.0,
            yaw: 0.0,
            health: 0.0,
            weapon: Weapon::Pistol,
            slots: [Slot::default(); 4],
            cooldown: 0.0,
            reload_left: None,
            medpacks: 0,
            heal_left: None,
            sprint: 1.0,
            winded: false,
            respawn: 0.0,
            bump_cooldown: 0.0,
            noise: None,
            kills: 0,
            deaths: 0,
        });
        self.spawn(self.players.len() - 1);
        id
    }

    fn balance_bots(&mut self) {
        if self.tutorial.is_some() || self.stage.is_some() {
            return;
        }
        while self.players.len() > self.config.fill_to {
            let Some(bot) = self.players.iter().rposition(|p| p.brain.is_some()) else {
                return;
            };
            self.players.remove(bot);
        }
        while self.players.len() < self.config.fill_to {
            let taken = |name: &str| self.players.iter().any(|p| p.name == name);
            let free: Vec<&str> = BOT_NAMES.into_iter().filter(|n| !taken(n)).collect();
            let name = if free.is_empty() {
                format!("Extra {}", self.next_id)
            } else {
                free[self.rng.below(free.len())].to_owned()
            };
            let look = self.random_look();
            self.add(name, look, Some(Brain::default()));
        }
    }

    fn start_match(&mut self) {
        self.map_index = (self.map_index + 1) % Map::COUNT;
        self.match_number += 1;
        self.map = Map::load(self.map_index);
        self.pickups = vec![0.0; self.map.pickups.len()];
        self.drops.clear();
        self.intermission = false;
        self.time_left = self.config.match_seconds;
        self.events.clear();
        for p in &mut self.players {
            p.health = 0.0;
            p.kills = 0;
            p.deaths = 0;
            p.brain = p.brain.is_some().then(Brain::default);
        }
        for i in 0..self.players.len() {
            self.spawn(i);
        }
    }

    fn random_look(&mut self) -> Look {
        let mut look = [255; 14];
        look[1..5].copy_from_slice(&self.rng.next_u32().to_le_bytes());
        look
    }

    fn place_actors(&mut self) {
        for (actor, pos) in self.map.actors.clone() {
            let look = self.random_look();
            self.add(String::new(), look, Some(Brain::default()));
            let p = self.players.last_mut().expect("one was just added");
            p.actor = Some(actor);
            p.pos = pos;
            if actor != Actor::Fighter {
                p.weapon = Weapon::Knife;
            }
        }
    }

    /// Opens gates and keeps track of how far the player has come.
    fn direct(&mut self) {
        for i in 0..self.map.gates.len() {
            // A gate opens when nobody is left alive in the room before it.
            let west = i
                .checked_sub(1)
                .map_or(0, |before| self.map.gates[before].x);
            let east = self.map.gates[i].x;
            let occupied = self.players.iter().any(|p| {
                let x = crate::map::tile_of(p.pos).x;
                p.actor.is_some() && p.alive() && x > west && x < east
            });
            if occupied {
                break;
            }
            if !self.map.gate_open(i) {
                self.map.open_gate(i);
            }
        }

        let Some(progress) = &mut self.tutorial else {
            return;
        };
        for p in self
            .players
            .iter_mut()
            .filter(|p| p.actor.is_none() && p.alive())
        {
            for gate in &self.map.gates {
                let beyond = crate::map::tile_center(*gate + glam::IVec2::X);
                if p.pos.x > beyond.x && beyond.x > progress.checkpoint.x {
                    progress.checkpoint = beyond;
                }
            }
            let last = self.map.gates.last().expect("the tutorial has gates");
            if !progress.finished && crate::map::tile_of(p.pos).x > last.x + 1 {
                progress.finished = true;
                self.events.push(Event::Finished { who: p.id });
            }
            p.keep_supplied();
        }
    }

    /// Puts a player at the spawn point furthest from any living opponent.
    fn spawn(&mut self, i: usize) {
        if let Some(progress) = self.tutorial {
            self.spawn_in_tutorial(i, progress.checkpoint);
            return;
        }
        if let Some(mission) = self.map.mission {
            self.spawn_on_stage(i, mission);
            return;
        }
        let danger = |spawn: &Vec2| {
            self.players
                .iter()
                .filter(|p| p.alive())
                .map(|p| p.pos.distance(*spawn))
                .fold(f32::INFINITY, f32::min)
        };
        let offset = self.rng.clone().below(self.map.spawns.len());
        let mut candidates = self.map.spawns.clone();
        candidates.rotate_left(offset);
        let pos = candidates
            .into_iter()
            .max_by(|a, b| danger(a).total_cmp(&danger(b)))
            .expect("every map has spawn points");
        self.rng.next_u32();

        let center = self.map.size.as_vec2() * crate::map::TILE / 2.0;
        let p = &mut self.players[i];
        p.pos = pos;
        p.height = 0.0;
        p.rise = 0.0;
        p.duck = 0.0;
        p.yaw = crate::yaw_towards(center - pos);
        p.input.yaw = p.yaw;
        p.health = MAX_HEALTH;
        p.noise = None;
        p.equip_basics();
        self.events.push(Event::Spawned {
            who: p.id,
            yaw: p.yaw,
        });
    }

    fn spawn_in_tutorial(&mut self, i: usize, pos: Vec2) {
        let first_time = pos == self.map.spawns[0];
        let p = &mut self.players[i];
        let slots = p.slots;
        p.equip_basics();
        if slots[Weapon::Knife.index()].owned {
            p.slots = slots;
        } else {
            p.slots[Weapon::Pistol.index()] = Slot::default();
        }
        let best = Weapon::ALL.into_iter().rfind(|w| p.slots[w.index()].owned);
        p.weapon = best.unwrap_or(Weapon::Knife);
        // The first one is there to be found.
        p.medpacks = u8::from(!first_time);
        p.duck = 0.0;
        p.pos = pos;
        // The way out is behind the player at first, which is the one place
        // that they can see.
        p.yaw = crate::yaw_towards(if first_time { Vec2::NEG_X } else { Vec2::X });
        p.input.yaw = p.yaw;
        p.health = MAX_HEALTH;
        self.events.push(Event::Spawned {
            who: p.id,
            yaw: p.yaw,
        });
    }

    fn think(&mut self, dt: f32) {
        if let Some(mut stage) = self.stage.take() {
            self.think_on_stage(&mut stage, dt);
            self.stage = Some(stage);
            return;
        }
        let visitor = self
            .players
            .iter()
            .find(|p| p.actor.is_none() && p.alive())
            .map(|p| p.pos);
        let everyone: Vec<(PlayerId, Stand)> = self
            .players
            .iter()
            // Characters of the tutorial only care about the player.
            .filter(|p| p.alive() && p.actor.is_none())
            .map(|p| (p.id, p.stand()))
            .collect();
        let there: Vec<bool> = self.pickups.iter().map(|left| *left == 0.0).collect();
        for p in &mut self.players {
            if !p.alive() {
                continue;
            }
            if let Some(actor) = p.actor.filter(|a| *a != Actor::Fighter) {
                p.input = tutorial::act(actor, &self.map, p.pos, p.yaw, visitor, dt);
                continue;
            }
            let stand = p.stand();
            let Some(brain) = &mut p.brain else {
                continue;
            };
            let enemies: Vec<(PlayerId, Stand)> = everyone
                .iter()
                .copied()
                .filter(|(id, _)| *id != p.id)
                .collect();
            let senses = Senses {
                map: &self.map,
                pickups: &there,
                pos: p.pos,
                stand,
                medpacks: p.medpacks,
                busy: p.reload_left.is_some() || p.heal_left.is_some(),
                yaw: p.yaw,
                health: p.health,
                weapon: p.weapon,
                slots: &p.slots,
                enemies: &enemies,
                noise: p.noise.take(),
            };
            let input = brain.think(&senses, &mut self.rng, dt);
            p.clicked = input.fire && !p.input.fire;
            p.reload_pressed = input.reload;
            p.heal_pressed = input.heal;
            p.input = input;
        }
    }

    fn walk(&mut self, i: usize, dt: f32) {
        let p = &mut self.players[i];
        p.yaw = crate::wrap_angle(p.input.yaw);
        let walk = p.input.walk.clamp_length_max(1.0);
        let moving = walk.length() > 0.1;

        // Being able to duck in the air would be a way to dodge.
        let down = p.input.duck && p.height <= self.map.ground(p.pos);
        let change = dt / DUCK_TIME;
        p.duck = (p.duck + if down { change } else { -change }).clamp(0.0, 1.0);
        let creeping = p.duck > 0.5 || p.heal_left.is_some();

        let sprinting =
            p.input.sprint && !creeping && moving && walk.y > 0.0 && !p.winded && p.sprint > 0.0;
        if sprinting {
            p.sprint = (p.sprint - dt / SPRINT_DRAIN).max(0.0);
            p.winded = p.sprint == 0.0;
        } else {
            p.sprint = (p.sprint + dt / SPRINT_REFILL).min(1.0);
            p.winded &= p.sprint < 0.35;
        }
        let speed = WALK_SPEED
            * if sprinting { SPRINT_FACTOR } else { 1.0 }
            * if creeping { CREEP } else { 1.0 }
            * self.map.floor_at(p.pos).speed_factor();
        let step = (right(p.yaw) * walk.x + forward(p.yaw) * walk.y) * speed * dt;
        let (pos, blocked) = self.map.slide(p.pos, step, p.height);
        p.pos = pos;
        p.bump_cooldown = (p.bump_cooldown - dt).max(0.0);
        if moving && blocked > 0.6 {
            if p.bump_cooldown == 0.0 {
                self.events.push(Event::Bump { by: p.id });
            }
            // Only leaving the wall re-arms this, so leaning on it is quiet.
            p.bump_cooldown = 0.4;
        }

        let (id, mut pos, height) = (p.id, p.pos, p.height);
        for other in self.players.iter().filter(|o| o.alive() && o.id != id) {
            let away = pos - other.pos;
            let gap = away.length();
            if gap < PLAYER_RADIUS * 2.0 && gap > 1e-4 {
                pos = self
                    .map
                    .slide(pos, away / gap * (PLAYER_RADIUS * 2.0 - gap), height)
                    .0;
            }
        }
        self.players[i].pos = pos;
        self.jump(i, dt);
    }

    fn jump(&mut self, i: usize, dt: f32) {
        let p = &mut self.players[i];
        let ground = self.map.ground(p.pos);
        let wanted = (p.jump_pressed || p.input.jump) && !p.input.duck && p.duck < 0.5;
        if p.height <= ground && p.rise <= 0.0 && wanted {
            p.rise = JUMP_SPEED;
            self.events.push(Event::Jumped { by: p.id });
        } else if p.height <= ground && p.rise <= 0.0 {
            // Up a crate that was all but cleared.
            p.height = ground;
            return;
        }
        p.height += p.rise * dt - GRAVITY * dt * dt / 2.0;
        p.rise -= GRAVITY * dt;
        if p.height <= ground && p.rise <= 0.0 {
            p.height = ground;
            p.rise = 0.0;
            self.events.push(Event::Landed { by: p.id });
        }
    }

    fn heal(&mut self, i: usize, dt: f32) {
        let p = &mut self.players[i];
        if let Some(left) = p.heal_left {
            p.heal_left = (left > dt).then_some(left - dt);
            if p.heal_left.is_none() {
                p.medpacks -= 1;
                p.health = (p.health + HEALTH_PACK).min(MAX_HEALTH);
                self.events.push(Event::Healed { by: p.id });
            }
        } else if p.heal_pressed && p.medpacks > 0 && p.health < MAX_HEALTH {
            p.heal_left = Some(HEAL_TIME);
            p.reload_left = None;
            self.events.push(Event::Healing { by: p.id });
        }
    }

    fn handle_weapon(&mut self, i: usize, dt: f32) {
        let p = &mut self.players[i];
        p.cooldown = (p.cooldown - dt).max(0.0);
        if p.heal_left.is_some() {
            return;
        }
        if let Some(choice) = p.input.select
            && choice != p.weapon
            && p.slots[choice.index()].owned
        {
            p.weapon = choice;
            p.reload_left = None;
            p.cooldown = p.cooldown.max(0.3);
        }

        let spec = p.weapon.spec();
        if let Some(left) = p.reload_left {
            if left > dt {
                p.reload_left = Some(left - dt);
                return;
            }
            p.reload_left = None;
            let slot = p.slot();
            let moved = (spec.magazine - slot.loaded).min(slot.reserve);
            slot.loaded += moved;
            slot.reserve -= moved;
        }

        let slot = *p.slot();
        let can_reload = slot.loaded < spec.magazine && slot.reserve > 0;
        let triggered = p.clicked || (spec.automatic && p.input.fire);
        let empty = spec.magazine > 0 && slot.loaded == 0;
        if can_reload && (p.reload_pressed || (triggered && empty)) {
            p.reload_left = Some(spec.reload);
            self.events.push(Event::Reload { by: p.id });
        } else if triggered && p.cooldown == 0.0 {
            p.cooldown = spec.interval;
            if empty {
                self.events.push(Event::DryFire { by: p.id });
                return;
            }
            if spec.magazine > 0 {
                p.slot().loaded -= 1;
            }
            self.shoot(i);
        }
    }

    fn shoot(&mut self, i: usize) {
        let shooter = &self.players[i];
        let (by, weapon, from, yaw) = (shooter.id, shooter.weapon, shooter.pos, shooter.yaw);
        let stand = shooter.stand();
        let spec = weapon.spec();
        let spread = spec.spread * (1.0 - (1.0 - DUCKED_SPREAD) * stand.duck);
        let mut damage = vec![0.0; self.players.len()];
        let mut ends = Vec::with_capacity(spec.pellets as usize);
        if weapon == Weapon::Knife {
            let victim = self
                .targets(i)
                .filter(|(_, target)| {
                    let at = &target.pos;
                    at.distance(from) < spec.range
                        && bearing(from, yaw, *at).abs() < KNIFE_ARC / 2.0
                        && self.map.sees(&stand, target)
                })
                .map(|(victim, target)| (victim, target.pos))
                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)));
            if let Some((victim, at)) = victim {
                damage[victim] = spec.damage;
                ends.push(at);
            }
        } else {
            for _ in 0..spec.pellets {
                let dir = forward(yaw + self.rng.signed() * spread);
                let wall = self.map.raycast(from, dir, spec.range);
                let hit = self
                    .targets(i)
                    .filter(|(_, target)| self.map.sees(&stand, target))
                    .filter_map(|(victim, target)| Some((victim, ray_hit(from, dir, target.pos)?)))
                    .filter(|(_, t)| *t < wall)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((victim, _)) = hit {
                    damage[victim] += spec.damage;
                }
                ends.push(from + dir * hit.map_or(wall, |(_, t)| t));
            }
        }
        self.events.push(Event::Shot {
            by,
            weapon,
            from,
            ends,
        });
        for p in &mut self.players {
            if p.id != by && p.pos.distance(from) < spec.loudness {
                p.noise = Some(from);
            }
        }
        for (victim, damage) in damage.into_iter().enumerate() {
            if damage > 0.0 {
                self.hurt(victim, i, damage, weapon);
            }
        }
    }

    /// Indices and places of everyone `i` could hit.
    fn targets(&self, i: usize) -> impl Iterator<Item = (usize, Stand)> {
        self.players
            .iter()
            .enumerate()
            .filter(move |(j, p)| *j != i && p.alive() && self.may_hurt(i, *j))
            .map(|(j, p)| (j, p.stand()))
    }

    fn may_hurt(&self, shooter: usize, victim: usize) -> bool {
        let (shooter, victim) = (&self.players[shooter], &self.players[victim]);
        (self.stage.as_ref()).is_none_or(|stage| stage.may_hurt(shooter, victim))
    }

    fn hurt(&mut self, victim: usize, attacker: usize, damage: f32, weapon: Weapon) {
        let (shooter, target) = (&self.players[attacker], &self.players[victim]);
        let mercy = (self.stage.as_ref()).map_or(1.0, |stage| stage.mercy(shooter, target));
        let (by, from) = (self.players[attacker].id, self.players[attacker].pos);
        let p = &mut self.players[victim];
        let damage = damage * mercy;
        p.health = (p.health - damage).max(0.0);
        // The pack is not used up, but it has to be done over.
        p.heal_left = None;
        let id = p.id;
        self.events.push(Event::Hurt {
            victim: id,
            by,
            damage,
            from,
        });
        if p.health == 0.0 {
            p.deaths += 1;
            p.height = self.map.ground(p.pos);
            p.respawn = RESPAWN_DELAY;
            p.reload_left = None;
            self.players[attacker].kills += 1;
            self.drop_ammunition(victim);
            self.events.push(Event::Killed {
                victim: id,
                by,
                weapon,
            });
        }
    }

    fn drop_ammunition(&mut self, i: usize) {
        let p = &self.players[i];
        let story = self.stage.is_some() || self.tutorial.is_some();
        // The player gets everything back in those when they start over.
        if story && p.actor.is_none() {
            return;
        }
        let rounds = p.slots.map(|slot| match slot.owned {
            true => slot.loaded + slot.reserve,
            false => 0,
        });
        if rounds != [0; 4] {
            self.drops.push(Drop {
                pos: p.pos,
                rounds,
                left: if story { f32::INFINITY } else { DROP_LIFETIME },
            });
        }
    }

    /// Takes whatever fits the player's own guns from the dead.
    fn scavenge(&mut self, i: usize) {
        let p = &mut self.players[i];
        let mut taken = 0;
        for drop in &mut self.drops {
            if p.pos.distance(drop.pos) > PICKUP_REACH {
                continue;
            }
            for weapon in Weapon::ALL {
                let slot = &mut p.slots[weapon.index()];
                let rounds = &mut drop.rounds[weapon.index()];
                if slot.owned {
                    let room = weapon.spec().max_reserve.saturating_sub(slot.reserve);
                    let fits = room.min(*rounds);
                    slot.reserve += fits;
                    *rounds -= fits;
                    taken += fits;
                }
            }
        }
        if taken > 0 {
            self.drops.retain(|drop| drop.rounds != [0; 4]);
            self.events.push(Event::Scavenged {
                by: p.id,
                rounds: taken,
            });
        }
    }

    fn collect(&mut self, i: usize) {
        for (index, pickup) in self.map.pickups.iter().enumerate() {
            let p = &mut self.players[i];
            if self.pickups[index] > 0.0 || p.pos.distance(pickup.pos) > PICKUP_REACH {
                continue;
            }
            let taken = match pickup.kind {
                PickupKind::Health => {
                    let room = p.medpacks < MAX_MEDPACKS;
                    p.medpacks += u8::from(room);
                    room
                }
                PickupKind::Ammo => {
                    let mut any = false;
                    for weapon in Weapon::ALL {
                        any |= top_up(&mut p.slots[weapon.index()], weapon);
                    }
                    any
                }
                PickupKind::Gun(gun) => {
                    let slot = &mut p.slots[gun.index()];
                    if slot.owned {
                        top_up(slot, gun)
                    } else {
                        *slot = Slot {
                            owned: true,
                            loaded: gun.spec().magazine,
                            reserve: gun.spec().magazine,
                        };
                        p.weapon = gun;
                        p.reload_left = None;
                        true
                    }
                }
            };
            if taken {
                self.pickups[index] = PICKUP_DELAY;
                self.events.push(Event::Pickup { by: p.id, index });
            }
        }
    }
}

/// Adds two magazines to an owned weapon. Returns whether any fitted.
fn top_up(slot: &mut Slot, weapon: Weapon) -> bool {
    let spec = weapon.spec();
    if !slot.owned || slot.reserve >= spec.max_reserve {
        return false;
    }
    slot.reserve = (slot.reserve + spec.magazine * 2).min(spec.max_reserve);
    true
}

/// Distance along a ray at which it enters a player standing at `at`.
fn ray_hit(from: Vec2, dir: Vec2, at: Vec2) -> Option<f32> {
    let to = at - from;
    let along = to.dot(dir);
    let miss = (to - dir * along).length_squared();
    let inside = HIT_RADIUS * HIT_RADIUS - miss;
    (along > 0.0 && inside > 0.0).then(|| (along - inside.sqrt()).max(0.0))
}

/// Whether someone at `from` facing `yaw` would hit a player at `at`, if the
/// weapon were perfectly accurate.
pub fn on_target(map: &Map, from: &Stand, yaw: f32, at: &Stand, weapon: Weapon) -> bool {
    let aimed = if weapon == Weapon::Knife {
        bearing(from.pos, yaw, at.pos).abs() < KNIFE_ARC / 2.0
    } else {
        ray_hit(from.pos, forward(yaw), at.pos).is_some()
    };
    aimed && at.pos.distance(from.pos) < weapon.spec().range && map.sees(from, at)
}

/// Where a player's eyes are, in 3D.
pub fn eye(pos: Vec2) -> glam::Vec3 {
    glam::Vec3::new(pos.x, EYE_HEIGHT, pos.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::tile_center;
    use glam::IVec2;

    const DT: f32 = 1.0 / 60.0;

    fn world(fill_to: usize) -> World {
        World::new(Config {
            fill_to,
            match_seconds: 300.0,
            first_map: 0,
            seed: 7,
        })
    }

    /// Two humans on the open top row of the warehouse, five tiles apart, the
    /// first one facing the second.
    fn duel() -> (World, PlayerId, PlayerId) {
        let mut w = world(0);
        let (a, b) = (w.join("a", [1; 14]), w.join("b", [2; 14]));
        w.players[0].pos = tile_center(IVec2::new(1, 1));
        w.players[1].pos = tile_center(IVec2::new(5, 1));
        w.set_input(
            a,
            Input {
                yaw: crate::yaw_towards(Vec2::X),
                ..Input::default()
            },
        );
        w.step(DT);
        w.take_events();
        (w, a, b)
    }

    fn fire(yaw: f32) -> Input {
        Input {
            yaw,
            fire: true,
            ..Input::default()
        }
    }

    /// Steps the world while a client keeps sending the same input.
    fn hold(w: &mut World, id: PlayerId, input: Input, seconds: f32) {
        for _ in 0..(seconds / DT).ceil() as usize {
            w.set_input(id, input);
            w.step(DT);
        }
    }

    fn run(w: &mut World, seconds: f32) {
        for _ in 0..(seconds / DT).ceil() as usize {
            w.step(DT);
        }
    }

    #[test]
    fn a_shot_hurts_whoever_is_in_front() {
        let (mut w, a, b) = duel();
        w.set_input(a, fire(crate::yaw_towards(Vec2::X)));
        w.step(DT);
        assert_eq!(
            w.players[1].health,
            MAX_HEALTH - Weapon::Pistol.spec().damage
        );
        assert!(
            w.take_events()
                .iter()
                .any(|e| matches!(e, Event::Hurt { victim, by, .. } if *victim == b && *by == a))
        );
    }

    #[test]
    fn a_shot_the_other_way_hurts_nobody() {
        let (mut w, a, _) = duel();
        w.set_input(a, fire(crate::yaw_towards(Vec2::Y)));
        w.step(DT);
        assert_eq!(w.players[1].health, MAX_HEALTH);
    }

    #[test]
    fn holding_the_trigger_of_a_pistol_fires_once() {
        let (mut w, a, _) = duel();
        for _ in 0..60 {
            w.set_input(a, fire(0.0));
            w.step(DT);
        }
        assert_eq!(w.players[0].slots[Weapon::Pistol.index()].loaded, 11);
    }

    #[test]
    fn a_click_between_two_steps_is_not_lost() {
        let (mut w, a, _) = duel();
        w.set_input(a, fire(0.0));
        w.set_input(a, Input::default());
        w.step(DT);
        assert_eq!(w.players[0].slots[Weapon::Pistol.index()].loaded, 11);
    }

    #[test]
    fn a_weapon_choice_between_two_steps_is_not_lost() {
        let (mut w, a, _) = duel();
        w.set_input(
            a,
            Input {
                select: Some(Weapon::Knife),
                ..Input::default()
            },
        );
        w.set_input(a, Input::default());
        w.step(DT);
        assert_eq!(w.players[0].weapon, Weapon::Knife);
    }

    #[test]
    fn reloading_moves_rounds_from_the_reserve() {
        let (mut w, a, _) = duel();
        w.set_input(a, fire(0.0));
        w.step(DT);
        w.set_input(
            a,
            Input {
                reload: true,
                ..Input::default()
            },
        );
        w.step(DT);
        w.set_input(a, Input::default());
        run(&mut w, 1.5);
        let slot = w.players[0].slots[Weapon::Pistol.index()];
        assert_eq!((slot.loaded, slot.reserve), (12, 35));
    }

    #[test]
    fn an_empty_gun_clicks() {
        let (mut w, a, _) = duel();
        w.players[0].slots[Weapon::Pistol.index()] = Slot {
            owned: true,
            loaded: 0,
            reserve: 0,
        };
        w.set_input(a, fire(0.0));
        w.step(DT);
        assert!(w.take_events().contains(&Event::DryFire { by: a }));
    }

    #[test]
    fn the_knife_only_reaches_close_targets_in_front() {
        let (mut w, a, _) = duel();
        w.players[0].weapon = Weapon::Knife;
        let east = crate::yaw_towards(Vec2::X);
        w.set_input(a, fire(east));
        w.step(DT);
        assert_eq!(w.players[1].health, MAX_HEALTH);
        w.players[1].pos = w.players[0].pos + Vec2::X;
        hold(&mut w, a, fire(east), 0.6);
        assert!(w.players[1].health < MAX_HEALTH);
    }

    #[test]
    fn being_on_target_depends_on_the_reach_of_the_weapon() {
        let map = Map::load(0);
        let at = |distance: f32| Stand {
            pos: tile_center(IVec2::new(1, 1)) + Vec2::X * distance,
            ..Stand::default()
        };
        let east = crate::yaw_towards(Vec2::X);
        let check = |distance, weapon| on_target(&map, &at(0.0), east, &at(distance), weapon);
        assert!(check(8.0, Weapon::Pistol) && !check(8.0, Weapon::Knife));
        assert!(check(1.2, Weapon::Knife));
        assert!(!check(25.0, Weapon::Shotgun));
    }

    #[test]
    fn dying_scores_and_respawns() {
        let (mut w, a, b) = duel();
        w.players[1].health = 1.0;
        w.set_input(a, fire(crate::yaw_towards(Vec2::X)));
        w.step(DT);
        assert_eq!((w.players[0].kills, w.players[1].deaths), (1, 1));
        assert!(w.snapshot(b, &[]).unwrap().own.respawn.is_some());
        run(&mut w, RESPAWN_DELAY + 0.1);
        assert_eq!(w.players[1].health, MAX_HEALTH);
    }

    #[test]
    fn players_start_out_facing_the_middle_of_the_map() {
        let mut w = world(0);
        let id = w.join("a", [0; 14]);
        w.step(DT);
        let p = &w.players[0];
        let middle = w.map.size.as_vec2() * crate::map::TILE / 2.0;
        assert!(bearing(p.pos, p.yaw, middle).abs() < 1e-3);
        let yaw = p.yaw;
        assert!(w.take_events().iter().any(
            |e| matches!(e, Event::Spawned { who, yaw: told } if *who == id && (told - yaw).abs() < 1e-3)
        ));
    }

    #[test]
    fn a_med_pack_is_carried_until_there_is_no_room() {
        let (mut w, _, _) = duel();
        let index = w
            .map
            .pickups
            .iter()
            .position(|p| p.kind == PickupKind::Health)
            .unwrap();
        w.players[0].pos = w.map.pickups[index].pos;
        w.step(DT);
        assert_eq!(w.players[0].medpacks, MAX_MEDPACKS);
        assert!(w.pickups[index] > 0.0);
        w.pickups[index] = 0.0;
        w.step(DT);
        assert_eq!(w.players[0].medpacks, MAX_MEDPACKS);
        assert_eq!(w.pickups[index], 0.0, "it stays for someone else");
    }

    #[test]
    fn a_med_pack_takes_time_and_both_hands() {
        let (mut w, a, _) = duel();
        let yaw = crate::yaw_towards(Vec2::X);
        let heal = Input {
            yaw,
            heal: true,
            ..Input::default()
        };
        hold(&mut w, a, heal, 0.1);
        assert_eq!(w.players[0].heal_left, None, "nothing to heal");
        w.players[0].health = 20.0;
        w.set_input(a, heal);
        w.step(DT);
        hold(&mut w, a, fire(yaw), HEAL_TIME - 0.2);
        assert_eq!(w.players[0].health, 20.0);
        assert_eq!(w.players[1].health, MAX_HEALTH, "shot while healing");
        hold(&mut w, a, Input { yaw, ..heal }, 0.3);
        assert_eq!(w.players[0].health, 20.0 + HEALTH_PACK);
        assert_eq!(w.players[0].medpacks, 0);
        let events = w.take_events();
        assert!(events.contains(&Event::Healing { by: a }));
        assert!(events.contains(&Event::Healed { by: a }));
    }

    #[test]
    fn being_hit_interrupts_healing_but_keeps_the_pack() {
        let (mut w, a, _) = duel();
        w.players[0].health = 60.0;
        w.set_input(
            a,
            Input {
                heal: true,
                ..Input::default()
            },
        );
        w.step(DT);
        assert!(w.players[0].heal_left.is_some());
        w.hurt(0, 1, 10.0, Weapon::Pistol);
        run(&mut w, HEAL_TIME + 0.5);
        assert_eq!(w.players[0].health, 50.0);
        assert_eq!(w.players[0].medpacks, 1);
    }

    /// Two players with a crate between them, right in front of the second.
    fn behind_a_crate() -> (World, PlayerId, PlayerId) {
        let (mut w, a, b) = duel();
        // `S....c....` is the top row of the warehouse.
        assert_eq!(w.map.tile(IVec2::new(6, 1)), crate::map::Tile::Crate);
        w.players[0].pos = tile_center(IVec2::new(2, 1));
        w.players[1].pos = Vec2::new(14.0 + PLAYER_RADIUS, 3.0);
        (w, a, b)
    }

    #[test]
    fn a_crate_covers_those_who_duck() {
        let (mut w, a, b) = behind_a_crate();
        let east = crate::yaw_towards(Vec2::X);
        let (from, to) = (w.players[0].stand(), w.players[1].stand());
        assert!(on_target(&w.map, &from, east, &to, Weapon::Pistol));
        let duck = Input {
            yaw: -east,
            duck: true,
            ..Input::default()
        };
        hold(&mut w, b, duck, 0.5);
        let to = w.players[1].stand();
        assert_eq!(to.duck, 1.0);
        assert!(!on_target(&w.map, &from, east, &to, Weapon::Pistol));
        assert!(!w.map.sees(&to, &from), "cover works both ways");
        w.set_input(a, fire(east));
        w.set_input(b, duck);
        w.step(DT);
        assert_eq!(w.players[1].health, MAX_HEALTH);
        // Out in the open, ducking hides nobody.
        let open = Stand {
            pos: tile_center(IVec2::new(4, 1)),
            ..to
        };
        assert!(w.map.sees(&from, &open));
    }

    #[test]
    fn ducking_is_slow_and_keeps_the_feet_on_the_floor() {
        let (mut w, a, _) = duel();
        let creep = Input {
            walk: Vec2::Y,
            yaw: crate::yaw_towards(Vec2::X),
            sprint: true,
            jump: true,
            duck: true,
            ..Input::default()
        };
        hold(&mut w, a, creep, 0.5);
        let before = w.players[0].pos;
        hold(&mut w, a, creep, 1.0);
        assert!(w.take_events().is_empty());
        let walked = w.players[0].pos.distance(before);
        assert!((walked - WALK_SPEED * CREEP).abs() < 0.1, "{walked}");
        hold(&mut w, a, Input::default(), 0.5);
        assert_eq!(w.players[0].duck, 0.0);
    }

    #[test]
    fn the_dead_leave_their_ammunition() {
        let (mut w, _, b) = duel();
        let place = w.players[1].pos;
        let pistol = Weapon::Pistol.index();
        w.players[1].slots[pistol] = Slot {
            owned: true,
            loaded: 3,
            reserve: 4,
        };
        w.hurt(1, 0, 500.0, Weapon::Pistol);
        assert_eq!(w.snapshot(b, &[]).unwrap().drops, [place]);
        w.players[0].slots[pistol].reserve = 10;
        w.players[0].pos = place;
        w.step(DT);
        assert_eq!(w.players[0].slots[pistol].reserve, 17);
        assert!(w.drops.is_empty());
    }

    #[test]
    fn only_as_much_ammunition_is_taken_as_can_be_carried() {
        let (mut w, _, _) = duel();
        let pistol = Weapon::Pistol.index();
        w.hurt(1, 0, 500.0, Weapon::Pistol);
        let most = Weapon::Pistol.spec().max_reserve;
        let before = w.drops[0].rounds[pistol];
        w.players[0].slots[pistol].reserve = most - 1;
        w.players[0].pos = w.drops[0].pos;
        w.step(DT);
        assert_eq!(w.players[0].slots[pistol].reserve, most);
        assert_eq!(w.drops[0].rounds[pistol], before - 1);
    }

    #[test]
    fn picking_up_a_gun_equips_it() {
        let (mut w, _, _) = duel();
        let gun = PickupKind::Gun(Weapon::Shotgun);
        w.players[0].pos = w.map.pickups.iter().find(|p| p.kind == gun).unwrap().pos;
        w.step(DT);
        assert_eq!(w.players[0].weapon, Weapon::Shotgun);
        assert_eq!(w.players[0].slots[Weapon::Shotgun.index()].loaded, 6);
    }

    #[test]
    fn walking_into_a_wall_bumps_once_per_visit() {
        let (mut w, a, _) = duel();
        hold(
            &mut w,
            a,
            Input {
                walk: Vec2::Y,
                ..Input::default()
            },
            2.0,
        );
        let bumps = |w: &mut World| {
            w.take_events()
                .iter()
                .filter(|e| matches!(e, Event::Bump { .. }))
                .count()
        };
        assert_eq!(bumps(&mut w), 1);
    }

    #[test]
    fn sprinting_runs_out() {
        let (mut w, a, _) = duel();
        let sprint = Input {
            walk: Vec2::Y,
            sprint: true,
            ..Input::default()
        };
        hold(&mut w, a, sprint, SPRINT_DRAIN + 0.1);
        assert!(w.players[0].winded);
    }

    #[test]
    fn a_silent_client_stops_walking_but_keeps_its_heading() {
        let (mut w, a, _) = duel();
        let yaw = crate::yaw_towards(Vec2::X);
        w.set_input(
            a,
            Input {
                walk: Vec2::Y,
                yaw,
                ..Input::default()
            },
        );
        run(&mut w, INPUT_LIFETIME + 0.1);
        let stopped = w.players[0].pos;
        run(&mut w, 0.5);
        assert_eq!(w.players[0].pos, stopped);
        assert!((w.players[0].yaw - yaw).abs() < 1e-3);
    }

    #[test]
    fn a_jump_goes_up_once_and_comes_back_down() {
        let (mut w, a, _) = duel();
        w.take_events();
        let jump = Input {
            jump: true,
            ..Input::default()
        };
        w.set_input(a, jump);
        // The key is released before the next step, and still counts.
        w.set_input(a, Input::default());
        let mut highest: f32 = 0.0;
        for _ in 0..(1.0 / DT) as usize {
            w.step(DT);
            highest = highest.max(w.players[0].height);
        }
        assert!(highest > 0.95 && highest < 1.15, "{highest}");
        assert_eq!(w.players[0].height, 0.0);
        let events = w.take_events();
        let count = |e: Event| events.iter().filter(|x| **x == e).count();
        assert_eq!(count(Event::Jumped { by: a }), 1);
        assert_eq!(count(Event::Landed { by: a }), 1);
    }

    #[test]
    fn crates_stop_walkers_but_not_jumpers() {
        for first_map in 0..Map::COUNT {
            let map = Map::load(first_map);
            // A crate with floor on both sides.
            let floor = |x, y| map.walkable(glam::IVec2::new(x, y));
            let (x, y) = (0..map.size.y)
                .flat_map(|y| (1..map.size.x - 1).map(move |x| (x, y)))
                .find(|&(x, y)| {
                    map.tile(glam::IVec2::new(x, y)) == crate::map::Tile::Crate
                        && floor(x - 1, y)
                        && floor(x + 1, y)
                })
                .expect("every map has a free-standing crate");
            let center = |x| crate::map::tile_center(glam::IVec2::new(x, y));
            for jump in [false, true] {
                let mut w = World::new(Config {
                    fill_to: 0,
                    match_seconds: 1e6,
                    first_map,
                    seed: 1,
                });
                let id = w.join("a", [0; 14]);
                w.players[0].pos = center(x - 1);
                let mut on_top = false;
                for _ in 0..(2.0 / DT) as usize {
                    let input = Input {
                        walk: Vec2::Y,
                        yaw: crate::yaw_towards(Vec2::X),
                        jump,
                        ..Input::default()
                    };
                    w.set_input(id, input);
                    w.step(DT);
                    let p = &w.players[0];
                    on_top |= p.pos.distance(center(x)) < 0.9;
                    let feet = p.height >= w.map.ground(p.pos) - 1e-4;
                    assert!(feet, "map {first_map}: inside a crate");
                }
                assert_eq!(on_top, jump, "map {first_map}");
                assert_eq!(w.players[0].pos.x > center(x).x + 1.0, jump);
            }
        }
    }

    #[test]
    fn broken_numbers_from_a_client_are_ignored() {
        let (mut w, a, _) = duel();
        w.set_input(
            a,
            Input {
                yaw: f32::NAN,
                ..Input::default()
            },
        );
        w.set_input(
            a,
            Input {
                walk: Vec2::splat(f32::INFINITY),
                ..Input::default()
            },
        );
        w.step(DT);
        assert!(w.players[0].pos.is_finite() && w.players[0].yaw.is_finite());
    }

    #[test]
    fn walking_faster_than_allowed_is_clamped() {
        let (mut w, a, _) = duel();
        let before = w.players[0].pos;
        w.set_input(
            a,
            Input {
                walk: Vec2::new(50.0, 0.0),
                ..Input::default()
            },
        );
        w.step(DT);
        assert!(w.players[0].pos.distance(before) <= WALK_SPEED * DT + 1e-4);
    }

    #[test]
    fn bots_make_room_for_humans_and_come_back() {
        let mut w = world(4);
        assert_eq!(w.players.len(), 4);
        let ids: Vec<_> = (0..5).map(|i| w.join("human", [i; 14])).collect();
        assert_eq!(w.players.len(), 5);
        assert!(w.players.iter().all(|p| p.brain.is_none()));
        for id in ids {
            w.leave(id);
        }
        assert_eq!(w.players.iter().filter(|p| p.brain.is_some()).count(), 4);
    }

    #[test]
    fn matches_end_and_move_to_the_next_map() {
        let mut w = World::new(Config {
            fill_to: 3,
            match_seconds: 1.0,
            first_map: Map::COUNT - 1,
            seed: 1,
        });
        let id = w.join("a", [0; 14]);
        run(&mut w, 1.1);
        assert!(w.snapshot(id, &[]).unwrap().intermission);
        run(&mut w, INTERMISSION);
        assert_eq!((w.map_index(), w.match_number()), (0, 1));
        assert!(w.players.iter().all(|p| p.alive() && p.kills == 0));
    }

    #[test]
    fn bots_find_and_kill_each_other_on_every_map() {
        for first_map in 0..Map::COUNT {
            let mut w = World::new(Config {
                fill_to: 6,
                match_seconds: 1e6,
                first_map,
                seed: 3,
            });
            run(&mut w, 120.0);
            let kills: u32 = w.players.iter().map(|p| p.kills as u32).sum();
            assert!(
                kills >= 5,
                "map {first_map}: only {kills} kills in two minutes"
            );
            for p in &w.players {
                assert!(w.map.walkable(crate::map::tile_of(p.pos)));
            }
        }
    }
}
