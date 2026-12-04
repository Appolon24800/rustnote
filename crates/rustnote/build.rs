use std::path::PathBuf;

use slint_build::CompilerConfiguration;

fn main() {
    // The UI lives at the workspace root, shared with the live-preview tooling.
    let ui_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../ui")
        .canonicalize()
        .expect("ui directory next to the workspace root");

    let config = CompilerConfiguration::new()
        .with_style("material".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);
    slint_build::compile_with_config(ui_dir.join("app.slint"), config)
        .expect("Slint UI must compile");
    println!("cargo:rerun-if-changed={}", ui_dir.display());
}
