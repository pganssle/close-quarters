//! Carries out a mission of the campaign: watches for its beats, tells the
//! cast what to do, and goes back after a failure.

use super::{Drop, Player, RESPAWN_DELAY, World};
use crate::{
    Event, Input, MAX_HEALTH, Map, PlayerId, Stand, Weapon, bearing,
    bot::{Brain, Senses},
    campaign::{Area, At, Do, Goal, Mission, Order, Part, Side, When, reading_time},
    forward,
    map::{Actor, tile_center, tile_of},
    protocol::Scene,
    right, wrap_angle, yaw_towards,
};
use glam::{IVec2, Vec2};
use std::collections::{HashSet, VecDeque};

/// The name on the medic's screen, whoever is at the controls.
const PATIENT: &str = "Ren Vale";
/// How fast people turn while they walk somewhere, in radians per second.
const TURN_RATE: f32 = 5.0;
/// Seconds between a warning and the shot, and from one warning to the next.
const WARNING: f32 = 1.3;
const WARN_AGAIN: f32 = 4.4;
/// How far beside Vale those shots go.
const WIDE: f32 = 1.0;
/// Seconds from the bell until the presses start, how long they run, and how
/// long they rest before the next bell.
const BELL: f32 = 2.0;
const PRESSING: f32 = 11.0;
const PRESS_REST: f32 = 13.0;
const PRESS_STROKE: f32 = 1.1;
/// Metres per second, and metres between the sounds of its engine.
const TRUCK_SPEED: f32 = 2.2;
const TRUCK_NOISE: f32 = 2.4;
/// How much of the damage of the player's stray shots friends take.
const FRIENDLY_FIRE: f32 = 0.35;
/// How long Vale walks after having been released, in seconds.
const OWN_STEPS: f32 = 1.8;
/// Metres someone walks between the sounds they make while they do.
const NOISE_INTERVAL: f32 = 2.6;

#[derive(Clone)]
pub(super) struct Stage {
    pub mission: &'static Mission,
    script: Script,
    /// The beginning, which is where dying leads back to.
    start: Option<Box<Saved>>,
    /// The last checkpoint, for other failures.
    saved: Option<Box<Saved>>,
    /// Whether a checkpoint has just been reached.
    reached: bool,
    /// Conversation that has been heard.
    told: HashSet<&'static str>,
    /// Why the link is down, and seconds until it is back.
    failed: Option<(&'static str, f32)>,
}

/// Everything that a checkpoint brings back.
#[derive(Clone)]
struct Saved {
    script: Script,
    players: Vec<Player>,
    pickups: Vec<f32>,
    drops: Vec<Drop>,
    map: Map,
}

#[derive(Clone)]
struct Script {
    clock: f32,
    /// When each beat happened.
    beats: Vec<Option<f32>>,
    cast: Vec<Role>,
    objective: &'static str,
    goal: Goal,
    radio: bool,
    /// A sound, where it is, seconds from one to the next and until the next.
    ringing: Option<(&'static str, At, f32, f32)>,
    /// How far the truck has come, in metres, once it drives.
    driven: Option<f32>,
    control: Option<(&'static str, Area)>,
    /// Whether the player has just used that.
    pressed: bool,
    lowered: bool,
    /// Seconds since Vale was released, and where they are going.
    released: Option<(f32, Vec2)>,
    lines: VecDeque<Line>,
    /// Seconds left of the current line.
    speaking: f32,
}

#[derive(Clone, Copy)]
struct Line {
    speaker: &'static str,
    text: &'static str,
    /// Said again after a failure.
    needed: bool,
}

/// What someone in the cast is up to.
#[derive(Clone, Copy)]
struct Role {
    /// Once they have entered.
    id: Option<PlayerId>,
    side: Side,
    order: Order,
    /// Index into the route they are walking.
    leg: usize,
    /// Seconds since they last warned Vale.
    since_warning: f32,
    /// Which side of Vale they shoot at, and where that was.
    aim: (f32, Vec2),
    walked: f32,
}

impl Stage {
    pub fn new(mission: &'static Mission) -> Self {
        let role = |part: &Part| Role {
            id: None,
            side: part.side,
            order: Order::Wait,
            leg: 0,
            since_warning: 0.0,
            aim: (1.0, Vec2::ZERO),
            walked: 0.0,
        };
        Self {
            mission,
            script: Script {
                clock: 0.0,
                beats: vec![None; mission.beats.len()],
                cast: mission.cast.iter().map(role).collect(),
                objective: "",
                goal: Goal::Nowhere,
                radio: true,
                ringing: None,
                driven: None,
                control: None,
                pressed: false,
                lowered: false,
                released: None,
                lines: VecDeque::new(),
                speaking: 0.0,
            },
            start: None,
            saved: None,
            reached: false,
            told: HashSet::new(),
            failed: None,
        }
    }

    pub fn patient_name(&self) -> &'static str {
        PATIENT
    }

    fn side(&self, p: &Player) -> Option<Side> {
        match p.actor {
            Some(Actor::Cast(i)) => Some(self.script.cast[i].side),
            _ => None,
        }
    }

    /// What the trigger does where someone stands, if not shoot.
    fn within_reach(&self, p: &Player) -> Option<&'static str> {
        let (label, area) = self.script.control?;
        inside(area, p.pos).then_some(label)
    }

