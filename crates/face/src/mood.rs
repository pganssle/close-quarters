use glam::{Vec2, Vec3};

/// The nearest enemy the avatar can see.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    /// Angle from straight ahead in radians, positive to the avatar's left.
    pub bearing: f32,
    pub distance: f32,
    /// A shot fired now would hit.
    pub on_target: bool,
}

/// How things currently stand for the avatar.
#[derive(Clone, Copy, Debug, Default)]
pub struct Situation {
    pub alive: bool,
    /// 0..1.
    pub health: f32,
    /// Stamina, 0..1.
    pub breath: f32,
    /// Walking speed relative to a normal walk.
    pub speed: f32,
    pub reloading: bool,
    pub ducking: bool,
    /// Using a med pack.
    pub healing: bool,
    /// Has not opened its eyes yet.
    pub asleep: bool,
    pub speaking: bool,
    pub threat: Option<Threat>,
    /// Bearing of something that keeps catching the avatar's eye when there
    /// is nothing more urgent to look at.
    pub interest: Option<f32>,
}

/// Something that just happened to the avatar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stimulus {
    /// Fired a weapon with the given kick, 0..1.
    Fired(f32),
    DryFire,
    /// Took damage (as a share of full health) from the given bearing.
    Hurt {
        bearing: f32,
        damage: f32,
    },
    /// Hurt an opponent.
    Hit,
    Kill,
    Pickup,
    Bump,
    Jumped,
    /// The needle goes in.
    Jabbed,
    Healed,
    Landed,
    /// Heard a shot or a bullet pass, `loudness` 0..1.
    Noise {
        bearing: f32,
        loudness: f32,
    },
    Died,
    Spawned,
}

/// A pose of the face. Unless noted, 0 is relaxed and 1 is the extreme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Expression {
    /// Height of the avatar's left and right eyebrow, -1..1.
    pub brow_raise: Vec2,
    /// 1 pulls the inner ends down (angry), -1 pulls them up (afraid).
    pub brow_anger: f32,
    /// How far the upper lids are open: 0 shut, 1 normal, 1.4 staring.
    pub lids: f32,
    /// How far the lower lids are pushed up.
    pub squint: f32,
    /// Eye direction in radians; x is positive to the avatar's left.
    pub gaze: Vec2,
    /// Pupil size relative to normal, about 0.5..1.6.
    pub pupil: f32,
    pub mouth_open: f32,
    /// -1 puckered, 1 stretched.
    pub mouth_width: f32,
    /// -1 frown, 1 grin.
    pub smile: f32,
    /// Pulls one mouth corner up; positive is the avatar's left.
    pub smirk: f32,
    /// Clenched teeth showing between the lips.
    pub teeth: f32,
    /// Rotation of the head in radians: yaw (left positive), pitch (up
    /// positive), roll (towards the avatar's left shoulder positive).
    pub head: Vec3,
    /// Offset of the head in metres, in face space.
    pub shake: Vec3,
    pub flush: f32,
    pub pallor: f32,
    pub sweat: f32,
    /// How battered the face looks. Follows lost health.
    pub blood: f32,
}

impl Default for Expression {
    fn default() -> Self {
        Self {
            brow_raise: Vec2::ZERO,
            brow_anger: 0.0,
            lids: 1.0,
            squint: 0.0,
            gaze: Vec2::ZERO,
            pupil: 1.0,
            mouth_open: 0.0,
            mouth_width: 0.0,
            smile: 0.0,
            smirk: 0.0,
            teeth: 0.0,
            head: Vec3::ZERO,
            shake: Vec3::ZERO,
            flush: 0.0,
            pallor: 0.0,
            sweat: 0.0,
            blood: 0.0,
        }
    }
}

/// Feelings that flare up and fade, each roughly 0..1.
#[derive(Clone, Copy, Debug, Default)]
struct Feelings {
    pain: f32,
    shock: f32,
    joy: f32,
    effort: f32,
    annoyance: f32,
    relief: f32,
}

