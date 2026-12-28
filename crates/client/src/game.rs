//! Keeps the client's copy of the match and turns it into feelings, sounds
//! and HUD updates.

use crate::{
    air::Trace,
    shell::{self, object},
};
use bevy::prelude::*;
use face::{Look, Mood, RANDOM, Situation, Stimulus, Threat};
use sim::predict::Predictor;
use sim::{
    ClientMsg, Event, Input, Map, PlayerId, PlayerView, ServerMsg, Snapshot, Stand, Weapon,
    bearing,
    map::{Floor, PickupKind, TILE, Tile, tile_center},
    protocol::{self, Scene},
};
use wasm_bindgen::JsValue;

const SEND_INTERVAL: f32 = 1.0 / 60.0;
const HUD_INTERVAL: f32 = 0.05;
/// How far away dropped ammunition is noticed, in metres.
const DROP_SIGHT: f32 = 14.0;
/// Metres walked per footstep.
const STRIDE: f32 = 1.5;
const EARSHOT: f32 = 32.0;
/// Seconds until an enemy fades from the radar.
const RADAR_MEMORY: f32 = 2.0;
/// Seconds between the sounds of a gate that waits for the player.
const HUM_INTERVAL: f32 = 2.2;

#[derive(Resource)]
pub struct Game {
    pub me: PlayerId,
    pub map: Map,
    /// Goes up whenever `map` is replaced.
    pub map_version: u32,
    pub snapshot: Option<Snapshot>,
    /// The player's heading. Unlike everything else it is decided here, so
    /// that turning the mouse turns the view without a round trip.
    pub yaw: f32,
    /// Smoothed position of the avatar.
    pub pos: Vec2,
    /// Of the avatar above where it is when standing on the floor. Negative
    /// when it ducks.
    pub height: f32,
    /// Upward speed, smoothed.
    pub rise: f32,
    /// How much the ground trembles, 0..1.
    pub shake: f32,
    /// Shots that have not been drawn yet.
    pub traces: Vec<Trace>,
    pub speed: f32,
    pub mood: Mood,
    /// Brightness of the avatar's own muzzle flash, fading from 1.
    pub flash: f32,
    /// Someone else's shot nearby: where, and how bright it still is.
    pub far_flash: (Vec2, f32),
    /// Presses not sent yet.
    pending: Input,
    /// What the host was last told, and the number of that message.
    told: Input,
    told_number: u32,
    /// The match that the host is running, once it has said so.
    match_number: Option<u32>,
    predictor: Predictor,
    /// Seconds per frame, smoothed.
    frame_time: f32,
    since_send: f32,
    since_hud: f32,
    /// Distance each player has walked since their last footstep.
    strides: Vec<(PlayerId, Vec2, f32)>,
    /// The friend who was hit last, and how many seconds ago.
    ally_hit: Option<(PlayerId, f32)>,
    /// Where enemies were last noticed, and how many seconds ago.
    spotted: Vec<(PlayerId, Vec2, f32)>,
    /// In the tutorial, until the player first does something.
    asleep: bool,
    /// How far the player has turned the mouse while asleep.
    stirred: f32,
    since_hum: f32,
    /// Seconds the avatar goes on talking.
    talking: f32,
}

impl Default for Game {
    fn default() -> Self {
        let map = Map::load(0);
        Self {
            me: 0,
            pos: map.spawns[0],
            height: 0.0,
            rise: 0.0,
            shake: 0.0,
            traces: Vec::new(),
            yaw: sim::yaw_towards(map.spawns[0] - map.size.as_vec2()),
            map,
            map_version: 1,
            snapshot: None,
            speed: 0.0,
            mood: Mood::default(),
            flash: 0.0,
            far_flash: (Vec2::ZERO, 0.0),
            pending: Input::default(),
            told: Input::default(),
            told_number: 0,
            match_number: None,
            predictor: Predictor::default(),
            frame_time: 1.0 / 60.0,
            since_send: 0.0,
            since_hud: 0.0,
            strides: Vec::new(),
            ally_hit: None,
            spotted: Vec::new(),
            asleep: false,
            stirred: 0.0,
            since_hum: 0.0,
            talking: 0.0,
        }
    }
}

impl Game {
    pub fn own_view(&self) -> Option<&PlayerView> {
        self.snapshot
            .as_ref()?
            .players
            .iter()
            .find(|p| p.id == self.me)
    }

