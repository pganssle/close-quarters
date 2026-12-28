//! What happens in the campaign, as data.
//!
//! A [`Mission`] puts a cast on a map and lists beats. A [`Beat`] is something
//! that happens once, as soon as all of its conditions hold. `world/stage.rs`
//! carries them out.

use crate::Weapon;

mod missions;
pub use missions::MISSIONS;

/// A tile of the map, as column and row.
pub type At = (i32, i32);

/// A rectangle of tiles, from its first to its last corner.
pub type Area = (At, At);

#[derive(Debug)]
pub struct Mission {
    pub title: &'static str,
    /// Which map it takes place on. See [`crate::Map::load`].
    pub map: usize,
    /// Where Vale starts out.
    pub start: At,
    /// What Vale looks at there.
    pub facing: At,
    /// Doorways that open or shut in the course of the mission, and whether
    /// they start out open.
    pub gates: &'static [(At, Gate, bool)],
    pub props: &'static [(Prop, At)],
    /// Overhead rails from one tile to another, on which sheets go round.
    pub rails: &'static [(At, At)],
    /// Machines that drown out every step while they run, after a bell.
    pub presses: Option<At>,
    /// The way that a truck takes, once it is told to drive.
    pub truck: &'static [At],
    /// Who carries stretchers: the one in front and the one behind.
    pub stretchers: &'static [(&'static str, &'static str)],
    /// How much of the damage from others Vale and friends take. Unlike in a
    /// match, a mistake costs more than a few points.
    pub mercy: f32,
    pub cast: &'static [Part],
    pub beats: &'static [Beat],
}

/// What shuts a doorway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Bars that roll down from the ceiling.
    Grille,
    Door,
    /// A boom at the height of a hip, which nobody gets past but everybody
    /// sees over.
    Barrier,
}

/// Things that are only there to be looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    /// Goes on the wall next to its tile, and lights up when it is the goal.
    Switch,
    Telephone,
    /// Hangs on a hook on the wall.
    Key,
    /// Where dispatch assigns wards.
    Switchboard,
    /// Lies on a desk.
    Register,
    /// Stands on the ground after it has been carried there.
    Stretcher,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Shoots at Vale and at friends.
    Hostile,
    /// On Vale's side.
    Friend,
    /// A friend whose gun hand belongs to the other side.
    Captive,
}

#[derive(Debug)]
pub struct Part {
    /// Also how beats refer to them.
    pub name: &'static str,
    pub side: Side,
    /// Where they are when they enter.
    pub at: At,
    /// Seed of their looks.
    pub look: u32,
    pub health: f32,
    pub weapon: Weapon,
    /// What their walking sounds like from afar, besides footsteps.
    pub noise: Option<&'static str>,
}

/// What someone in the cast is trying to do.
#[derive(Clone, Copy, Debug)]
pub enum Order {
    /// Look at Vale, and nothing else.
    Wait,
    /// Walk along a route at a pace from 0 to 1, and wait at its end.
    Go(&'static [At], f32),
    /// Keep a distance behind someone else.
    Follow(&'static str, f32),
    /// Find Vale and fight.
    Hunt,
    /// Goes after someone else in the cast, until the player intervenes.
    Attack(&'static str),
    /// Walk to a place, and fight whoever can be seen from there.
    Guard(At),
    /// Walk along a route and fight on the way.
    Storm(&'static [At]),
    /// Shoot at Vale, but say to which side of them first.
    Warn,
}

#[derive(Debug)]
pub struct Beat {
    /// How other beats refer to this one. Empty if none does.
    pub name: &'static str,
    pub when: &'static [When],
    pub then: &'static [Do],
}

#[derive(Debug)]
pub enum When {
    /// A beat has happened, this many seconds ago.
    After(&'static str, f32),
    /// Everything there was to say has been said.
    Quiet,
    /// Vale is in an area.
    In(Area),
    /// Vale is within so many metres of someone.
    Near(&'static str, f32),
    /// Someone is in an area, alive.
    There(&'static str, Area),
    /// The truck is in an area.
    Truck(Area),
    /// The player pulls the trigger while Vale's hand is on a control.
    Pressed,
    /// Someone has walked to the end of their route.
    Arrived(&'static str),
    Hurt(&'static str),
    Down(&'static str),
    Any(&'static [When]),
}

#[derive(Debug)]
pub enum Do {
    /// A line of conversation. Not repeated after a checkpoint is restored.
    Say(&'static str, &'static str),
    /// A line that Vale needs in order to act, so it is said every time, and
    /// before anything that is still waiting to be said. Replaces
    /// the previous one, if that has not been said yet.
    Call(&'static str, &'static str),
    /// Replaces the objective.
    Goal(&'static str, Goal),
    /// Someone in the cast shows up.
    Enter(&'static str, Order),
    Order(&'static str, Order),
    Open(&'static [At]),
    Shut(&'static [At]),
    /// Someone changes sides.
    Side(&'static str, Side),
    /// The truck sets off.
    Drive,
    /// In an area, the trigger does something else, which this describes.
    Control(&'static str, Area),
    /// The trigger is a trigger again.
    NoControl,
    /// Vale lowers the weapon for good.
    Lower,
    /// Vale is no longer controlled by the player, and takes a few steps
    /// towards a place.
    Release(At),
    /// Someone shoots, and hits the wall over Vale's head.
    ShootOver(&'static str),
    /// At a place on the map, or in Vale's ear.
    Sound(&'static str, Option<At>),
    /// A sound that someone makes.
    SoundOf(&'static str, &'static str),
    /// Makes a sound over and over, so many seconds apart.
    Repeat(&'static str, At, f32),
    /// Ends that.
    Hush,
    /// Vale loses or regains the connection to dispatch, which cuts off
    /// whoever is speaking.
    Radio(bool),
    /// From here on, failing leads back to this moment. Dying still leads back
    /// to the beginning.
    Checkpoint,
    Fail(&'static str),
    Win,
}

#[derive(Clone, Copy, Debug)]
pub enum Goal {
    Nowhere,
    At(At),
    Someone(&'static str),
}

impl Mission {
    pub fn part(&self, name: &str) -> usize {
        self.cast
            .iter()
            .position(|part| part.name == name)
            .unwrap_or_else(|| panic!("{}: nobody is called {name}", self.title))
    }

    pub fn beat(&self, name: &str) -> usize {
        self.beats
            .iter()
            .position(|beat| beat.name == name)
            .unwrap_or_else(|| panic!("{}: no beat is called {name}", self.title))
    }
}

/// How long a line stays up, in seconds. Long enough to read it while looking
/// at something else.
pub fn reading_time(text: &str) -> f32 {
    (1.3 + text.chars().count() as f32 * 0.06).clamp(1.6, 6.5)
}

#[cfg(test)]
mod tests;
