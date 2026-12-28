//! Shows players their own movement without waiting for the host.
//!
//! The player's browser moves the avatar by the same rules as the host. When
//! word from the host arrives, it is about a moment that has already passed,
//! so it is compared with where the avatar was thought to be back then.

use crate::{Input, Map, protocol::Own, walk::Body};
use glam::Vec2;
use std::collections::VecDeque;

const TICK: f32 = 1.0 / 60.0;
/// How much of the past is remembered, in seconds.
const MEMORY: f64 = 2.0;
/// Without news for this long, the avatar waits.
const PATIENCE: f64 = 0.6;
/// Differences up to this many metres are mostly inexact timing, and are only
/// evened out gradually.
const TOLERANCE: f32 = 0.25;
const GENTLY: f32 = 0.1;
/// Farther off than this, the avatar has been moved by something else.
const TELEPORT: f32 = 2.5;
/// Seconds in which a correction is blended in.
const BLEND: f32 = 0.1;

#[derive(Clone, Copy)]
struct Moment {
    time: f64,
    pos: Vec2,
    height: f32,
}

#[derive(Default)]
pub struct Predictor {
    clock: f64,
    heard: f64,
    body: Option<Body>,
    past: VecDeque<Moment>,
    /// When each message to the host was sent.
    sent: VecDeque<(u32, f64)>,
    /// What is still visible of the last corrections.
    slip: Vec2,
    delay: Option<f32>,
}

impl Predictor {
    /// Forgets the avatar, for as long as something else moves it.
    pub fn stop(&mut self) {
        self.body = None;
        self.past.clear();
        self.slip = Vec2::ZERO;
    }

    /// Takes note that a message leaves for the host now.
    pub fn sent(&mut self, number: u32) {
        self.sent.push_back((number, self.clock));
        while self.sent.len() > 256 {
            self.sent.pop_front();
        }
    }

    /// Lets time pass while the player holds `input`.
    pub fn advance(&mut self, map: &Map, input: &Input, slow: bool, others: &[Vec2], dt: f32) {
        self.clock += f64::from(dt);
        self.slip *= (-dt / BLEND).exp();
        let Some(body) = &mut self.body else { return };
        if self.clock - self.heard < PATIENCE {
            let steps = (dt / TICK).ceil().clamp(1.0, 15.0);
            for _ in 0..steps as usize {
                body.step(map, input, slow, others.iter().copied(), dt / steps);
            }
        }
        self.past.push_back(Moment {
            time: self.clock,
            pos: body.pos,
            height: body.height,
        });
        while self
            .past
            .front()
            .is_some_and(|m| m.time < self.clock - MEMORY)
        {
            self.past.pop_front();
        }
    }

    /// Compares notes with the host. `shown` is where the avatar is on screen.
    pub fn check(&mut self, map: &Map, truth: Body, own: &Own, shown: Vec2) {
        self.heard = self.clock;
        let sent = self.sent.iter().find(|(number, _)| *number == own.heard);
        let time = sent.map(|(_, at)| at + f64::from(own.heard_ago));
        if let Some(time) = time {
            let delay = (self.clock - time).max(0.0) as f32;
            let before = *self.delay.get_or_insert(delay);
            self.delay = Some(before + (delay - before) * 0.1);
        }
        let Some(body) = &mut self.body else {
            self.body = Some(truth);
            self.slip = shown - truth.pos;
            if self.slip.length() > TELEPORT {
                self.slip = Vec2::ZERO;
            }
            return;
        };
        if (body.sprint - truth.sprint).abs() > 0.2 {
            body.sprint = truth.sprint;
        }
        let Some(then) = time.and_then(|time| at(&self.past, time)) else {
            return;
        };
        let off = truth.pos - then.pos;
        let before = body.pos;
        if off.length() > TELEPORT {
            *body = truth;
            self.past.clear();
            self.slip = Vec2::ZERO;
            return;
        }
        let share = if off.length() > TOLERANCE {
            1.0
        } else {
            GENTLY
        };
        body.pos = map.slide(body.pos, off * share, body.height).0;
        let moved = body.pos - before;
        self.slip -= moved;
        let mut lift = 0.0;
        if (truth.height - then.height).abs() > 0.5 {
            // The host saw no jump, or one more.
            lift = truth.height - body.height;
            body.height = truth.height;
            body.rise = 0.0;
        }
        for moment in &mut self.past {
            moment.pos += moved;
            moment.height += lift;
        }
    }

    /// Where to show the avatar, if that is known better than the host does.
    pub fn body(&self) -> Option<Body> {
        self.body.map(|body| Body {
            pos: body.pos + self.slip,
            ..body
        })
    }

    /// Seconds from pressing something to hearing back from the host.
    pub fn delay(&self) -> Option<f32> {
        self.delay
    }
}