    pub fn opponents(&self) -> impl Iterator<Item = &PlayerView> {
        let players = self.snapshot.as_ref().map_or(&[][..], |s| &s.players);
        players.iter().filter(|p| p.id != self.me)
    }

    fn bearing(&self, at: Vec2) -> f32 {
        if at.distance(self.pos) < 0.05 {
            0.0
        } else {
            bearing(self.pos, self.yaw, at)
        }
    }

    /// Where the avatar is, as shown.
    fn stand(&self) -> Stand {
        Stand {
            pos: self.pos,
            ..self.own_view().map(PlayerView::stand).unwrap_or_default()
        }
    }

    fn sees(&self, other: &PlayerView) -> bool {
        self.bearing(other.pos).abs() < face::PERIPHERY
            && self.map.sees(&self.stand(), &other.stand())
    }

    fn spot(&mut self, id: PlayerId, at: Vec2) {
        self.spotted.retain(|(known, ..)| *known != id);
        self.spotted.push((id, at, 0.0));
    }

    /// The enemy the avatar's eyes are on.
    fn threat(&self) -> Option<Threat> {
        let weapon = self.own_view()?.weapon;
        let seen = |p: &&PlayerView| p.alive() && self.sees(p) && !self.is_friend(p.id);
        // Prefer whoever is closest to the line of fire: that is who the
        // player is trying to aim at. Distance decides between equals.
        let urgency = |p: &PlayerView| self.bearing(p.pos).abs() + p.pos.distance(self.pos) * 0.04;
        self.opponents()
            .filter(seen)
            .min_by(|a, b| urgency(a).total_cmp(&urgency(b)))
            .map(|p| Threat {
                bearing: self.bearing(p.pos),
                distance: p.pos.distance(self.pos),
                // Nobody would give the sign to shoot a friend.
                on_target: !self.is_captive(p.id)
                    && self.control().is_none()
                    && sim::world::on_target(
                        &self.map,
                        &self.stand(),
                        self.yaw,
                        &p.stand(),
                        weapon,
                    ),
            })
    }

    fn in_tutorial(&self) -> bool {
        !self.map.gates.is_empty() && self.map.mission.is_none()
    }

    /// How the mission stands, in the campaign.
    pub fn scene(&self) -> Option<&Scene> {
        self.snapshot.as_ref()?.scene.as_ref()
    }

    /// What the trigger does instead of shooting.
    fn control(&self) -> Option<&str> {
        self.scene()?.control.as_deref()
    }

    /// Whether Vale no longer needs the player.
    /// Whether the avatar goes where the player says. If not, only the host
    /// knows where it is.
    fn in_step(&self) -> bool {
        let Some((snapshot, own)) = self.snapshot.as_ref().zip(self.own_view()) else {
            return false;
        };
        own.alive()
            && !snapshot.intermission
            && snapshot.own.respawn.is_none()
            && !self.asleep
            && !self.released()
    }

    /// Learns from the host where the avatar really is.
    fn compare_notes(&mut self) {
        if !self.in_step() {
            return self.predictor.stop();
        }
        let Some((snapshot, own)) = self.snapshot.as_ref().zip(self.own_view()) else {
            return;
        };
        let truth = own.body(&snapshot.own);
        self.predictor
            .check(&self.map, truth, &snapshot.own, self.pos);
    }

    /// Moves the avatar the way the host will, without waiting for it.
    fn predict(&mut self, dt: f32) {
        if !self.in_step() {
            self.predictor.stop();
        }
        let snapshot = self.snapshot.as_ref();
        let slow = snapshot.is_some_and(|s| s.own.healing.is_some());
        let others: Vec<Vec2> = self
            .opponents()
            .filter(|p| p.alive())
            .map(|p| p.pos)
            .collect();
        self.predictor
            .advance(&self.map, &self.told, slow, &others, dt);
    }

    pub fn released(&self) -> bool {
        self.scene().is_some_and(|scene| scene.released)
    }

    fn is_friend(&self, id: PlayerId) -> bool {
        self.scene().is_some_and(|s| s.friends.contains(&id))
    }

    fn is_ally(&self, id: PlayerId) -> bool {
        self.is_friend(id) || self.is_captive(id)
    }

    fn is_captive(&self, id: PlayerId) -> bool {
        self.scene().is_some_and(|s| s.captives.contains(&id))
    }

