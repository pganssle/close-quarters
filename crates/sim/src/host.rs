//! Runs a match for a set of connections, without caring what they are.
//!
//! Whoever hosts plays through a connection too, so that there is only one
//! way into the game.

use crate::{
    ClientMsg, PlayerId, ServerMsg, World,
    protocol::{self, decode, encode},
    world::Config,
};

const TICK: f32 = 1.0 / 60.0;
/// Snapshots go out on every second tick.
const TICKS_PER_SNAPSHOT: u32 = 2;
/// After a longer pause than this, the match carries on from where it was
/// instead of racing to catch up.
const MAX_CATCH_UP: f32 = 0.25;

/// Names a connection. Chosen by the caller.
pub type Connection = u32;

/// Someone who plays through a connection.
struct Seat {
    connection: Connection,
    player: PlayerId,
    /// The number of the newest input that arrived.
    heard: u32,
}

/// A message to deliver.
pub struct Parcel {
    pub to: Connection,
    pub bytes: Vec<u8>,
    /// Whether it has to arrive, and in order. The others are out of date
    /// before they could be sent again.
    pub vital: bool,
}

pub struct Host {
    world: World,
    seats: Vec<Seat>,
    outbox: Vec<Parcel>,
    behind: f32,
    ticks: u32,
    match_number: u32,
}

impl Host {
    pub fn new(config: Config) -> Self {
        let world = World::new(config);
        Self {
            match_number: world.match_number(),
            world,
            seats: Vec::new(),
            outbox: Vec::new(),
            behind: 0.0,
            ticks: 0,
        }
    }

    /// Runs the tutorial for a single player.
    pub fn tutorial(seed: u64) -> Self {
        Self::new(Config {
            fill_to: 0,
            match_seconds: f32::INFINITY,
            first_map: crate::Map::TUTORIAL,
            seed,
        })
    }

    /// Runs a mission of the campaign, counting from zero.
    pub fn mission(number: usize, seed: u64) -> Self {
        Self::new(Config {
            fill_to: 0,
            match_seconds: f32::INFINITY,
            first_map: crate::Map::CAMPAIGN + number,
            seed,
        })
    }

    /// Handles a message from a connection. Nonsense is ignored.
    pub fn receive(&mut self, from: Connection, bytes: &[u8]) {
        let seat = self.seats.iter_mut().find(|s| s.connection == from);
        match (decode::<ClientMsg>(bytes), seat) {
            (
                Ok(ClientMsg::Input {
                    number,
                    input,
                    clicked,
                }),
                Some(seat),
            ) => {
                if number > seat.heard {
                    seat.heard = number;
                    self.world.set_input(seat.player, input, clicked);
                } else {
                    self.world.press_buttons(seat.player, input, clicked);
                }
            }
            (
                Ok(ClientMsg::Join {
                    version,
                    name,
                    look,
                }),
                None,
            ) if version == protocol::VERSION => {
                let you = self.world.join(&name, look);
                self.seats.push(Seat {
                    connection: from,
                    player: you,
                    heard: 0,
                });
                self.send(from, &ServerMsg::Welcome { you });
                self.send(
                    from,
                    &ServerMsg::MatchStarted {
                        map: self.world.map_index(),
                        number: self.world.match_number(),
                    },
                );
            }
            (Ok(ClientMsg::Join { .. }), None) => {
                let reason =
                    "You and the host have different versions of the game. Reload the page.";
                self.send(from, &ServerMsg::Refused(reason.to_owned()));
            }
            _ => {}
        }
    }

    pub fn disconnect(&mut self, connection: Connection) {
        if let Some(i) = self.seats.iter().position(|s| s.connection == connection) {
            self.world.leave(self.seats.swap_remove(i).player);
        }
    }

    /// Lets `seconds` pass and returns the messages to deliver.
    pub fn advance(&mut self, seconds: f32) -> Vec<Parcel> {
        self.behind = (self.behind + seconds.max(0.0)).min(MAX_CATCH_UP);
        while self.behind >= TICK {
            self.behind -= TICK;
            self.tick();
        }
        std::mem::take(&mut self.outbox)
    }