    /// Seconds since the last bell.
    fn since_bell(&self) -> f32 {
        (self.script.clock - PRESS_REST).rem_euclid(BELL + PRESSING + PRESS_REST)
    }

    fn loud(&self) -> bool {
        let running = BELL..BELL + PRESSING;
        self.mission.presses.is_some()
            && self.script.clock > PRESS_REST
            && running.contains(&self.since_bell())
    }

    /// How much of the damage someone takes from a shot.
    pub fn mercy(&self, shooter: &Player, victim: &Player) -> f32 {
        // The player has to come to the rescue of whoever is attacked.
        let attacks = shooter.actor.is_some_and(|actor| {
            matches!(actor, Actor::Cast(index)
                if matches!(self.script.cast[index].order, Order::Attack(_)))
        });
        let rescue = attacks && self.side(victim) == Some(Side::Friend);
        if self.side(shooter).is_none() && self.side(victim) == Some(Side::Friend) {
            // It is hard to tell who is in the way.
            FRIENDLY_FIRE
        } else if rescue || self.side(shooter).is_none() || self.side(victim) == Some(Side::Hostile)
        {
            // Everyone else is at the mercy of the player.
            1.0
        } else {
            self.mission.mercy
        }
    }

    /// Whether a shot can hurt someone. The cast doesn't hit its own side.
    pub fn may_hurt(&self, shooter: &Player, victim: &Player) -> bool {
        match (self.side(shooter), self.side(victim)) {
            (None, _) => true,
            (Some(Side::Hostile), victim) => victim.is_none() || victim == Some(Side::Friend),
            (Some(_), victim) => victim.is_none(),
        }
    }
}

fn inside(((left, top), (right, bottom)): Area, pos: Vec2) -> bool {
    let at = tile_of(pos);
    (left..=right).contains(&at.x) && (top..=bottom).contains(&at.y)
}

fn center(at: At) -> Vec2 {
    tile_center(IVec2::from(at))
}

/// The point so many metres along a route, or its end.
fn along(route: &[At], mut way: f32) -> Vec2 {
    let mut stops = route.iter().map(|at| center(*at));
    let mut from = stops.next().unwrap_or_default();
    for to in stops {
        let length = from.distance(to);
        if way < length {
            return from.lerp(to, way / length);
        }
        way -= length;
        from = to;
    }
    from
}

/// Walks towards a place, around walls. Slows down for corners.
fn head_for(map: &Map, p: &Player, goal: Vec2, pace: f32, dt: f32) -> Input {
    let next = map.next_step(p.pos, goal).unwrap_or(goal);
    let off = bearing(p.pos, p.yaw, next);
    Input {
        yaw: wrap_angle(p.yaw + off.clamp(-TURN_RATE * dt, TURN_RATE * dt)),
        walk: Vec2::new(0.0, off.cos().max(0.0).powi(4) * pace),
        ..Input::default()
    }
}

fn look_at(map: &Map, p: &Player, target: Option<Vec2>, dt: f32) -> Input {
    let off = target
        .filter(|at| map.can_see(p.pos, *at))
        .map_or(0.0, |at| bearing(p.pos, p.yaw, at));
    Input {
        yaw: wrap_angle(p.yaw + off.clamp(-TURN_RATE * dt, TURN_RATE * dt)),
        ..Input::default()
    }
}

impl World {
    fn patient(&self) -> Option<&Player> {
        self.players.iter().find(|p| p.actor.is_none())
    }

