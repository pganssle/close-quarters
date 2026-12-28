//! The browser client: draws the avatar's face and whatever is behind it.
//!
//! The page around the canvas (HUD, menu, sound, input, connections) lives in
//! `web/shell.js`; see [`shell`] for the boundary.

mod air;
mod assets;
mod avatar;
mod game;
mod host;
mod others;
mod people;
mod props;
mod scenery;
mod shell;
mod wardrobe;

use bevy::{
    prelude::*,
    window::{WindowResizeConstraints, WindowResolution},
};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                canvas: Some("#game".to_owned()),
                fit_canvas_to_parent: true,
                // The page handles its own keys and mouse.
                prevent_default_event_handling: false,
                resolution: WindowResolution::new(1280, 720),
                // Slow phones draw a small picture, which the page enlarges.
                resize_constraints: WindowResizeConstraints {
                    min_width: 1.0,
                    min_height: 1.0,
                    ..default()
                },
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::BLACK))
        .init_resource::<game::Game>()
        .add_systems(
            Startup,
            (
                people::setup,
                scenery::load,
                scenery::setup,
                air::setup,
                avatar::setup,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                game::receive,
                game::send,
                scenery::rebuild,
                air::change,
                scenery::show_pickups,
                scenery::show_drops,
                scenery::show_gate,
                props::carry,
                props::move_sheets,
                props::drive,
                others::update,
                avatar::update,
                props::fold_camera,
                air::update,
                game::radar,
                game::report,
            )
                .chain(),
        )
        .run();
}