    fn tick(&mut self) {
        self.world.step(TICK);
        let connections: Vec<Connection> = self.seats.iter().map(|s| s.connection).collect();
        if self.world.match_number() != self.match_number {
            self.match_number = self.world.match_number();
            for connection in connections {
                self.send(
                    connection,
                    &ServerMsg::MatchStarted {
                        map: self.world.map_index(),
                        number: self.world.match_number(),
                    },
                );
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(TICKS_PER_SNAPSHOT) {
            let events = self.world.take_events();
            for seat in &self.seats {
                if let Some(mut snapshot) = self.world.snapshot(seat.player, &events) {
                    snapshot.tick = self.ticks;
                    snapshot.own.heard = seat.heard;
                    self.outbox.push(Parcel {
                        to: seat.connection,
                        bytes: encode(&ServerMsg::Snapshot(snapshot)),
                        // What happened is told only once.
                        vital: !events.is_empty(),
                    });
                }
            }
        }
    }

    fn send(&mut self, to: Connection, message: &ServerMsg) {
        self.outbox.push(Parcel {
            to,
            bytes: encode(message),
            vital: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, Snapshot};
    use glam::Vec2;

    fn host(fill_to: usize, match_seconds: f32) -> Host {
        Host::new(Config {
            fill_to,
            match_seconds,
            first_map: 1,
            seed: 5,
        })
    }

    fn join(host: &mut Host, connection: Connection, name: &str) {
        let version = protocol::VERSION;
        host.receive(
            connection,
            &encode(&ClientMsg::Join {
                version,
                name: name.into(),
                look: [3; 14],
            }),
        );
    }

    fn input(number: u32, input: Input, clicked: bool) -> Vec<u8> {
        encode(&ClientMsg::Input {
            number,
            input,
            clicked,
        })
    }

    #[test]
    fn late_messages_only_count_for_what_was_pressed() {
        let mut host = host(0, 60.0);
        join(&mut host, 0, "Ann");
        let yaw = latest(&mut host, 0.1, 0).players[0].yaw;
        let still = Input {
            yaw,
            ..Input::default()
        };
        let walk = Input {
            walk: Vec2::Y,
            fire: true,
            ..still
        };
        host.receive(0, &input(2, still, false));
        host.receive(0, &input(1, walk, true));
        let before = latest(&mut host, 0.1, 0);
        let after = latest(&mut host, 0.3, 0);
        assert_eq!(before.players[0].pos, after.players[0].pos);
        assert_eq!(after.own.heard, 2);
        assert_eq!(after.own.slots[after.players[0].weapon.index()].loaded, 11);
    }

    #[test]
    fn snapshots_are_vital_only_if_something_happened() {
        let mut host = host(0, 60.0);
        join(&mut host, 0, "Ann");
        host.advance(0.1);
        assert!(host.advance(0.2).iter().all(|parcel| !parcel.vital));
        let jump = Input {
            jump: true,
            ..Input::default()
        };
        host.receive(0, &input(1, jump, false));
        assert!(host.advance(0.05).iter().any(|parcel| parcel.vital));
    }

    fn messages(host: &mut Host, seconds: f32, to: Connection) -> Vec<ServerMsg> {
        let steps = (seconds / 0.05).ceil() as usize;
        (0..steps)
            .flat_map(|_| host.advance(0.05))
            .filter(|parcel| parcel.to == to)
            .map(|parcel| decode(&parcel.bytes).unwrap())
            .collect()
    }

    fn latest(host: &mut Host, seconds: f32, to: Connection) -> Snapshot {
        let last = messages(host, seconds, to).into_iter().rev();
        last.filter_map(|m| {
            if let ServerMsg::Snapshot(s) = m {
                Some(s)
            } else {
                None
            }
        })
        .next()
        .expect("no snapshot arrived")
    }

    #[test]
    fn players_are_welcomed_and_told_the_map() {
        let mut host = host(0, 60.0);
        join(&mut host, 7, "Ann");
        let first = messages(&mut host, 0.1, 7);
        assert!(matches!(first[0], ServerMsg::Welcome { .. }));
        assert_eq!(first[1], ServerMsg::MatchStarted { map: 1, number: 0 });
        assert!(matches!(first[2], ServerMsg::Snapshot(_)));
    }

    #[test]
    fn players_see_each_other_move_and_leave() {
        let mut host = host(0, 60.0);
        join(&mut host, 0, "Ann");
        join(&mut host, 1, "Ben");
        let before = latest(&mut host, 0.1, 1);
        let names: Vec<_> = before.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Ann", "Ben"]);

        let walk = Input {
            walk: Vec2::Y,
            yaw: before.players[0].yaw,
            ..Input::default()
        };
        host.receive(0, &input(1, walk, false));
        let after = latest(&mut host, 0.4, 1);
        assert!(after.players[0].pos.distance(before.players[0].pos) > 1.0);

        host.disconnect(0);
        assert_eq!(latest(&mut host, 0.1, 1).players.len(), 1);
    }

    #[test]
    fn everyone_hears_about_the_next_match() {
        let mut host = host(2, 0.5);
        join(&mut host, 4, "Ann");
        let heard = messages(&mut host, 11.0, 4);
        assert!(heard.contains(&ServerMsg::MatchStarted { map: 2, number: 1 }));
    }

    #[test]
    fn other_versions_are_refused() {
        let mut host = host(0, 60.0);
        let version = protocol::VERSION + 1;
        host.receive(
            1,
            &encode(&ClientMsg::Join {
                version,
                name: "Old".into(),
                look: [0; 14],
            }),
        );
        let answer = messages(&mut host, 0.1, 1);
        assert!(matches!(answer[..], [ServerMsg::Refused(_)]));
    }

    #[test]
    fn nonsense_and_input_before_joining_are_ignored() {
        let mut host = host(2, 60.0);
        host.receive(1, &[0xff; 100]);
        host.receive(1, &input(1, Input::default(), false));
        host.disconnect(1);
        assert!(messages(&mut host, 0.1, 1).is_empty());
    }

    #[test]
    fn a_long_pause_is_not_caught_up() {
        let mut host = host(2, 60.0);
        join(&mut host, 1, "Ann");
        host.advance(3600.0);
        assert!(latest(&mut host, 0.1, 1).time_left > 59.0);
    }
}