    /// Whether time passes. It stands still until the player is there, and
    /// after a failure, until the link is back.
    pub(super) fn on_stage(&mut self, dt: f32) -> bool {
        let Some(mut stage) = self.stage.take() else {
            return true;
        };
        let mut running = self.patient().is_some();
        if running && stage.saved.is_none() {
            self.save(&mut stage);
            stage.start = stage.saved.clone();
        }
        if let Some((_, left)) = &mut stage.failed {
            *left -= dt;
            if *left > 0.0 {
                running = false;
            } else {
                self.restore(&mut stage);
            }
        }
        self.stage = Some(stage);
        running
    }

    /// Whether someone can't shoot, because their hand is on something else.
    pub(super) fn hands_full(&mut self, i: usize) -> bool {
        let p = &self.players[i];
        let Some(stage) = self.stage.as_mut().filter(|_| p.actor.is_none()) else {
            return false;
        };
        let reaches = stage.within_reach(p).is_some();
        stage.script.pressed |= reaches && p.clicked;
        reaches || stage.script.lowered
    }

    pub(super) fn spawn_on_stage(&mut self, i: usize, mission: &Mission) {
        let p = &mut self.players[i];
        p.equip_basics();
        p.pos = center(mission.start);
        p.yaw = yaw_towards(center(mission.facing) - p.pos);
        p.input.yaw = p.yaw;
        p.health = MAX_HEALTH;
        self.events.push(Event::Spawned {
            who: p.id,
            yaw: p.yaw,
        });
    }

    fn save(&mut self, stage: &mut Stage) {
        let mut players = self.players.clone();
        for p in players.iter_mut().filter(|p| p.actor.is_none()) {
            // Starting over nearly dead would mean starting over for good.
            p.health = MAX_HEALTH;
            p.sprint = 1.0;
            p.winded = false;
        }
        for p in &mut players {
            if let Some(Actor::Cast(index)) = p.actor
                && stage.side(p) == Some(Side::Friend)
                && p.alive()
            {
                p.health = stage.mission.cast[index].health;
            }
        }
        stage.saved = Some(Box::new(Saved {
            script: stage.script.clone(),
            players,
            pickups: self.pickups.clone(),
            drops: self.drops.clone(),
            map: self.map.clone(),
        }));
    }

    fn restore(&mut self, stage: &mut Stage) {
        if self.patient().is_some_and(|p| !p.alive()) {
            stage.saved = stage.start.clone();
            stage.told.clear();
        }
        let Some(saved) = stage.saved.clone() else {
            return;
        };
        stage.failed = None;
        stage.script = saved.script;
        stage.script.speaking = 0.0;
        self.players = saved.players;
        self.pickups = saved.pickups;
        self.drops = saved.drops;
        self.map = saved.map;
        if let Some((who, yaw)) = self.patient().map(|p| (p.id, p.yaw)) {
            self.events.push(Event::Spawned { who, yaw });
        }
    }

    /// Lets the script run its course.
    pub(super) fn direct_stage(&mut self, dt: f32) {
        let Some(mut stage) = self.stage.take() else {
            return;
        };
        stage.script.clock += dt;
        for p in &mut self.players {
            p.keep_supplied();
        }
        self.map.time = stage.script.clock;
        self.rattle(&mut stage, dt);
        self.press(&stage, dt);
        if self.patient().is_some_and(|p| !p.alive()) {
            stage.failed = Some(("", RESPAWN_DELAY));
        }
        for (i, beat) in stage.mission.beats.iter().enumerate() {
            if stage.failed.is_some() {
                break;
            }
            if stage.script.beats[i].is_none()
                && beat.when.iter().all(|when| self.holds(&stage, when))
            {
                stage.script.beats[i] = Some(stage.script.clock);
                for action in beat.then {
                    self.perform(&mut stage, action);
                }
            }
        }
        stage.script.pressed = false;
        // Only now, so that it covers all of what the beat brought about.
        if std::mem::take(&mut stage.reached) && stage.failed.is_none() {
            self.save(&mut stage);
        }
        stage.script.speaking -= dt;
        while stage.script.speaking <= 0.0
            && let Some(line) = stage.script.lines.pop_front()
        {
            if stage.told.insert(line.text) || line.needed {
                stage.script.speaking = reading_time(line.text);
                self.events.push(Event::Said {
                    speaker: line.speaker.to_owned(),
                    text: line.text.to_owned(),
                    seconds: stage.script.speaking,
                });
            }
        }
        self.stage = Some(stage);
    }

