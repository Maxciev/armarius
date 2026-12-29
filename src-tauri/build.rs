use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The words the library in a browser says (`served/pages.rs`), out of all those of the window:
/// those of `served.web`, and those the window has already.
const WORDS: [&str; 33] = [
    "book.files",
    "book.formPublished",
    "book.formSummary",
    "book.publisher",
    "errors.noLibrary",
    "errors.searchNotReady",
    "library.noMatch",
    "library.sort.added",
    "library.sort.author",
    "library.sort.title",
    "nav.library",
    "nav.series",
    "nav.tags",
    "reading.back",
    "reading.contents",
    "reading.failed",
    "reading.failedHint",
    "reading.larger",
    "reading.nextPage",
    "reading.noContents",
    "reading.opening",
    "reading.pageOf",
    "reading.paper",
    "reading.papers.cream",
    "reading.papers.eink",
    "reading.papers.night",
    "reading.previousPage",
    "reading.read",
    "reading.smaller",
    "search.label",
    "search.placeholder",
    "served.web",
    "sort.seriesNumber",
];

/// Writes these words, language by language, for the program to hold them. A word that English does
/// not have stops the build: one renamed for the window is renamed here too.
fn words() {
    let folder = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo")).join("../src/locales");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut all: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for entry in std::fs::read_dir(&folder).expect("the window's languages are in src/locales").flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            all.insert(path.file_stem().expect("a name").to_string_lossy().into_owned(), those_of(&path));
        }
    }
    for word in WORDS {
        let there = all.get("en").is_some_and(|english| english.keys().any(|key| key == word || key.starts_with(&format!("{word}."))));
        assert!(there, "src/locales/en.json has no \"{word}\", which the library in a browser says (src-tauri/build.rs)");
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo")).join("words.json");
    std::fs::write(out, serde_json::to_vec(&all).expect("words")).expect("the words could not be written");
}

fn those_of(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let whole: serde_json::Value = serde_json::from_slice(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut out = BTreeMap::new();
    for word in WORDS {
        match word.split('.').try_fold(&whole, |inside, name| inside.get(name)) {
            Some(serde_json::Value::String(said)) => drop(out.insert(word.to_string(), said.clone())),
            Some(serde_json::Value::Object(several)) => out.extend(several.iter().filter_map(|(name, said)| Some((format!("{word}.{name}"), said.as_str()?.to_string())))),
            _ => {}
        }
    }
    out
}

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
    words();
    tauri_build::try_build(attributes).expect("the build of Armarius's resources failed");
}