    /// The gate that is waiting for the player to go through it, or the place
    /// that a mission wants them to get to.
    pub fn beacon(&self) -> Option<Vec2> {
        if let Some(scene) = self.scene() {
            let on_someone = |goal: &Vec2| self.opponents().any(|p| p.pos == *goal);
            return scene.goal.filter(|goal| !on_someone(goal));
        }
        let open = (0..self.map.gates.len()).rfind(|i| self.map.gate_open(*i))?;
        let gate = tile_center(self.map.gates[open]);
        (self.snapshot.is_some() && self.pos.x < gate.x + 0.5).then_some(gate)
    }

    /// Where the avatar would like to go. The tutorial has no other way of
    /// telling the player.
    fn interest(&self) -> Option<Vec2> {
        if let Some(scene) = self.scene() {
            let goal = scene.goal?;
            let next = self.map.next_step(self.pos, goal);
            return next
                .filter(|_| !self.map.can_see(self.pos, goal))
                .or(Some(goal));
        }
        if !self.in_tutorial() {
            return None;
        }
        let goal = self.beacon().map(|gate| gate + Vec2::X * TILE);
        let goal = goal.or_else(|| {
            self.opponents()
                .filter(|p| p.alive())
                .filter(|p| self.map.next_step(self.pos, p.pos).is_some())
                .map(|p| p.pos)
                .min_by(|a, b| a.distance(self.pos).total_cmp(&b.distance(self.pos)))
        })?;
        if self.map.can_see(self.pos, goal) {
            return Some(goal);
        }
        self.map.next_step(self.pos, goal)
    }

    /// Whether this is the character with the player's own face.
    fn is_double(&self, id: PlayerId) -> bool {
        let look = |id| {
            let players = self.snapshot.as_ref().map_or(&[][..], |s| &s.players);
            players.iter().find(|p| p.id == id).map(|p| p.look)
        };
        self.in_tutorial() && id != self.me && look(id) == look(self.me)
    }

    /// Tells the radar what the map looks like.
    fn show_map(&self) {
        let tiles: Vec<u8> = (0..self.map.size.y)
            .flat_map(|z| (0..self.map.size.x).map(move |x| IVec2::new(x, z)))
            .map(|at| match self.map.tile(at) {
                Tile::Floor(_) => 0,
                Tile::Wall => 1,
                Tile::Crate => 2,
            })
            .collect();
        shell::radar_map(self.map.size.x, &tiles);
    }

    /// Catches up with the gates the host has opened or shut.
    fn move_gates(&mut self, open: &[bool], quietly: bool) {
        for (i, open) in open.iter().enumerate() {
            if i >= self.map.gates.len() || self.map.gate_open(i) == *open {
                continue;
            }
            self.map.set_gate(i, *open);
            self.map_version += 1;
            self.show_map();
            if !quietly {
                let at = tile_center(self.map.gates[i]);
                let name = if self.in_tutorial() {
                    "gate"
                } else {
                    "shutter"
                };
                self.sound_at(name, at, 1.0);
                self.mood.react(Stimulus::Noise {
                    bearing: self.bearing(at),
                    loudness: 0.5,
                });
            }
        }
    }

    pub fn situation(&self) -> Situation {
        let Some((own, snapshot)) = self.own_view().zip(self.snapshot.as_ref()) else {
            // Behind the menu, the avatar just waits.
            return Situation {
                alive: true,
                health: 1.0,
                breath: 1.0,
                ..default()
            };
        };
        Situation {
            alive: own.alive(),
            health: own.health / sim::MAX_HEALTH,
            breath: snapshot.own.sprint,
            speed: self.speed / 3.6,
            reloading: snapshot.own.reloading.is_some(),
            ducking: own.duck > 0.5,
            healing: own.healing,
            asleep: self.asleep,
            speaking: self.talking > 0.0,
            threat: self.threat(),
            interest: self.interest().map(|at| self.bearing(at)),
        }
    }

    fn sound_at(&self, name: &str, at: Vec2, volume: f32) {
        if let Some((left, ahead)) = self.earshot(at) {
            shell::sound(name, left, ahead, volume);
        }
    }

    /// Metres to the left and ahead of something that is close enough to hear.
    fn earshot(&self, at: Vec2) -> Option<(f32, f32)> {
        let offset = at - self.pos;
        // At the end there is nothing left to listen for.
        (offset.length() < EARSHOT && !self.released()).then(|| {
            let left = -offset.dot(sim::right(self.yaw));
            (left, offset.dot(sim::forward(self.yaw)))
        })
    }

    fn name_of(&self, id: PlayerId) -> &str {
        let players = self.snapshot.as_ref().map_or(&[][..], |s| &s.players);
        players
            .iter()
            .find(|p| p.id == id)
            .map_or("someone", |p| &p.name)
    }

