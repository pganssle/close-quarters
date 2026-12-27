//! The avatar's face: what it feels, and the shape that gives it.
//!
//! The face is the player's only view of the game, so every expression here is
//! also a piece of information. [`Mood`] turns events and circumstances into an
//! [`Expression`]; [`model`] turns an expression and a [`Look`] into meshes.
//!
//! Face space: metres, origin at the middle of the head, y up, the face looks
//! along +z. The avatar's left is +x, which a viewer sees on their right.

mod look;
pub mod model;
mod mood;

pub use look::{Look, LookBytes, Options, RANDOM};
pub use mood::{Expression, Mood, PERIPHERY, Situation, Stimulus, Threat};
