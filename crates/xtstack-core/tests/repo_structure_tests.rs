//! Keeps the repository easy to search: one file for each name, and no file too long to read at once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_LINES: usize = 900;
const SHARED_NAMES: [&str; 3] = ["lib.rs", "main.rs", "mod.rs"];

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with("target") {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

fn all_rust_files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    rust_files(&PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(".."), &mut found);
    assert!(found.len() > 100, "the crates folder was not found");
    found
}

#[test]
fn every_rust_file_name_is_unique() {
    let mut places: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in all_rust_files() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        places.entry(name).or_default().push(path);
    }
    places.retain(|name, paths| paths.len() > 1 && !SHARED_NAMES.contains(&name.as_str()) && name != "build.rs");
    assert!(places.is_empty(), "rename these files so that a search finds one: {places:#?}");
}

#[test]
fn no_rust_file_is_longer_than_the_limit() {
    let long: Vec<_> = all_rust_files()
        .into_iter()
        .map(|path| (std::fs::read_to_string(&path).unwrap().lines().count(), path))
        .filter(|(lines, _)| *lines > MAX_LINES)
        .collect();
    assert!(long.is_empty(), "split these files by feature (limit {MAX_LINES} lines): {long:#?}");
}