    fn position_of(&self, id: PlayerId) -> Option<Vec2> {
        self.snapshot
            .as_ref()?
            .players
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.pos)
    }

    fn height_of(&self, id: PlayerId) -> f32 {
        let players = self.snapshot.as_ref().map_or(&[][..], |s| &s.players);
        players
            .iter()
            .find(|p| p.id == id)
            .map_or(0.0, |p| p.height - p.duck * sim::DUCK_DEPTH)
    }

    /// The city is under fire. `way` is an angle around the avatar.
    pub fn distant_blast(&mut self, way: f32, strength: f32) {
        self.shake = self.shake.max(strength * 0.6);
        if !self.released() {
            shell::sound("distant", way.sin() * 9.0, way.cos() * 9.0, strength);
        }
    }

    fn handle(&mut self, event: &Event) {
        let me = self.me;
        match *event {
            Event::Shot {
                by,
                weapon,
                from,
                ref ends,
            } => {
                let name = match weapon {
                    Weapon::Knife => "swing",
                    Weapon::Pistol => "pistol",
                    Weapon::Shotgun => "shotgun",
                    Weapon::Rifle => "rifle",
                };
                self.sound_at(name, from, 1.0);
                let gun = weapon != Weapon::Knife;
                if gun {
                    let height = self.height_of(by);
                    let trace = |to: &Vec2| Trace {
                        from,
                        to: *to,
                        height,
                    };
                    self.traces.extend(ends.iter().map(trace));
                }
                if by == me {
                    let kick = match weapon {
                        Weapon::Knife => 0.15,
                        Weapon::Pistol => 0.4,
                        Weapon::Shotgun => 1.0,
                        Weapon::Rifle => 0.25,
                    };
                    self.mood.react(Stimulus::Fired(kick));
                    if gun {
                        self.flash = 0.6 + kick * 0.4;
                    }
                    if let Some(end) = ends.first().filter(|_| gun) {
                        self.sound_at("impact", *end, 0.5);
                    }
                } else if gun {
                    if !self.is_ally(by) {
                        self.spot(by, from);
                    }
                    let distance = from.distance(self.pos);
                    self.far_flash = (from, 1.0);
                    let loudness = (1.0 - distance / EARSHOT).clamp(0.0, 1.0);
                    // A bullet that passes close by is as startling as a bang.
                    let near = ends
                        .iter()
                        .any(|end| segment_distance(self.pos, from, *end) < 1.2);
                    if near {
                        shell::sound("whizz", 0.0, 0.3, 0.8);
                    }
                    if loudness > 0.25 || near {
                        self.mood.react(Stimulus::Noise {
                            bearing: self.bearing(from),
                            loudness: if near { 1.0 } else { loudness * 0.6 },
                        });
                    }
                }
            }
            Event::DryFire { by } => {
                self.sound_from(by, "click");
                if by == me {
                    self.mood.react(Stimulus::DryFire);
                }
            }
            Event::Reload { by } => self.sound_from(by, "reload"),
            Event::Hurt {
                victim,
                by,
                damage,
                from,
            } => {
                if victim == me {
                    self.voice_from(me, "hurt");
                    self.mood.react(Stimulus::Hurt {
                        bearing: self.bearing(from),
                        damage: damage / sim::MAX_HEALTH,
                    });
                } else {
                    self.voice_from(victim, "yelp");
                    if self.is_ally(victim) {
                        self.ally_hit = Some((victim, 0.0));
                    }
                    if by == me && self.is_double(victim) {
                        self.voice_from(me, "hurt");
                        self.mood.react(Stimulus::Hurt {
                            bearing: self.bearing(from),
                            damage: damage / sim::MAX_HEALTH,
                        });
                    } else if by == me {
                        self.mood.react(Stimulus::Hit);
                    }
                }
            }
            Event::Killed { victim, by, weapon } => {
                let wordless = self.in_tutorial() || self.map.mission.is_some();
                if !wordless {
                    shell::feed(
                        self.name_of(by),
                        weapon.spec().name,
                        self.name_of(victim),
                        victim == me || by == me,
                    );
                }
                self.voice_from(victim, "fall");
                if victim == me {
                    self.mood.react(Stimulus::Died);
                    if !wordless {
                        shell::announce(&format!("{} got you", self.name_of(by)));
                    }
                } else if by == me && !self.is_double(victim) && self.map.mission.is_none() {
                    // In the campaign, these are people from down the hall.
                    self.mood.react(Stimulus::Kill);
                    self.voice_from(me, "chuckle");
                }
            }
            Event::Pickup { by, index } => {
                self.sound_from(by, "pickup");
                if by == me {
                    self.mood.react(Stimulus::Pickup);
                    if self.in_tutorial() {
                        return;
                    }
                    let kind = self.map.pickups.get(index).map(|p| p.kind);
                    shell::announce(match kind {
                        Some(PickupKind::Health) => "Med pack",
                        Some(PickupKind::Ammo) => "Ammunition",
                        Some(PickupKind::Gun(gun)) => gun.spec().name,
                        None => "",
                    });
                }
            }
            Event::Scavenged { by, rounds } => {
                self.sound_from(by, "pickup");
                if by == me {
                    self.mood.react(Stimulus::Pickup);
                    if !self.in_tutorial() {
                        shell::announce(&format!("+{rounds} rounds"));
                    }
                }
            }
            Event::Bump { by } => {
                self.voice_from(by, "bump");
                if by == me {
                    self.mood.react(Stimulus::Bump);
                }
            }
            Event::Jumped { by } => {
                self.voice_from(by, "jump");
                if by == me {
                    self.mood.react(Stimulus::Jumped);
                }
            }
            Event::Landed { by } => {
                self.sound_from(by, "land");
                if by == me {
                    self.mood.react(Stimulus::Landed);
                }
            }
            Event::Healing { by } => {
                self.sound_from(by, "inject");
                if by == me {
                    self.mood.react(Stimulus::Jabbed);
                }
            }
            Event::Healed { by } => {
                if by == me {
                    self.mood.react(Stimulus::Healed);
                    shell::sound("sigh", 0.0, 0.0, 1.0);
                }
            }
            Event::Said {
                ref speaker,
                ref text,
                seconds,
            } => {
                shell::say(speaker, text, seconds);
                self.speak(speaker, text);
                // The rest of the time is for reading.
                self.talking = if self.name_of(me).ends_with(speaker.as_str()) {
                    seconds * 0.7
                } else {
                    0.0
                };
            }
            Event::Sound { ref name, at } => match at {
                Some(at) => self.sound_at(name, at, 1.0),
                None => shell::sound(name, 0.0, 0.0, 1.0),
            },
            Event::Checkpoint => shell::checkpoint(),
            Event::Finished { who } => {
                if who == me {
                    shell::finished();
                }
            }
            Event::Spawned { who, yaw } => {
                if who == me {
                    self.yaw = yaw;
                    self.mood.react(Stimulus::Spawned);
                    if let Some(pos) = self.position_of(me) {
                        self.pos = pos;
                        self.predictor.stop();
                    }
                }
            }
        }
    }

    fn sound_from(&self, id: PlayerId, name: &str) {
        if let Some(at) = self.position_of(id) {
            self.sound_at(name, at, 1.0);
        }
    }

    fn speak(&self, speaker: &str, text: &str) {
        let players = self.snapshot.as_ref().map_or(&[][..], |s| &s.players);
        let named = |p: &&sim::PlayerView| p.name.ends_with(speaker) && p.alive();
        let speaker = players.iter().find(named);
        // Only the player's own avatar can be either.
        let woman = speaker.is_some_and(|p| Look::from_bytes(p.look).is_feminine());
        let place = speaker.and_then(|p| match p.id == self.me {
            true => Some((0.0, 0.0)),
            false => self.earshot(p.pos),
        });
        shell::speak(text, woman, place.map(|p| p.0), place.map(|p| p.1));
    }

    /// A sound from someone's mouth.
    fn voice_from(&self, id: PlayerId, name: &str) {
        let players = self.snapshot.as_ref().map_or(&[][..], |s| &s.players);
        let Some(p) = players.iter().find(|p| p.id == id) else {
            return;
        };
        let woman = Look::from_bytes(p.look).is_feminine();
        if id == self.me {
            shell::voice(name, woman, 0.0, 0.0, 1.0);
        } else if let Some((left, ahead)) = self.earshot(p.pos) {
            shell::voice(name, woman, left, ahead, 1.0);
        }
    }

    fn footsteps(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let old = std::mem::take(&mut self.strides);
        let mut steps = Vec::new();
        for p in snapshot.players.iter().filter(|p| p.alive()) {
            let before = old.iter().find(|(id, ..)| *id == p.id);
            let (last, walked) = before.map_or((p.pos, 0.0), |(_, at, walked)| (*at, *walked));
            let moved = p.pos.distance(last);
            // Anything further than this is a respawn, not a step.
            let mut walked = if moved > 2.0 { 0.0 } else { walked + moved };
            let in_the_air = p.height > self.map.ground(p.pos) + 0.05;
            if walked > STRIDE && !in_the_air {
                walked -= STRIDE;
                steps.push((p.id, p.pos, p.duck));
            }
            self.strides.push((p.id, p.pos, walked));
        }
        for (id, at, duck) in steps {
            let name = match self.map.floor_at(at) {
                Floor::Concrete => "step-concrete",
                Floor::Grass => "step-grass",
                Floor::Metal => "step-metal",
                Floor::Water => "step-water",
            };
            // Machines can be louder than any step.
            if !self.scene().is_some_and(|scene| scene.loud) {
                let volume = if id == self.me { 0.45 } else { 1.0 };
                self.sound_at(name, at, volume * (1.0 - 0.65 * duck));
            }
        }
    }
}

