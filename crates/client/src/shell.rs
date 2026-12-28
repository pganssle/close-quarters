//! Bindings to `web/shell.js`, which owns everything that is easier with the
//! DOM than with a renderer.

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// What the player is pressing. The object is reused between calls.
    pub type Controls;

    #[wasm_bindgen(method, getter)]
    pub fn x(this: &Controls) -> f32;
    #[wasm_bindgen(method, getter)]
    pub fn y(this: &Controls) -> f32;
    /// Radians to turn since the last call, left positive.
    #[wasm_bindgen(method, getter)]
    pub fn turn(this: &Controls) -> f32;
    #[wasm_bindgen(method, getter)]
    pub fn sprint(this: &Controls) -> bool;
    #[wasm_bindgen(method, getter)]
    pub fn fire(this: &Controls) -> bool;
    #[wasm_bindgen(method, getter)]
    pub fn reload(this: &Controls) -> bool;
    #[wasm_bindgen(method, getter)]
    pub fn jump(this: &Controls) -> bool;
    #[wasm_bindgen(method, getter)]
    pub fn duck(this: &Controls) -> bool;
    #[wasm_bindgen(method, getter)]
    pub fn heal(this: &Controls) -> bool;
    /// Weapon index, or -1.
    #[wasm_bindgen(method, getter)]
    pub fn select(this: &Controls) -> i32;

    #[wasm_bindgen(js_namespace = shell, js_name = takeControls)]
    pub fn take_controls() -> Controls;

    /// The name to join with, once per new connection.
    #[wasm_bindgen(js_namespace = shell, js_name = takeJoin)]
    pub fn take_join() -> Option<String>;
    #[wasm_bindgen(js_namespace = shell)]
    pub fn look() -> Vec<u8>;
    /// Whether the avatar designer is open.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn designing() -> bool;
    #[wasm_bindgen(js_namespace = shell)]
    /// `vital` messages arrive, and in order. The others may not.
    pub fn send(bytes: &[u8], vital: bool);
    /// The oldest unread message from the host.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn receive() -> Option<Vec<u8>>;
    #[wasm_bindgen(js_namespace = shell)]
    pub fn refused(reason: &str);
    /// The player has reached the end of the tutorial or of a mission.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn finished();

    #[wasm_bindgen(js_namespace = shell)]
    pub fn hud(state: &JsValue);
    #[wasm_bindgen(js_namespace = shell)]
    pub fn feed(killer: &str, weapon: &str, victim: &str, mine: bool);
    /// Describes a new map to the radar, one byte per tile: 0 floor, 1 wall,
    /// 2 crate.
    #[wasm_bindgen(js_namespace = shell, js_name = radarMap)]
    pub fn radar_map(columns: i32, tiles: &[u8]);
    /// Draws the radar around a position given in tiles. `blips` holds x, z,
    /// brightness and kind of each mark in turn: 0 enemy, 1 friend, 2 goal,
    /// 3 ammunition.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn radar(x: f32, z: f32, yaw: f32, blips: &[f32]);
    #[wasm_bindgen(js_namespace = shell)]
    pub fn announce(text: &str);

    /// Shows what someone says, for a number of seconds.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn say(speaker: &str, text: &str, seconds: f32);
    /// Speaks a line, from where the speaker is, or over the radio if that is
    /// unknown.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn speak(text: &str, woman: bool, left: Option<f32>, ahead: Option<f32>);
    #[wasm_bindgen(js_namespace = shell)]
    pub fn checkpoint();

    /// Plays a sound. `left` and `ahead` are metres from the avatar's ears.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn sound(name: &str, left: f32, ahead: f32, volume: f32);
    /// Plays a sound that comes out of a person.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn voice(name: &str, woman: bool, left: f32, ahead: f32, volume: f32);

    /// Name of an expression to hold, for looking at the face while working
    /// on it. Set with `?pose=` in the address.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn pose() -> Option<String>;
    /// Tells the page that the first frame has been drawn.
    #[wasm_bindgen(js_namespace = shell)]
    pub fn ready();
}

/// Builds a plain JavaScript object.
pub fn object<const N: usize>(fields: [(&str, JsValue); N]) -> JsValue {
    let object = js_sys::Object::new();
    for (key, value) in fields {
        js_sys::Reflect::set(&object, &key.into(), &value)
            .expect("setting a field on a fresh object cannot fail");
    }
    object.into()
}
