//! The recorded answers the tests compare with. They come from the interface of versions 1.4 to 1.7.
use serde_json::Value;

pub fn ui() -> Value {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors/ui.json");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}
/// Equal, but for the last digits of a fraction.
pub fn close(a: f64, b: &Value) -> bool {
    b.as_f64().is_some_and(|b| (a - b).abs() <= 1e-9 * b.abs().max(1.0))
}