/// The look picked in the menu.
pub fn chosen_look() -> Look {
    // Anything else would be left over from an older version of the page.
    let bytes = shell::look().try_into().unwrap_or([RANDOM; 14]);
    Look::from_bytes(bytes)
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let line = b - a;
    let t = ((p - a).dot(line) / line.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + line * t)
}

/// Handles everything the host has sent since the last frame.
pub fn receive(
    mut game: ResMut<Game>,
    time: Res<Time>,
    mut others: Query<&mut crate::others::Other>,
) {
    let game = &mut *game;
    game.predict(time.delta_secs());
    if let Some(name) = shell::take_join() {
        // Forget the previous connection's match, if there was one.
        game.snapshot = None;
        game.match_number = None;
        game.predictor = Predictor::default();
        game.told_number = 0;
        game.told = Input::default();
        game.strides.clear();
        let join = ClientMsg::Join {
            version: protocol::VERSION,
            name,
            look: chosen_look().to_bytes(),
        };
        shell::send(&protocol::encode(&join), true);
    }
    while let Some(bytes) = shell::receive() {
        match protocol::decode::<ServerMsg>(&bytes) {
            Ok(ServerMsg::Welcome { you }) => game.me = you,
            Ok(ServerMsg::Refused(reason)) => shell::refused(&reason),
            Ok(ServerMsg::MatchStarted { map, number }) => {
                game.match_number = Some(number);
                game.snapshot = None;
                game.predictor.stop();
                game.map = Map::load(map);
                game.map_version += 1;
                game.strides.clear();
                game.spotted.clear();
                game.show_map();
                game.asleep = game.in_tutorial();
                game.stirred = 0.0;
            }
            // One of the next match can arrive before the news that it began.
            Ok(ServerMsg::Snapshot(s)) if Some(s.match_number) != game.match_number => {}
            Ok(ServerMsg::Snapshot(mut snapshot)) => {
                let late = game
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.tick >= snapshot.tick);
                let events = std::mem::take(&mut snapshot.events);
                if !late {
                    // What is already open on arrival did not just open.
                    let quietly = game.snapshot.is_none()
                        || events.iter().any(|e| matches!(e, Event::Spawned { .. }));
                    let gates = std::mem::take(&mut snapshot.gates);
                    let clock = snapshot.scene.as_ref().map_or(0.0, |scene| scene.clock);
                    if (game.map.time - clock).abs() > 0.15 {
                        game.map.time = clock;
                    }
                    game.snapshot = Some(snapshot);
                    game.move_gates(&gates, quietly);
                    game.compare_notes();
                }
                for event in &events {
                    game.handle(event);
                    for mut other in &mut others {
                        other.react(event);
                    }
                }
                game.footsteps();
            }
            Err(error) => warn!("unreadable message from the host: {error}"),
        }
    }

    let dt = time.delta_secs();
    game.talking -= dt;
    if game.snapshot.is_some() && game.map.mission.is_some() {
        game.map.time += dt;
    }
    game.since_hum += dt;
    if game.since_hum > HUM_INTERVAL && !game.asleep && game.in_tutorial() {
        game.since_hum = 0.0;
        if let Some((gate, way)) = game.beacon().zip(game.interest()) {
            // Comes from the way there, not through the walls.
            let way = (way - game.pos).normalize_or_zero();
            game.sound_at("hum", game.pos + way * gate.distance(game.pos), 1.0);
        }
    }
    game.flash *= (-dt / 0.05).exp();
    game.shake *= (-dt / 0.35).exp();
    game.far_flash.1 *= (-dt / 0.06).exp();
    if let Some((target, height)) = game
        .own_view()
        .map(|p| (p.pos, p.height - p.duck * sim::DUCK_DEPTH))
    {
        let before = game.pos;
        // Snapshots arrive at half the frame rate or less; glide between them.
        let (target, height, blend) = match game.predictor.body() {
            Some(body) => (body.pos, body.height - body.duck * sim::DUCK_DEPTH, 1.0),
            None => (target, height, 1.0 - (-dt / 0.05).exp()),
        };
        game.pos = before.lerp(target, blend);
        let low = game.height;
        game.height = low + (height - low) * (1.0 - (-dt / 0.05).exp());
        if dt > 0.0 {
            let rise = ((game.height - low) / dt).clamp(-6.0, 6.0);
            game.rise += (rise - game.rise) * (1.0 - (-dt / 0.06).exp());
            let speed = game.pos.distance(before) / dt;
            game.speed += (speed.min(8.0) - game.speed) * (1.0 - (-dt / 0.1).exp());
        }
    }
}

