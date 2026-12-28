//! Messages between players and the host, encoded with postcard.

use crate::weapon::{Slot, Weapon};
use glam::Vec2;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// How a player looks. Only the client knows what the bytes stand for, except
/// that a first byte of 255 asks for random looks made from the others.
pub type Look = [u8; 14];

/// Bumped whenever a message changes shape, so that two browsers holding
/// different versions of the page find out instead of misreading bytes.
pub const VERSION: u16 = 8;

pub const MAX_NAME_CHARS: usize = 16;

pub type PlayerId = u16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Input {
    /// Sideways (x, right positive) and forward (y) movement, each -1..1.
    pub walk: Vec2,
    pub yaw: f32,
    pub sprint: bool,
    pub fire: bool,
    pub reload: bool,
    pub jump: bool,
    pub duck: bool,
    /// Use a med pack.
    pub heal: bool,
    pub select: Option<Weapon>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMsg {
    Join {
        version: u16,
        name: String,
        look: Look,
    },
    /// What the player holds. These may get lost, or overtake each other.
    Input {
        /// Goes up with every message.
        number: u32,
        input: Input,
        /// Whether the trigger was pulled just now. Such a message has to
        /// arrive, like all that contain a press.
        clicked: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::large_enum_variant,
    reason = "nearly all of them are snapshots"
)]
pub enum ServerMsg {
    Welcome {
        you: PlayerId,
    },
    /// The host cannot accept this client. The text is shown to the player.
    Refused(String),
    /// A match has started. Also sent straight after `Welcome`.
    MatchStarted {
        map: usize,
        /// Counts the matches that this host has run.
        number: u32,
    },
    Snapshot(Snapshot),
}

/// Everything a client needs to draw one moment. Sent whole every time: with a
/// dozen players on a LAN, deltas would only add ways to get out of sync.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The match that this is about.
    pub match_number: u32,
    /// Goes up with every snapshot. They may overtake each other.
    pub tick: u32,
    /// Seconds until the match (or the intermission) ends.
    pub time_left: f32,
    pub intermission: bool,
    pub players: Vec<PlayerView>,
    /// Which of the map's pickups are currently there.
    pub pickups: Vec<bool>,
    /// Where the dead have left their ammunition.
    pub drops: Vec<Vec2>,
    /// Which of the map's gates are open.
    pub gates: Vec<bool>,
    /// What happened since the previous snapshot.
    pub events: Vec<Event>,
    /// Details only the receiving player gets.
    pub own: Own,
    /// Only in the campaign.
    pub scene: Option<Scene>,
}

/// How a mission of the campaign stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub objective: String,
    /// Where the objective is.
    pub goal: Option<Vec2>,
    pub friends: Vec<PlayerId>,
    /// Friends who shoot at the player against their will.
    pub captives: Vec<PlayerId>,
    /// Whether dispatch can be reached.
    pub radio: bool,
    /// Whether machines drown out steps.
    pub loud: bool,
    /// What the trigger does instead of shooting, if anything.
    pub control: Option<String>,
    /// Whether Vale has put the weapon away.
    pub lowered: bool,
    /// Whether Vale moves without the player.
    pub released: bool,
    /// Where the truck is, if there is one.
    pub truck: Option<Vec2>,
    /// Seconds that the mission has been going on.
    pub clock: f32,
    /// Why the last checkpoint is about to be restored, if there is more to
    /// say than that the player died.
    pub failure: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub slots: [Slot; 4],
    /// Progress of the current reload, 0..1.
    pub reloading: Option<f32>,
    /// Seconds until respawn, when dead.
    pub respawn: Option<f32>,
    pub sprint: f32,
    pub medpacks: u8,
    /// Progress of using a med pack, 0..1.
    pub healing: Option<f32>,
    /// The number of the last input that arrived, and how long ago in seconds.
    pub heard: u32,
    pub heard_ago: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerView {
    pub id: PlayerId,
    pub name: String,
    pub look: Look,
    pub bot: bool,
    pub pos: Vec2,
    /// Of the feet above the floor.
    pub height: f32,
    /// 0 standing, 1 fully ducked.
    pub duck: f32,
    pub yaw: f32,
    pub health: f32,
    pub weapon: Weapon,
    /// Using a med pack.
    pub healing: bool,
    pub kills: u16,
    pub deaths: u16,
}