#[derive(Clone, Debug)]
pub struct Mood {
    feelings: Feelings,
    fear: f32,
    /// Where the head is being knocked, as yaw and pitch.
    knock: Vec2,
    /// Something heard, and how long it still holds the avatar's attention.
    glance: Option<(f32, f32)>,
    time: f32,
    blink_in: f32,
    breathing: f32,
    /// Position in the walk cycle, for the head bob.
    stride: f32,
    shown: Expression,
}

impl Default for Mood {
    fn default() -> Self {
        Self {
            feelings: Feelings::default(),
            fear: 0.0,
            knock: Vec2::ZERO,
            glance: None,
            time: 0.0,
            blink_in: 2.0,
            breathing: 0.0,
            stride: 0.0,
            shown: Expression::default(),
        }
    }
}

const BLINK: f32 = 0.14;
/// Enemies further round than this are out of the avatar's sight.
pub const PERIPHERY: f32 = 1.75;

impl Mood {
    pub fn react(&mut self, stimulus: Stimulus) {
        let f = &mut self.feelings;
        let add = |feeling: &mut f32, amount: f32| *feeling = (*feeling + amount).min(1.2);
        match stimulus {
            Stimulus::Fired(kick) => {
                add(&mut f.effort, 0.35 + kick * 0.5);
                self.knock.y += 0.03 + kick * 0.12;
            }
            Stimulus::DryFire => add(&mut f.annoyance, 0.9),
            Stimulus::Hurt { bearing, damage } => {
                add(&mut f.pain, 0.45 + damage * 1.5);
                add(&mut f.shock, 0.3);
                // The head snaps away from the blow, and the eyes go to it.
                self.knock.x -= bearing.sin() * (0.25 + damage * 0.6);
                self.knock.y += bearing.cos() * (0.12 + damage * 0.4);
                self.glance = Some((bearing, 0.9));
                f.joy = 0.0;
            }
            Stimulus::Hit => add(&mut f.joy, 0.3),
            Stimulus::Kill => {
                f.joy = 1.2;
                f.pain *= 0.3;
            }
            Stimulus::Pickup => add(&mut f.relief, 1.0),
            Stimulus::Jabbed => {
                add(&mut f.pain, 0.55);
                self.knock.y += 0.05;
            }
            Stimulus::Healed => {
                f.pain = 0.0;
                add(&mut f.relief, 1.2);
            }
            Stimulus::Bump => {
                add(&mut f.annoyance, 0.7);
                add(&mut f.shock, 0.4);
                self.knock.y += 0.16;
            }
            Stimulus::Jumped => {
                add(&mut f.effort, 0.5);
                self.knock.y += 0.08;
            }
            Stimulus::Landed => {
                add(&mut f.effort, 0.45);
                self.knock.y -= 0.16;
            }
            Stimulus::Noise { bearing, loudness } => {
                add(&mut f.shock, loudness * 0.6);
                self.glance = Some((bearing, 0.4 + loudness * 0.6));
            }
            Stimulus::Died | Stimulus::Spawned => {
                *self = Self {
                    shown: self.shown,
                    time: self.time,
                    ..Self::default()
                };
                if stimulus == Stimulus::Spawned {
                    self.feelings.shock = 0.5;
                }
            }
        }
    }