    fn member(&self, stage: &Stage, name: &str) -> Option<&Player> {
        let id = stage.script.cast[stage.mission.part(name)].id?;
        self.players.iter().find(|p| p.id == id)
    }

    fn holds(&self, stage: &Stage, when: &When) -> bool {
        let Some(patient) = self.patient() else {
            return false;
        };
        let member = |name| self.member(stage, name);
        match *when {
            When::After(beat, seconds) => stage.script.beats[stage.mission.beat(beat)]
                .is_some_and(|then| stage.script.clock - then >= seconds),
            When::Quiet => stage.script.lines.is_empty() && stage.script.speaking <= 0.0,
            When::In(area) => inside(area, patient.pos),
            When::Near(name, reach) => {
                member(name).is_some_and(|p| p.pos.distance(patient.pos) < reach)
            }
            When::There(name, area) => {
                member(name).is_some_and(|p| p.alive() && inside(area, p.pos))
            }
            When::Truck(area) => stage
                .script
                .driven
                .is_some_and(|way| inside(area, along(stage.mission.truck, way))),
            When::Pressed => stage.script.pressed,
            When::Arrived(name) => {
                let role = stage.script.cast[stage.mission.part(name)];
                role.id.is_some()
                    && matches!(role.order, Order::Go(route, _) if role.leg == route.len())
            }
            When::Hurt(name) => {
                let full = stage.mission.cast[stage.mission.part(name)].health;
                member(name).is_some_and(|p| p.health < full)
            }
            When::Down(name) => member(name).is_some_and(|p| !p.alive()),
            When::Any(options) => options.iter().any(|when| self.holds(stage, when)),
        }
    }

    fn perform(&mut self, stage: &mut Stage, action: &Do) {
        let script = &mut stage.script;
        match *action {
            Do::Say(speaker, text) => script.lines.push_back(Line {
                speaker,
                text,
                needed: false,
            }),
            Do::Call(speaker, text) => call(script, speaker, text),
            Do::Goal(objective, goal) => {
                script.objective = objective;
                script.goal = goal;
            }
            Do::Enter(name, order) => {
                let index = stage.mission.part(name);
                let part = &stage.mission.cast[index];
                let mut look = [255; 14];
                look[1..5].copy_from_slice(&part.look.to_le_bytes());
                let id = self.add(part.name.to_owned(), look, Some(Brain::default()));
                let toward = self.patient().map(|p| p.pos);
                let p = self.players.last_mut().expect("one was just added");
                p.actor = Some(Actor::Cast(index));
                p.pos = center(part.at);
                p.height = self.map.ground(p.pos);
                p.yaw = toward.map_or(0.0, |at| yaw_towards(at - p.pos));
                p.input.yaw = p.yaw;
                p.health = part.health;
                p.slots[part.weapon.index()].owned = true;
                p.slots[part.weapon.index()].loaded = part.weapon.spec().magazine;
                // More than this would make the player rich.
                p.slots[part.weapon.index()].reserve = part.weapon.spec().magazine;
                p.weapon = part.weapon;
                if part.weapon != Weapon::Pistol {
                    // Or they would go for the better gun.
                    p.slots[Weapon::Pistol.index()].owned = false;
                }
                script.cast[index].id = Some(id);
                script.cast[index].order = order;
            }
            Do::Order(name, order) => {
                let role = &mut script.cast[stage.mission.part(name)];
                role.order = order;
                role.leg = 0;
            }
            Do::Side(name, side) => {
                script.cast[stage.mission.part(name)].side = side;
                if side != Side::Hostile
                    && let Some(id) = script.cast[stage.mission.part(name)].id
                    && let Some(p) = self.players.iter_mut().find(|p| p.id == id && p.alive())
                {
                    // The gun goes down.
                    p.weapon = Weapon::Knife;
                    p.brain = Some(Brain::default());
                }
            }
            Do::Drive => script.driven = Some(0.0),
            Do::Control(label, area) => script.control = Some((label, area)),
            Do::NoControl => script.control = None,
            Do::Lower => script.lowered = true,
            Do::Release(at) => {
                script.control = None;
                script.released = Some((0.0, center(at)));
            }
            Do::Open(gates) => self.set_gates(gates, true),
            Do::Shut(gates) => self.set_gates(gates, false),
            Do::ShootOver(name) => self.shoot_over(stage, name),
            Do::Sound(name, at) => self.events.push(Event::Sound {
                name: name.to_owned(),
                at: at.map(center),
            }),
            Do::SoundOf(name, sound) => {
                let at = self.member(stage, name).map(|p| p.pos);
                self.events.push(Event::Sound {
                    name: sound.to_owned(),
                    at,
                });
            }
            Do::Repeat(name, at, seconds) => script.ringing = Some((name, at, seconds, 0.0)),
            Do::Hush => script.ringing = None,
            Do::Radio(on) => {
                script.radio = on;
                // Whatever was still to be said doesn't come through.
                script.lines.clear();
                script.speaking = 0.0;
            }
            Do::Checkpoint => {
                stage.reached = true;
                self.events.push(Event::Checkpoint);
            }
            Do::Fail(reason) => stage.failed = Some((reason, RESPAWN_DELAY)),
            Do::Win => {
                if let Some(who) = self.patient().map(|p| p.id) {
                    self.events.push(Event::Finished { who });
                }
            }
        }
    }