/// Draws the radar. It only knows what the avatar has seen or heard, or there
/// would be no need to watch its face.
pub fn radar(mut game: ResMut<Game>, time: Res<Time>) {
    let Some(alive) = game.own_view().map(|p| p.alive()) else {
        return;
    };
    let dt = time.delta_secs();
    for (.., age) in &mut game.spotted {
        *age += dt;
    }
    game.ally_hit = game
        .ally_hit
        .and_then(|(id, age)| (age < 2.0).then_some((id, age + dt)));
    let gone: Vec<PlayerId> = game
        .opponents()
        .filter(|p| !p.alive())
        .map(|p| p.id)
        .collect();
    game.spotted
        .retain(|(id, _, age)| *age < RADAR_MEMORY && !gone.contains(id));
    let seen: Vec<_> = game
        .opponents()
        .filter(|p| alive && p.alive() && game.sees(p) && !game.is_ally(p.id))
        .map(|p| (p.id, p.pos))
        .collect();
    for (id, at) in seen {
        game.spot(id, at);
    }
    let mark = |at: Vec2, brightness, kind| [at.x / TILE, at.y / TILE, brightness, kind];
    let enemies = game
        .spotted
        .iter()
        .map(|(_, at, age)| mark(*at, 1.0 - age / RADAR_MEMORY, 0.0));
    // Friends answer when called.
    let friends = game.opponents().filter(|p| game.is_ally(p.id)).map(|p| {
        // Blinks while they are being shot at.
        let hit = game.ally_hit.filter(|(id, _)| *id == p.id);
        let kind = match hit {
            Some((_, age)) if age % 0.4 < 0.2 => 0.0,
            _ => 1.0,
        };
        mark(p.pos, 1.0, kind)
    });
    let drops = game.snapshot.iter().flat_map(|s| &s.drops);
    let drops = drops
        .filter(|at| at.distance(game.pos) < DROP_SIGHT && game.map.can_see(game.pos, **at))
        .map(|at| mark(*at, 0.9, 3.0));
    let goal = game.scene().and_then(|scene| scene.goal);
    let goal = goal.map(|at| mark(at, 1.0, 2.0));
    let blips: Vec<f32> = drops
        .chain(goal)
        .chain(friends)
        .chain(enemies)
        .flatten()
        .collect();
    shell::radar(game.pos.x / TILE, game.pos.y / TILE, game.yaw, &blips);
}

