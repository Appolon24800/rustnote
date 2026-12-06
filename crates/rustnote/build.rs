use std::path::PathBuf;

use slint_build::{CompilerConfiguration, EmbedResourcesKind};

fn main() {
    // The UI lives at the workspace root, shared with the live-preview tooling.
    let ui_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../ui")
        .canonicalize()
        .expect("ui directory next to the workspace root");

    // The desktop build renders with the software renderer, which needs
    // images and fonts pre-decoded at compile time. Skia, the renderer on
    // Android, decodes at run time and cannot load resources embedded that
    // way: there the font is embedded as a file.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");
    let embed = if target_os == "android" {
        EmbedResourcesKind::EmbedFiles
    } else {
        EmbedResourcesKind::EmbedForSoftwareRenderer
    };

    let config = CompilerConfiguration::new()
        .with_style("material".into())
        .embed_resources(embed);
    slint_build::compile_with_config(ui_dir.join("app.slint"), config)
        .expect("Slint UI must compile");
    // A directory is watched through its own time unless the path ends with
    // a slash, which makes cargo scan it. The files of the interface change
    // without a file being added, so it is scanned.
    println!("cargo:rerun-if-changed={}/", ui_dir.display());
}