    /// Advances time and returns the pose to show.
    pub fn update(&mut self, now: &Situation, dt: f32) -> Expression {
        // A browser tab that was in the background comes back with a huge step.
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        self.stride += dt * now.speed * 11.5;
        // Keep the same breath as exertion changes. A faster rate should
        // never skip straight from the inhale to the following exhale.
        self.breathing += dt * (1.52 + now.speed * 0.65 + 3.8 * (1.0 - now.breath) + self.fear);

        let f = &mut self.feelings;
        let fade = |feeling: &mut f32, seconds: f32| *feeling *= (-dt / seconds).exp();
        fade(&mut f.pain, 0.55);
        fade(&mut f.shock, 0.35);
        fade(&mut f.joy, 1.1);
        fade(&mut f.effort, 0.22);
        fade(&mut f.annoyance, 0.7);
        fade(&mut f.relief, 0.8);
        self.knock *= (-dt / 0.14).exp();
        if let Some((_, left)) = &mut self.glance {
            *left -= dt;
        }
        self.glance = self.glance.filter(|(_, left)| *left > 0.0);
        self.blink_in -= dt;
        if self.blink_in < -BLINK {
            // Irregular without needing a random source. Fear holds eyes open.
            self.blink_in = 2.4 + (self.time * 7.3).sin() * 1.3 + self.fear * 2.0;
        }

        let visible = now.threat.filter(|t| t.bearing.abs() < PERIPHERY);
        let closeness = visible.map_or(0.0, |t| (1.0 - t.distance / 24.0).clamp(0.0, 1.0));
        let dread = (1.0 - now.health).powi(2) * 0.55 + closeness * 0.55;
        self.fear += (dread - self.fear) * (1.0 - (-dt / 0.5).exp());

        let target = if now.asleep {
            asleep(self.time)
        } else if now.alive {
            self.pose(now, visible)
        } else {
            dead(now)
        };
        self.ease_towards(target, now.alive, dt);

        let mut shown = self.shown;
        if now.alive {
            // Applied after easing, which would swallow anything this quick.
            if self.blink_in < 0.0 {
                let phase = -self.blink_in / BLINK;
                // Lids shut faster than they reopen.
                let closed = if phase < 0.34 {
                    phase / 0.34
                } else {
                    (1.0 - phase) / 0.66
                };
                shown.lids *= 1.0 - closed * closed * (3.0 - 2.0 * closed);
            }
            if now.speaking {
                // Syllables, without any claim to match the words.
                let syllable = (self.time * 14.0).sin() * (self.time * 5.3).sin();
                shown.mouth_open = shown.mouth_open.max(0.12 + 0.16 * syllable);
            }
            shown.head.x += self.knock.x;
            shown.head.y += self.knock.y;
            let bob = now.speed.min(1.6);
            let breath = self.breathing.sin();
            let inhale = breath * (0.00135 + 0.0019 * (1.0 - now.breath));
            shown.shake += Vec3::new(0.00055 * (self.time * 1.8).sin(), inhale, inhale * 0.75);
            shown.head.y += 0.009 * breath + 0.012 * bob * (self.stride * 2.0 - 0.36).sin();
            shown.head.z +=
                0.012 * (self.time * 1.1).sin() + 0.021 * bob * (self.stride - 0.3).sin();
            shown.brow_raise.x += 0.027 * (self.time * 1.41).sin();
            shown.shake += Vec3::new(
                self.stride.sin() * 0.004,
                -(self.stride * 2.0).cos() * 0.005,
                0.0,
            ) * bob;
            let tremble = self.fear.powi(2) * 0.002;
            shown.shake.x += (self.time * 61.0).sin() * tremble;
            shown.shake.z -= self.knock.y * 0.08;
        }
        shown
    }

