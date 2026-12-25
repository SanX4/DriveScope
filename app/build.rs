fn main() {
    slint_build::compile("ui/main.slint").expect("the interface did not compile");
    // The icon, the version shown in Explorer, and the manifest.
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!("VERSION_NUMBERS={},0", version.split('-').next().unwrap_or(version).replace('.', ","));
    let text = format!("VERSION_TEXT=\"{version}\"");
    embed_resource::compile("windows/app.rc", [numbers.as_str(), text.as_str()]).manifest_required().expect("the Windows resources did not compile");
}
