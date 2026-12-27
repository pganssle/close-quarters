//! Tells the page what there is to choose from in the avatar designer.

use crate::shell::object;
use face::{Look, Options, RANDOM};
use wasm_bindgen::prelude::*;

/// A list of `{name, group, options}`, one for each byte of a look. An option
/// is a name, a number, or a colour like `#aabbcc`.
#[wasm_bindgen]
pub fn wardrobe() -> js_sys::Array {
    Look::CHOICES
        .iter()
        .map(|choice| {
            let options: js_sys::Array = match choice.options {
                Options::Named(names) => names.iter().map(|name| JsValue::from(*name)).collect(),
                Options::Numbered(count) => (1..=count).map(JsValue::from).collect(),
                Options::Colors(colors) => colors
                    .iter()
                    .map(|color| JsValue::from(format!("#{color:06x}")))
                    .collect(),
            };
            object([
                ("name", choice.name.into()),
                ("group", choice.group.into()),
                ("options", options.into()),
            ])
        })
        .collect()
}

#[wasm_bindgen(js_name = randomLook)]
pub fn random_look(seed: u32) -> Vec<u8> {
    let mut bytes = [0; 14];
    bytes[0] = RANDOM;
    bytes[1..5].copy_from_slice(&seed.to_le_bytes());
    Look::from_bytes(bytes).to_bytes().to_vec()
}