    fn pose(&self, now: &Situation, threat: Option<Threat>) -> Expression {
        let Feelings {
            pain,
            shock,
            joy,
            effort,
            annoyance,
            relief,
        } = self.feelings;
        let fear = self.fear;
        let tired = ((0.5 - now.breath) * 2.0).clamp(0.0, 1.0);
        let panting = tired * (0.5 + 0.5 * (self.breathing - 0.5).sin());
        let locked = threat.is_some_and(|t| t.on_target);
        let lock = if locked { 1.0 } else { 0.0 };

        // The eyes tell the player where the enemy is, so they win over
        // everything else, and they exaggerate small angles.
        let looking_at = threat.map(|t| t.bearing).or(self.glance.map(|(at, _)| at));
        let (gaze, turn) = match looking_at {
            Some(at) => (
                Vec2::new((at * 4.0).tanh() * 0.5, 0.0),
                at.clamp(-1.2, 1.2) * 0.22,
            ),
            // Down at the arm that has the needle in it.
            None if now.healing => (Vec2::new(0.3, -0.5), 0.12),
            None if now.reloading => (Vec2::new(-0.12, -0.55), 0.0),
            // Not a stare, or it would look like an enemy.
            None if now.interest.is_some() && (self.time * 0.45).fract() < 0.5 => {
                let at = now.interest.unwrap_or_default();
                (
                    Vec2::new((at * 2.0).tanh() * 0.40, 0.0),
                    at.clamp(-1.2, 1.2) * 0.16,
                )
            }
            None => {
                // Idle scanning, held in steps the way real eyes jump.
                let step = (self.time * 0.86 + 0.22 * (self.time * 1.28).sin()).floor();
                let x = (step * 12.9898).sin() * 0.16;
                (Vec2::new(x, (step * 4.1).cos() * 0.045), x * 0.45)
            }
        };

        let surprise = (shock + fear * 0.5).min(1.0);
        let anger = (effort + annoyance * 0.8 + lock * 0.55).min(1.0);
        Expression {
            brow_raise: Vec2::new(
                surprise * 0.8 - pain * 0.5 - anger * 0.35 + relief * 0.5 + joy * 0.35,
                surprise * 0.8 - pain * 0.5 - anger * 0.35
                    + relief * 0.5
                    + joy * 0.1
                    + annoyance * 0.5,
            )
            .clamp(Vec2::splat(-1.0), Vec2::splat(1.0)),
            brow_anger: (anger + pain * 0.7 - fear * 1.1 - shock * 0.3 + joy * 0.3)
                .clamp(-1.0, 1.0),
            lids: (1.0 + surprise * 0.4
                - pain * 0.85
                - lock * 0.38
                - effort * 0.4
                - joy * 0.25
                - tired * 0.2)
                .clamp(0.05, 1.4),
            squint: (pain * 0.9 + effort * 0.6 + lock * 0.7 + joy * 0.55).clamp(0.0, 1.0),
            gaze,
            pupil: (1.0 + fear * 0.55 + shock * 0.3 - lock * 0.4).clamp(0.5, 1.6),
            mouth_open: (shock * 0.5 + pain * 0.55 + panting * 0.45 + joy * 0.45 + fear * 0.12)
                .clamp(0.0, 1.0),
            mouth_width: (pain * 0.7 + joy * 0.8 + effort * 0.5 + fear * 0.3 - shock * 0.7)
                .clamp(-1.0, 1.0),
            smile: (joy * 0.76 + relief * 0.42 - pain * 0.7 - fear * 0.7 - annoyance * 0.8)
                .clamp(-1.0, 1.0),
            smirk: (lock * 0.8 * (1.0 - fear) - annoyance * 0.5).clamp(-1.0, 1.0),
            teeth: (effort * 0.50 + pain * 0.55 + (fear - 0.52).max(0.0) * 0.56).clamp(0.0, 1.0),
            head: Vec3::new(
                turn,
                -tired * 0.08 + if now.reloading || now.healing { -0.16 } else { 0.0 }
                    // Hunched, with the chin on the chest.
                    - if now.ducking { 0.1 } else { 0.0 },
                annoyance * 0.08 - joy * 0.06,
            ),
            shake: Vec3::ZERO,
            flush: (tired * 0.7 + pain * 0.4 + effort * 0.3).clamp(0.0, 1.0),
            pallor: ((1.0 - now.health).powi(2) * 0.7).clamp(0.0, 1.0),
            sweat: (fear * 1.1 + tired * 0.6 - 0.3).clamp(0.0, 1.0),
            blood: (1.0 - now.health).clamp(0.0, 1.0),
        }
    }

