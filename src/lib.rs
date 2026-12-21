pub mod ast;
pub mod eval;
pub mod parser;
pub mod span;
pub mod value;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn run(source: &str) -> String {
    serde_json::to_string(&eval::run_with_trace(source)).unwrap_or_else(|error| {
        format!(
            "{{\"value\":null,\"output\":[],\"error\":\"serialization failed: {error}\",\"trace\":[]}}"
        )
    })
}
