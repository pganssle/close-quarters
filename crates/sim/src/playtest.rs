//! A player that takes part through the same messages as a browser.

use crate::{
    ClientMsg, Event, Host, Input, Map, PlayerId, PlayerView, ServerMsg, Snapshot, Stand, protocol,
    world::on_target, yaw_towards,
};
use glam::Vec2;

pub struct Player {
    pub host: Host,
    pub map: Map,
    pub me: PlayerId,
    pub now: Snapshot,
    pub events: Vec<Event>,
    number: u32,
    fired: bool,
}

impl Player {
    pub fn new(mut host: Host) -> Self {
        // The page may take a moment to join.
        host.advance(0.2);
        let join = ClientMsg::Join {
            version: protocol::VERSION,
            name: "Ann".into(),
            look: [77; 14],
        };
        host.receive(0, &protocol::encode(&join));
        let mut messages = host.advance(0.1).into_iter();
        let mut next = || protocol::decode(&messages.next().unwrap().bytes).unwrap();
        let ServerMsg::Welcome { you } = next() else {
            panic!("not welcomed")
        };
        let ServerMsg::MatchStarted { map, .. } = next() else {
            panic!("no map")
        };
        let ServerMsg::Snapshot(now) = next() else {
            panic!("no snapshot")
        };
        Self {
            host,
            map: Map::load(map),
            me: you,
            events: now.events.clone(),
            now,
            number: 0,
            fired: false,
        }
    }

    pub fn me(&self) -> &PlayerView {
        self.now.players.iter().find(|p| p.id == self.me).unwrap()
    }

    pub fn act(&mut self, input: Input) {
        self.number += 1;
        let message = ClientMsg::Input {
            number: self.number,
            input,
            clicked: input.fire && !self.fired,
        };
        self.fired = input.fire;
        self.host.receive(0, &protocol::encode(&message));
        for parcel in self.host.advance(1.0 / 30.0) {
            if let ServerMsg::Snapshot(now) = protocol::decode(&parcel.bytes).unwrap() {
                self.events.extend(now.events.iter().cloned());
                self.now = now;
            }
        }
        for (i, open) in self.now.gates.iter().enumerate() {
            self.map.set_gate(i, *open);
        }
    }

    pub fn walk_to(&mut self, goal: Vec2) {
        let pos = self.me().pos;
        let next = self.map.next_step(pos, goal).unwrap_or(goal);
        self.act(Input {
            walk: Vec2::Y,
            yaw: yaw_towards(next - pos),
            ..Input::default()
        });
    }

    /// The nearest living enemy in view.
    pub fn enemy(&self) -> Option<Stand> {
        let pos = self.me().pos;
        let scene = self.now.scene.as_ref();
        let spared = |id: &PlayerId| {
            scene.is_some_and(|s| s.friends.contains(id) || s.captives.contains(id))
        };
        self.now
            .players
            .iter()
            .filter(|p| p.id != self.me && !spared(&p.id))
            .filter(|p| p.alive() && self.map.can_see(pos, p.pos))
            .map(PlayerView::stand)
            .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)))
    }

    /// Shoots at a place if that would hit. Returns whether it did.
    pub fn shoot(&mut self, at: Stand) -> bool {
        let (pos, weapon) = (self.me().pos, self.me().weapon);
        let yaw = yaw_towards(at.pos - pos);
        if !on_target(&self.map, &self.me().stand(), yaw, &at, weapon) {
            return false;
        }
        for fire in [true, false] {
            // Let go of the trigger, for weapons that need it.
            self.act(Input {
                yaw,
                fire,
                ..Input::default()
            });
        }
        true
    }

    pub fn finished(&self) -> bool {
        self.events.contains(&Event::Finished { who: self.me })
    }
}
