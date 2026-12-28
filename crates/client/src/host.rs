//! Lets the page run a match, for itself and for the players connected to it.

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Host(sim::Host);

#[wasm_bindgen]
impl Host {
    /// `players` is how many the match is filled up to with bots.
    #[wasm_bindgen(constructor)]
    pub fn new(map: usize, players: usize, minutes: f32, seed: u32) -> Self {
        Self(sim::Host::new(sim::world::Config {
            fill_to: players,
            match_seconds: minutes * 60.0,
            first_map: map,
            seed: seed.into(),
        }))
    }

    /// The tutorial, for one player.
    pub fn tutorial(seed: u32) -> Self {
        Self(sim::Host::tutorial(seed.into()))
    }

    /// A mission of the campaign, counting from zero.
    pub fn mission(number: usize, seed: u32) -> Self {
        Self(sim::Host::mission(number, seed.into()))
    }

    /// The titles of the missions there are.
    pub fn missions() -> Vec<String> {
        let titles = sim::campaign::MISSIONS.iter().map(|m| m.title.to_owned());
        titles.collect()
    }

    pub fn receive(&mut self, connection: u32, bytes: &[u8]) {
        self.0.receive(connection, bytes);
    }

    pub fn disconnect(&mut self, connection: u32) {
        self.0.disconnect(connection);
    }

    /// Lets time pass. Returns messages as `[connection, bytes, vital]`. They
    /// are not delivered from here, because a delivery may call back into the
    /// host while it is still borrowed.
    pub fn advance(&mut self, seconds: f32) -> js_sys::Array {
        self.0
            .advance(seconds)
            .into_iter()
            .map(|parcel| {
                let bytes = js_sys::Uint8Array::from(parcel.bytes.as_slice());
                js_sys::Array::of3(&parcel.to.into(), &bytes, &parcel.vital.into())
            })
            .collect()
    }
}
