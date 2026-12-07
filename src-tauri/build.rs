fn main() {
    let mut attributes = tauri_build::Attributes::new();
    // On Windows, Tauri's code asks for the system's Common Controls 6, which a program has only
    // when its manifest says so. tauri-build puts the manifest in Armarius alone; the linker gives
    // it here to every program built from this folder, the tests included, which go through the
    // commands with Tauri's test double and would not start without it. The manifest is Tauri's
    // own, unchanged (`windows-app-manifest.xml`).
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") {
        attributes = attributes.windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo")).join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
    tauri_build::try_build(attributes).expect("the build of Armarius's resources failed");
}