    fn set_gates(&mut self, gates: &[At], open: bool) {
        for at in gates {
            let gate = self.map.gates.iter().position(|g| *g == IVec2::from(*at));
            self.map
                .set_gate(gate.expect("missions list their gates"), open);
        }
    }

    /// Fires at head height, which only hurts a patient who stands there.
    fn shoot_over(&mut self, stage: &Stage, name: &str) {
        let id = stage.script.cast[stage.mission.part(name)].id;
        let shooter = self.players.iter().position(|p| Some(p.id) == id);
        let patient = self.players.iter().position(|p| p.actor.is_none());
        let Some((shooter, victim)) = shooter.zip(patient) else {
            return;
        };
        let (by, target) = (&self.players[shooter], &self.players[victim]);
        let weapon = by.weapon;
        let dir = (target.pos - by.pos).normalize_or(forward(by.yaw));
        let wall = self.map.raycast(by.pos, dir, weapon.spec().range);
        let distance = target.pos.distance(by.pos);
        let hit = target.alive() && target.duck < 0.5 && distance < wall;
        self.events.push(Event::Shot {
            by: by.id,
            weapon,
            from: by.pos,
            ends: vec![by.pos + dir * if hit { distance } else { wall }],
        });
        if hit {
            self.hurt(victim, shooter, weapon.spec().damage, weapon);
        }
    }

    /// Rings the bell and runs the presses.
    fn press(&mut self, stage: &Stage, dt: f32) {
        let Some(at) = stage
            .mission
            .presses
            .filter(|_| stage.script.clock > PRESS_REST)
        else {
            return;
        };
        let now = stage.since_bell();
        let stroke = |time: f32| ((time - BELL) / PRESS_STROKE).floor();
        let name = if now < dt {
            "bell"
        } else if stage.loud() && stroke(now) > stroke(now - dt) {
            "press"
        } else {
            return;
        };
        self.events.push(Event::Sound {
            name: name.to_owned(),
            at: Some(center(at)),
        });
    }

    /// Makes the sounds that go on in the background.
    fn rattle(&mut self, stage: &mut Stage, dt: f32) {
        if let Some((name, at, seconds, left)) = &mut stage.script.ringing {
            *left -= dt;
            if *left <= 0.0 {
                *left += *seconds;
                self.events.push(Event::Sound {
                    name: (*name).to_owned(),
                    at: Some(center(*at)),
                });
            }
        }
        if let Some(way) = &mut stage.script.driven {
            let before = *way;
            *way += TRUCK_SPEED * dt;
            let at = along(stage.mission.truck, *way);
            let moving = at != along(stage.mission.truck, before);
            if moving && (*way / TRUCK_NOISE).floor() > (before / TRUCK_NOISE).floor() {
                self.events.push(Event::Sound {
                    name: "engine".to_owned(),
                    at: Some(at),
                });
            }
        }
        for (part, role) in std::iter::zip(stage.mission.cast, &mut stage.script.cast) {
            let p = self.players.iter().find(|p| Some(p.id) == role.id);
            let Some((noise, p)) = part.noise.zip(p.filter(|p| p.alive())) else {
                continue;
            };
            role.walked += p.input.walk.y * crate::walk::WALK_SPEED * dt;
            if role.walked > NOISE_INTERVAL {
                role.walked = 0.0;
                self.events.push(Event::Sound {
                    name: noise.to_owned(),
                    at: Some(p.pos),
                });
            }
        }
    }

