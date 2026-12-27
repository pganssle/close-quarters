//! Tells the page about looks.

use face::{Look, RANDOM};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_name = randomLook)]
pub fn random_look(seed: u32) -> Vec<u8> {
    let mut bytes = [0; 14];
    bytes[0] = RANDOM;
    bytes[1..5].copy_from_slice(&seed.to_le_bytes());
    Look::from_bytes(bytes).to_bytes().to_vec()
}