    fn ease_towards(&mut self, target: Expression, alive: bool, dt: f32) {
        let toward = |seconds: f32| 1.0 - (-dt / seconds).exp();
        let (eyes, quick, slow) = if alive {
            (toward(0.045), toward(0.07), toward(0.35))
        } else {
            (toward(0.25), toward(0.3), toward(0.35))
        };
        let s = &mut self.shown;
        s.gaze = s.gaze.lerp(target.gaze, eyes);
        s.brow_raise = s.brow_raise.lerp(target.brow_raise, quick);
        s.head = s
            .head
            .lerp(target.head, if alive { toward(0.12) } else { quick });
        s.shake = s.shake.lerp(target.shake, quick);
        for (value, goal, rate) in [
            (&mut s.brow_anger, target.brow_anger, quick),
            (&mut s.lids, target.lids, quick),
            (&mut s.squint, target.squint, quick),
            (&mut s.pupil, target.pupil, quick),
            (&mut s.mouth_open, target.mouth_open, quick),
            (&mut s.mouth_width, target.mouth_width, quick),
            (&mut s.smile, target.smile, quick),
            (&mut s.smirk, target.smirk, quick),
            (&mut s.teeth, target.teeth, quick),
            (&mut s.flush, target.flush, slow),
            (&mut s.pallor, target.pallor, slow),
            (&mut s.sweat, target.sweat, slow),
            (&mut s.blood, target.blood, slow),
        ] {
            *value += (goal - *value) * rate;
        }
    }
}

fn asleep(time: f32) -> Expression {
    let breath = (time * 1.5).sin();
    Expression {
        lids: 0.0,
        mouth_open: 0.06 + breath * 0.03,
        head: Vec3::new(0.05, -0.16 + breath * 0.012, 0.12),
        shake: Vec3::new(0.0, breath * 0.002, 0.0),
        ..Expression::default()
    }
}