impl PlayerView {
    pub fn alive(&self) -> bool {
        self.health > 0.0
    }

    /// How the player it belongs to moves on from here.
    pub fn body(&self, own: &Own) -> crate::walk::Body {
        crate::walk::Body {
            pos: self.pos,
            height: self.height,
            rise: 0.0,
            duck: self.duck,
            sprint: own.sprint,
            winded: false,
        }
    }

    pub fn stand(&self) -> crate::Stand {
        crate::Stand {
            pos: self.pos,
            height: self.height,
            duck: self.duck,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Shot {
        by: PlayerId,
        weapon: Weapon,
        from: Vec2,
        /// Where each pellet stopped.
        ends: Vec<Vec2>,
    },
    /// Trigger pulled on an empty magazine with nothing left to load.
    DryFire {
        by: PlayerId,
    },
    Reload {
        by: PlayerId,
    },
    Hurt {
        victim: PlayerId,
        by: PlayerId,
        damage: f32,
        /// Where the attacker stood.
        from: Vec2,
    },
    Killed {
        victim: PlayerId,
        by: PlayerId,
        weapon: Weapon,
    },
    Pickup {
        by: PlayerId,
        index: usize,
    },
    /// Took ammunition from the dead.
    Scavenged {
        by: PlayerId,
        rounds: u16,
    },
    /// Reached the end of the tutorial or of a mission.
    Finished {
        who: PlayerId,
    },
    /// Someone speaks. Shown for a number of seconds.
    Said {
        speaker: String,
        text: String,
        seconds: f32,
    },
    /// A sound that nothing else explains, in the player's ear or somewhere.
    Sound {
        name: String,
        at: Option<Vec2>,
    },
    /// Failing leads back to here from now on.
    Checkpoint,
    /// Walked into something hard enough to notice.
    Bump {
        by: PlayerId,
    },
    Jumped {
        by: PlayerId,
    },
    Landed {
        by: PlayerId,
    },
    /// Started to use a med pack.
    Healing {
        by: PlayerId,
    },
    Healed {
        by: PlayerId,
    },
    /// The client owns its yaw, so it has to adopt this one.
    Spawned {
        who: PlayerId,
        yaw: f32,
    },
}

pub fn encode<T: Serialize>(msg: &T) -> Vec<u8> {
    postcard::to_stdvec(msg).expect("protocol messages contain only encodable types")
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, postcard::Error> {
    postcard::from_bytes(bytes)
}

/// Makes a player-supplied name safe to show: no control characters, no
/// surrounding space, bounded length, never empty.
pub fn clean_name(name: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).collect();
    let cleaned: String = cleaned.trim().chars().take(MAX_NAME_CHARS).collect();
    if cleaned.is_empty() {
        "Nobody".to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip() {
        let msg = ClientMsg::Input {
            number: 4,
            clicked: true,
            input: Input {
                walk: Vec2::new(-1.0, 0.5),
                yaw: 1.25,
                sprint: true,
                fire: false,
                reload: true,
                jump: true,
                duck: true,
                heal: false,
                select: Some(Weapon::Rifle),
            },
        };
        assert_eq!(decode::<ClientMsg>(&encode(&msg)).unwrap(), msg);
    }

    #[test]
    fn garbage_is_an_error_rather_than_a_panic() {
        assert!(decode::<ClientMsg>(&[0xff; 7]).is_err());
        assert!(decode::<ClientMsg>(&[]).is_err());
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Ann\n "), "Ann");
        assert_eq!(clean_name("\t \u{7}"), "Nobody");
        assert_eq!(clean_name(&"é".repeat(40)).chars().count(), MAX_NAME_CHARS);
    }
}
