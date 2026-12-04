fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let ui = std::path::Path::new(&manifest_dir)
        .join("../../ui/app.slint")
        .canonicalize()
        .expect("ui/app.slint must exist");
    slint_build::compile(ui.to_str().expect("utf8 ui path")).expect("slint ui compilation failed");
}