fn dead(now: &Situation) -> Expression {
    Expression {
        brow_raise: Vec2::splat(0.1),
        lids: 0.12,
        gaze: Vec2::new(0.1, 0.5),
        pupil: 1.5,
        mouth_open: 0.3,
        mouth_width: -0.1,
        smile: -0.35,
        head: Vec3::new(0.12, -0.3, 0.38),
        shake: Vec3::new(0.0, -0.025, 0.0),
        pallor: 0.8,
        blood: 1.0 - now.health,
        ..Expression::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINE: Situation = Situation {
        alive: true,
        health: 1.0,
        breath: 1.0,
        speed: 0.0,
        reloading: false,
        ducking: false,
        healing: false,
        asleep: false,
        speaking: false,
        threat: None,
        interest: None,
    };

    fn settle(mood: &mut Mood, now: &Situation, seconds: f32) -> Expression {
        let mut shown = Expression::default();
        for _ in 0..(seconds * 60.0) as usize {
            shown = mood.update(now, 1.0 / 60.0);
        }
        shown
    }

    fn seeing(bearing: f32) -> Situation {
        let threat = Threat {
            bearing,
            distance: 10.0,
            on_target: false,
        };
        Situation {
            threat: Some(threat),
            ..FINE
        }
    }

    #[test]
    fn the_eyes_lead_the_head_when_acquiring_a_target() {
        let mut mood = Mood::default();
        let target = seeing(0.65);
        let first = mood.update(&target, 0.05);
        let settled = settle(&mut mood, &target, 0.6);
        assert!(first.gaze.x / settled.gaze.x > first.head.x / settled.head.x);
    }

    #[test]
    fn blinking_closes_quickly_and_recovers() {
        let mut mood = Mood {
            blink_in: 0.0,
            ..Mood::default()
        };
        let closed = mood.update(&FINE, BLINK * 0.34);
        let opening = mood.update(&FINE, BLINK * 0.33);
        let open = mood.update(&FINE, BLINK * 0.34);
        assert!(closed.lids < 0.01);
        assert!((0.4..0.6).contains(&opening.lids));
        assert!(open.lids > 0.99);
    }

    #[test]
    fn the_eyes_follow_the_enemy() {
        let left = settle(&mut Mood::default(), &seeing(0.5), 0.5).gaze.x;
        let right = settle(&mut Mood::default(), &seeing(-0.5), 0.5).gaze.x;
        let ahead = settle(&mut Mood::default(), &seeing(0.0), 0.5).gaze.x;
        assert!(
            left > 0.3 && right < -0.3 && ahead.abs() < 0.01,
            "{left} {right} {ahead}"
        );
    }

    #[test]
    fn the_eyes_return_to_something_interesting_but_not_when_in_danger() {
        let looks = |now: &Situation| {
            let mut mood = Mood::default();
            let gaze: Vec<f32> = (0..600)
                .map(|_| mood.update(now, 1.0 / 60.0).gaze.x)
                .collect();
            gaze.iter().filter(|x| **x < -0.3).count()
        };
        let interest = Some(-1.0);
        let calm = looks(&Situation { interest, ..FINE });
        assert!((150..450).contains(&calm), "{calm}");
        let in_danger = Situation {
            interest,
            ..seeing(0.5)
        };
        assert_eq!(looks(&in_danger), 0);
    }

    #[test]
    fn the_eyes_stay_shut_until_waking_up() {
        let asleep = Situation {
            asleep: true,
            ..FINE
        };
        let mut mood = Mood::default();
        assert!(settle(&mut mood, &asleep, 1.0).lids < 0.01);
        assert!(settle(&mut mood, &FINE, 0.5).lids > 0.9);
    }

    #[test]
    fn a_small_aiming_error_is_visible_in_the_eyes() {
        let gaze = settle(&mut Mood::default(), &seeing(0.1), 0.5).gaze.x;
        assert!(gaze > 0.12, "{gaze}");
    }

    #[test]
    fn an_enemy_behind_the_avatar_goes_unnoticed() {
        let mut mood = Mood::default();
        assert!(settle(&mut mood, &seeing(3.0), 0.5).gaze.x.abs() < 0.2);
    }

    #[test]
    fn being_on_target_looks_different() {
        let threat = Threat {
            bearing: 0.0,
            distance: 10.0,
            on_target: true,
        };
        let on = settle(
            &mut Mood::default(),
            &Situation {
                threat: Some(threat),
                ..FINE
            },
            0.5,
        );
        let off = settle(&mut Mood::default(), &seeing(0.0), 0.5);
        assert!(on.squint > off.squint + 0.4 && on.smirk > off.smirk + 0.3);
    }

    #[test]
    fn the_head_snaps_away_from_a_hit() {
        for (bearing, sign) in [(1.5, -1.0), (-1.5, 1.0)] {
            let mut mood = Mood::default();
            mood.react(Stimulus::Hurt {
                bearing,
                damage: 0.3,
            });
            let shown = mood.update(&FINE, 1.0 / 60.0);
            assert!(shown.head.x * sign > 0.1, "{bearing}: {}", shown.head.x);
        }
    }

    #[test]
    fn a_kill_brings_a_grin_that_fades() {
        let mut mood = Mood::default();
        mood.react(Stimulus::Kill);
        assert!(settle(&mut mood, &FINE, 0.3).smile > 0.6);
        assert!(settle(&mut mood, &FINE, 6.0).smile < 0.05);
    }

    #[test]
    fn a_dead_face_shuts_its_eyes_and_stops_reacting() {
        let mut mood = Mood::default();
        mood.react(Stimulus::Died);
        let shown = settle(
            &mut mood,
            &Situation {
                alive: false,
                health: 0.0,
                ..FINE
            },
            3.0,
        );
        assert!(shown.lids < 0.2 && shown.pallor > 0.7);
    }

    #[test]
    fn everything_at_once_stays_within_bounds() {
        let mut mood = Mood::default();
        let now = Situation {
            health: 0.05,
            breath: 0.0,
            speed: 1.6,
            ..seeing(0.3)
        };
        for i in 0..600 {
            for stimulus in [
                Stimulus::Fired(1.0),
                Stimulus::DryFire,
                Stimulus::Kill,
                Stimulus::Bump,
                Stimulus::Pickup,
            ] {
                if i % 7 == 0 {
                    mood.react(stimulus);
                }
            }
            let e = mood.update(&now, 1.0 / 60.0);
            assert!((0.0..=1.4).contains(&e.lids), "{e:?}");
            assert!((0.0..=1.0).contains(&e.mouth_open), "{e:?}");
            assert!(e.head.is_finite() && e.head.length() < 3.0, "{e:?}");
        }
    }
}
