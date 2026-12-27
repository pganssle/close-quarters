//! The avatar's face: what it feels, and the shape that gives it.
//!
//! The face is the player's only view of the game, so every expression here is
//! also a piece of information. [`Mood`] turns events and circumstances into an
//! [`Expression`]; [`geometry`] turns an expression and a [`Look`] into meshes.
//!
//! Face space: metres, origin at the middle of the head, y up, the face looks
//! along +z. The avatar's left is +x, which a viewer sees on their right.

pub mod geometry;
mod look;
mod mood;

pub use look::{Hair, Look};
pub use mood::{Expression, Mood, PERIPHERY, Situation, Stimulus, Threat};
