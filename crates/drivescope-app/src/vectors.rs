//! The recorded answers of the JavaScript interface (`test/tools/ui-vectors.js`), for the tests.
use serde_json::Value;

pub fn ui() -> Value {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/vectors/ui.json");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}
/// Equal to the precision both languages share.
pub fn close(a: f64, b: &Value) -> bool {
    b.as_f64().is_some_and(|b| (a - b).abs() <= 1e-9 * b.abs().max(1.0))
}