/// Reads the controls and passes them on to the host.
pub fn send(mut game: ResMut<Game>, time: Res<Time>) {
    let controls = shell::take_controls();
    game.since_send += time.delta_secs();
    if game.asleep {
        game.stirred += controls.turn().abs();
        let pressed =
            controls.x() != 0.0 || controls.y() != 0.0 || controls.fire() || controls.jump();
        // The mouse always moves a little after the click that started this.
        if !pressed && game.stirred < 0.4 {
            return;
        }
        game.asleep = false;
        game.mood.react(Stimulus::Spawned);
    }
    let alive = game.own_view().is_some_and(|p| p.alive());
    if game.released() {
        // From here on, Vale decides.
        let yaw = game.own_view().map_or(game.yaw, |p| p.yaw);
        let turn = sim::wrap_angle(yaw - game.yaw);
        game.yaw = sim::wrap_angle(game.yaw + turn * (1.0 - (-time.delta_secs() / 0.25).exp()));
    } else if alive {
        game.yaw = sim::wrap_angle(game.yaw + controls.turn());
    }
    let selected = usize::try_from(controls.select()).ok();
    let selected = selected.and_then(|i| Weapon::ALL.get(i).copied());
    let pending = &game.pending;
    let input = Input {
        walk: Vec2::new(controls.x(), controls.y()),
        yaw: game.yaw,
        sprint: controls.sprint(),
        // Keep short presses until they have been sent.
        fire: controls.fire() || pending.fire,
        reload: controls.reload() || pending.reload,
        jump: controls.jump() || pending.jump,
        duck: controls.duck(),
        heal: controls.heal() || pending.heal,
        select: selected.or(pending.select),
    };
    if game.snapshot.is_none() || game.since_send < SEND_INTERVAL {
        game.pending = input;
        return;
    }
    game.since_send = 0.0;
    game.pending = Input::default();
    let told = game.told;
    let clicked = input.fire && !told.fire;
    // Holding something is repeated all the time. A press is not.
    let vital = input.fire != told.fire
        || (input.jump && !told.jump)
        || input.reload
        || input.heal
        || input.select.is_some();
    game.told = input;
    game.told_number += 1;
    let number = game.told_number;
    game.predictor.sent(number);
    let message = ClientMsg::Input {
        number,
        input,
        clicked,
    };
    shell::send(&protocol::encode(&message), vital);
}