    pub(super) fn think_on_stage(&mut self, stage: &mut Stage, dt: f32) {
        if let Some((since, goal)) = &mut stage.script.released {
            *since += dt;
            // The first thing Vale does is to take a step.
            let still = |p: &Player| Input {
                yaw: p.yaw,
                ..Input::default()
            };
            for p in self.players.iter_mut().filter(|p| p.actor.is_none()) {
                p.input = if *since < OWN_STEPS {
                    head_for(&self.map, p, *goal, 0.35, dt)
                } else {
                    still(p)
                };
            }
        }
        let patient = self.patient().filter(|p| p.alive());
        let patient = patient.map(|p| (p.id, p.pos, p.yaw));
        let mut targets: Vec<(PlayerId, Stand)> = Vec::new();
        targets.extend(
            self.patient()
                .filter(|p| p.alive())
                .map(|p| (p.id, p.stand())),
        );
        for p in self.players.iter().filter(|p| p.alive()) {
            if stage.side(p) == Some(Side::Friend) {
                targets.push((p.id, p.stand()));
            }
        }
        let loud = stage.loud();
        let there: Vec<bool> = self.pickups.iter().map(|left| *left == 0.0).collect();
        let pos_of: Vec<Option<Vec2>> = stage
            .script
            .cast
            .iter()
            .map(|role| Some(self.players.iter().find(|p| Some(p.id) == role.id)?.pos))
            .collect();

        let ids: Vec<_> = stage.script.cast.iter().map(|role| role.id).collect();

        for p in self.players.iter_mut().filter(|p| p.alive()) {
            let Some(Actor::Cast(index)) = p.actor else {
                continue;
            };
            let role = &mut stage.script.cast[index];
            let eyes_on = patient.map(|(_, pos, _)| pos);
            let mut input = match role.order {
                Order::Wait => look_at(&self.map, p, eyes_on, dt),
                Order::Go(route, pace) => {
                    if role.leg < route.len() && p.pos.distance(center(route[role.leg])) < 0.45 {
                        role.leg += 1;
                    }
                    match route.get(role.leg) {
                        Some(at) => head_for(&self.map, p, center(*at), pace, dt),
                        None => look_at(&self.map, p, eyes_on, dt),
                    }
                }
                Order::Follow(leader, gap) => {
                    let leader = pos_of[stage.mission.part(leader)];
                    match leader.filter(|at| at.distance(p.pos) > gap) {
                        Some(at) => head_for(&self.map, p, at, 1.0, dt),
                        None => look_at(&self.map, p, leader, dt),
                    }
                }
                Order::Hunt | Order::Attack(_) | Order::Guard(_) | Order::Storm(_) => {
                    let stand = p.stand();
                    let brain = p.brain.get_or_insert_default();
                    let post = match role.order {
                        Order::Guard(at) => Some(center(at)),
                        Order::Storm(route) => {
                            let there = |at: &At| p.pos.distance(center(*at)) < 0.6;
                            if route.get(role.leg).is_some_and(there) {
                                role.leg += 1;
                            }
                            route.get(role.leg).or(route.last()).map(|at| center(*at))
                        }
                        _ => None,
                    };
                    // Until they are shot at themselves.
                    let prey = match role.order {
                        Order::Attack(name) if p.health >= stage.mission.cast[index].health => {
                            Some(stage.mission.part(name))
                        }
                        _ => None,
                    };
                    let prey_at = prey.and_then(|part| pos_of[part]);
                    let prey = prey.and_then(|part| ids[part]);
                    let targets: Vec<_> = targets
                        .iter()
                        .filter(|(id, _)| prey.is_none_or(|prey| *id == prey))
                        .copied()
                        .collect();
                    if let Some(goal) = post.or(prey_at).or(eyes_on) {
                        brain.seek(goal);
                    }
                    let senses = Senses {
                        map: &self.map,
                        pickups: &there,
                        pos: p.pos,
                        stand,
                        // Only the patient has a medic.
                        medpacks: 0,
                        busy: p.reload_left.is_some(),
                        yaw: p.yaw,
                        health: p.health,
                        weapon: p.weapon,
                        slots: &p.slots,
                        enemies: &targets,
                        noise: p.noise.take().filter(|_| !loud),
                    };
                    let mut input = brain.think(&senses, &mut self.rng, dt);
                    let fighting = brain.has_target();
                    if post.is_some_and(|at| fighting || tile_of(at) == tile_of(p.pos)) {
                        input.walk = Vec2::ZERO;
                        if let Order::Storm(route) = role.order
                            && let Some(at) = route.get(role.leg)
                        {
                            // Keeps going, whichever way the gun points.
                            let goal = center(*at);
                            let next = self.map.next_step(p.pos, goal).unwrap_or(goal);
                            let way = (next - p.pos).normalize_or_zero();
                            let yaw = input.yaw;
                            input.walk = Vec2::new(way.dot(right(yaw)), way.dot(forward(yaw)));
                        }
                        if !fighting {
                            input.yaw = look_at(&self.map, p, eyes_on, dt).yaw;
                        }
                    }
                    input
                }
                Order::Warn => {
                    let mut input = look_at(&self.map, p, eyes_on, dt);
                    let seen = patient.filter(|(_, pos, _)| self.map.can_see(p.pos, *pos));
                    if let Some((_, pos, yaw)) = seen {
                        let before = role.since_warning;
                        role.since_warning += dt;
                        if before == 0.0 {
                            let side = -role.aim.0;
                            role.aim = (side, pos + right(yaw) * side * WIDE);
                            let word = if side > 0.0 { "Right!" } else { "Left!" };
                            call(&mut stage.script, stage.mission.cast[index].name, word);
                        } else if before < WARNING && role.since_warning >= WARNING {
                            input.yaw = yaw_towards(role.aim.1 - p.pos);
                            input.fire = true;
                        } else if role.since_warning > WARN_AGAIN {
                            role.since_warning = 0.0;
                        }
                    }
                    input
                }
            };
            // They have what they came with, and stay on their feet.
            input.select = None;
            input.fire &= p.weapon != Weapon::Knife;
            p.clicked = input.fire && !p.input.fire;
            p.reload_pressed = input.reload;
            p.input = input;
        }
    }

