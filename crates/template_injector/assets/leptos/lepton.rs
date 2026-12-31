//! What the page calls in JavaScript: Lepton's SDK, and the channel the core publishes to.

use wasm_bindgen::prelude::*;

// The SDK, found through the import map in `index.html`.
#[wasm_bindgen(module = "@lepton-desk/api/core")]
extern "C" {
    /// Runs a command of the core and gives its result, a `Uint8Array`:
    /// `invoke("app.name", Vec::new()).await`. The command must be under `permissions` in
    /// `lepton.config.json`.
    #[wasm_bindgen(catch)]
    #[allow(
        dead_code,
        reason = "yours to call; the starting screen has no command"
    )]
    pub async fn invoke(command: &str, args: Vec<u8>) -> Result<JsValue, JsValue>;
}

#[wasm_bindgen(module = "/src/lepton.js")]
extern "C" {
    /// Calls `listener` with every reading the core publishes.
    #[wasm_bindgen(js_namespace = measures)]
    pub fn subscribe(listener: &Closure<dyn FnMut(JsValue)>) -> JsValue;
}

#[wasm_bindgen(module = "/src/measures.js")]
extern "C" {
    /// One line of the table, as `measures.js` words it.
    pub type Row;

    #[wasm_bindgen(method, getter)]
    pub fn label(this: &Row) -> String;
    #[wasm_bindgen(method, getter)]
    pub fn value(this: &Row) -> String;
    #[wasm_bindgen(method, getter)]
    pub fn exact(this: &Row) -> String;
    #[wasm_bindgen(method, getter)]
    pub fn trend(this: &Row) -> Option<String>;

    pub fn rows(reading: &JsValue, previous: &JsValue) -> Vec<Row>;

    #[wasm_bindgen(js_name = exceedsTolerance)]
    pub fn exceeds_tolerance(reading: &JsValue) -> bool;
}