/// Updates the heads-up display.
pub fn report(mut game: ResMut<Game>, time: Res<Time>, mut frames: Local<u32>) {
    *frames += 1;
    if *frames == 3 {
        shell::ready();
    }
    game.since_hud += time.delta_secs();
    let dt = time.delta_secs();
    game.frame_time += (dt - game.frame_time) * 0.05;
    if game.since_hud < HUD_INTERVAL {
        return;
    }
    game.since_hud = 0.0;
    let Some((snapshot, own)) = game.snapshot.as_ref().zip(game.own_view()) else {
        return;
    };
    let spec = own.weapon.spec();
    let slot = snapshot.own.slots[own.weapon.index()];
    let weapons: js_sys::Array = Weapon::ALL
        .into_iter()
        .map(|weapon| {
            object([
                ("name", weapon.spec().name.into()),
                ("owned", snapshot.own.slots[weapon.index()].owned.into()),
                ("held", (weapon == own.weapon).into()),
            ])
        })
        .collect();
    let mut ranking: Vec<&PlayerView> = snapshot.players.iter().collect();
    ranking.sort_by_key(|p| (std::cmp::Reverse(p.kills), p.deaths, p.id));
    let players: js_sys::Array = ranking
        .into_iter()
        .map(|p| {
            object([
                ("name", p.name.as_str().into()),
                ("kills", p.kills.into()),
                ("deaths", p.deaths.into()),
                ("bot", p.bot.into()),
                ("me", (p.id == game.me).into()),
            ])
        })
        .collect();
    let scene = |field: fn(&Scene) -> &str| game.scene().map_or("", field);
    let option = |value: Option<f32>| value.map_or(JsValue::NULL, JsValue::from);
    shell::hud(&object([
        ("health", own.health.into()),
        ("sprint", snapshot.own.sprint.into()),
        ("weapon", spec.name.into()),
        ("magazine", spec.magazine.into()),
        ("loaded", slot.loaded.into()),
        ("reserve", slot.reserve.into()),
        ("reloading", option(snapshot.own.reloading)),
        ("medpacks", snapshot.own.medpacks.into()),
        ("healing", option(snapshot.own.healing)),
        ("respawn", option(snapshot.own.respawn)),
        ("timeLeft", snapshot.time_left.into()),
        ("intermission", snapshot.intermission.into()),
        ("map", game.map.name.into()),
        ("tutorial", game.in_tutorial().into()),
        (
            "mission",
            game.map
                .mission
                .map_or(JsValue::NULL, |mission| mission.title.into()),
        ),
        ("objective", scene(|s| s.objective.as_str()).into()),
        ("failure", scene(|s| s.failure.as_str()).into()),
        (
            "control",
            game.control().map_or(JsValue::NULL, JsValue::from),
        ),
        ("lowered", game.scene().is_some_and(|s| s.lowered).into()),
        ("radio", game.scene().is_none_or(|s| s.radio).into()),
        ("weapons", weapons.into()),
        ("players", players.into()),
        ("delay", option(game.predictor.delay())),
        ("frameTime", game.frame_time.into()),
    ]));
}