/// Between the two moments around a time.
fn at(past: &VecDeque<Moment>, time: f64) -> Option<Moment> {
    let next = past.iter().position(|m| m.time >= time)?;
    let (a, b) = (past[next.checked_sub(1)?], past[next]);
    let t = ((time - a.time) / (b.time - a.time).max(1e-6)) as f32;
    Some(Moment {
        time,
        pos: a.pos.lerp(b.pos, t),
        height: a.height + (b.height - a.height) * t,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ClientMsg, Host, PlayerView, ServerMsg, Snapshot, protocol, rng::Rng, world::Config,
    };

    /// A guest at the far end of a bad connection.
    struct Guest {
        host: Host,
        map: Map,
        me: u16,
        now: Snapshot,
        predictor: Predictor,
        number: u32,
        frame: usize,
        rng: Rng,
        /// Frames that a message takes, and the share that never arrives.
        lag: usize,
        loss: f32,
        up: Vec<(usize, Vec<u8>)>,
        down: Vec<(usize, Vec<u8>)>,
        last: Input,
    }

    impl Guest {
        fn new(lag: usize, loss: f32) -> Self {
            let mut host = Host::new(Config {
                fill_to: 0,
                match_seconds: 1e6,
                first_map: 0,
                seed: 9,
            });
            host.receive(
                1,
                &protocol::encode(&ClientMsg::Join {
                    version: protocol::VERSION,
                    name: "Far".into(),
                    look: [1; 14],
                }),
            );
            let mut me = 0;
            let mut now = None;
            for parcel in host.advance(0.1) {
                match protocol::decode(&parcel.bytes).unwrap() {
                    ServerMsg::Welcome { you } => me = you,
                    ServerMsg::Snapshot(s) => now = Some(s),
                    _ => {}
                }
            }
            Self {
                host,
                map: Map::load(0),
                me,
                now: now.unwrap(),
                predictor: Predictor::default(),
                number: 0,
                frame: 0,
                rng: Rng::new(3),
                lag,
                loss,
                up: Vec::new(),
                down: Vec::new(),
                last: Input::default(),
            }
        }

        fn me(&self) -> &PlayerView {
            self.now.players.iter().find(|p| p.id == self.me).unwrap()
        }

        fn frame(&mut self, input: Input) {
            self.frame += 1;
            self.predictor
                .advance(&self.map, &self.last, false, &[], TICK);
            let (due, later) = self.down.drain(..).partition(|(at, _)| *at <= self.frame);
            self.down = later;
            for (_, bytes) in due {
                let ServerMsg::Snapshot(s) = protocol::decode(&bytes).unwrap() else {
                    continue;
                };
                if s.tick <= self.now.tick {
                    continue;
                }
                self.now = s;
                let shown = self.shown();
                let (truth, own) = (self.me().body(&self.now.own), self.now.own.clone());
                self.predictor.check(&self.map, truth, &own, shown);
            }
            self.number += 1;
            self.last = input;
            self.predictor.sent(self.number);
            let message = ClientMsg::Input {
                number: self.number,
                input,
                clicked: false,
            };
            if self.rng.unit() >= self.loss {
                let at = self.frame + self.lag + self.rng.below(3);
                self.up.push((at, protocol::encode(&message)));
            }
            let (due, later) = self.up.drain(..).partition(|(at, _)| *at <= self.frame);
            self.up = later;
            for (_, bytes) in due {
                self.host.receive(1, &bytes);
            }
            for parcel in self.host.advance(TICK) {
                if self.rng.unit() >= self.loss {
                    let at = self.frame + self.lag + self.rng.below(3);
                    self.down.push((at, parcel.bytes));
                }
            }
        }

        fn shown(&self) -> Vec2 {
            self.predictor.body().map_or(self.me().pos, |body| body.pos)
        }
    }

    fn walk(yaw: f32) -> Input {
        Input {
            walk: Vec2::Y,
            yaw,
            ..Input::default()
        }
    }

    #[test]
    fn the_first_step_does_not_wait_for_the_host() {
        let mut guest = Guest::new(6, 0.0);
        for _ in 0..60 {
            guest.frame(Input::default());
        }
        let (start, known) = (guest.shown(), guest.me().pos);
        let yaw = guest.me().yaw;
        for _ in 0..6 {
            guest.frame(walk(yaw));
        }
        assert!(guest.shown().distance(start) > 0.2);
        assert_eq!(guest.me().pos, known, "the host has not even heard yet");
        let delay = guest.predictor.delay().unwrap();
        assert!((0.19..0.3).contains(&delay), "{delay}");
    }

    #[test]
    fn walking_about_stays_true_and_smooth_on_a_bad_connection() {
        for (lag, loss) in [(0, 0.0), (3, 0.1), (6, 0.25)] {
            let mut guest = Guest::new(lag, loss);
            for _ in 0..60 {
                guest.frame(Input::default());
            }
            let mut before = guest.shown();
            for i in 0..60 * 40 {
                // Along walls, round crates, and back.
                let mut input = walk((i / 50) as f32 * 1.1);
                input.sprint = i % 400 > 250;
                input.duck = i % 700 > 600;
                input.jump = i % 170 == 0;
                guest.frame(input);
                let jump = guest.shown().distance(before);
                assert!(jump < 0.45, "lag {lag}: jumped {jump} m at once");
                before = guest.shown();
            }
            for _ in 0..90 {
                guest.frame(Input::default());
            }
            let off = guest.shown().distance(guest.me().pos);
            assert!(off < 0.05, "lag {lag}: {off} m from the truth");
        }
    }

    #[test]
    fn the_avatar_waits_when_the_host_falls_silent() {
        let mut guest = Guest::new(1, 0.0);
        for _ in 0..30 {
            guest.frame(Input::default());
        }
        guest.loss = 1.0;
        let start = guest.shown();
        for i in 0..600 {
            guest.frame(walk(i as f32 * 0.001));
        }
        assert!(guest.shown().distance(start) < 3.6 * 0.7);
    }
}