    /// What the medic's screen shows of the mission.
    pub(super) fn scene(&self) -> Option<Scene> {
        let stage = self.stage.as_ref()?;
        let script = &stage.script;
        let on = |side| {
            self.players
                .iter()
                .filter(move |p| p.alive() && stage.side(p) == Some(side))
                .map(|p| p.id)
                .collect()
        };
        Some(Scene {
            objective: script.objective.to_owned(),
            goal: match script.goal {
                Goal::Nowhere => None,
                Goal::At(at) => Some(center(at)),
                Goal::Someone(name) => self.member(stage, name).map(|p| p.pos),
            },
            friends: on(Side::Friend),
            captives: on(Side::Captive),
            radio: script.radio,
            loud: stage.loud(),
            control: self
                .patient()
                .and_then(|p| Some(stage.within_reach(p)?.to_owned())),
            lowered: script.lowered,
            released: script.released.is_some(),
            truck: script.driven.map(|way| along(stage.mission.truck, way)),
            clock: script.clock,
            failure: stage.failed.map_or("", |(reason, _)| reason).to_owned(),
        })
    }

    /// Seconds until the link is back after a failure.
    pub(super) fn stage_restart(&self) -> Option<f32> {
        self.stage.as_ref()?.failed.map(|(_, left)| left.max(0.0))
    }
}

fn call(script: &mut Script, speaker: &'static str, text: &'static str) {
    // An older direction is out of date by now.
    script.lines.retain(|line| !line.needed);
    script.lines.push_front(Line {
        speaker,
        text,
        needed: true,
    });
    // Cuts off whoever is speaking, once their line can have been read.
    script.speaking = script.speaking.min(0.25);
}

impl Player {
    /// Nobody should get stuck because they missed too often. The player only
    /// gets a magazine once every gun is empty.
    pub(super) fn keep_supplied(&mut self) {
        let any = |slot: &super::Slot| slot.owned && slot.loaded + slot.reserve > 0;
        if self.actor.is_none() && self.slots.iter().any(any) {
            return;
        }
        for weapon in Weapon::ALL {
            let slot = &mut self.slots[weapon.index()];
            if slot.owned && slot.reserve == 0 {
                slot.reserve = weapon.spec().magazine;
            }
        }
    }
}
