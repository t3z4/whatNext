//! Filesystem edge cases for sticker packs on disk, through
//! the public API only: the shapes a hand-copied pack folder
//! can actually arrive in.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use stickers::{ensure_default_pack, list_packs};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_root(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "whatNext-sticker-edges-{}-{n}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir root");
    dir
}

fn pack_dir(root: &PathBuf, dir_name: &str, declared: Option<&str>) -> PathBuf {
    let dir = root.join(dir_name);
    std::fs::create_dir_all(&dir).expect("mkdir pack");
    if let Some(name) = declared {
        std::fs::write(dir.join("name.txt"), name).expect("name file");
    }
    dir
}

#[test]
fn a_missing_root_lists_no_packs_and_a_file_root_errors() {
    let root = temp_root("missing");
    let missing = root.join("does-not-exist");
    assert_eq!(list_packs(&missing).expect("missing root"), Vec::new());

    let file_root = root.join("a-file");
    std::fs::write(&file_root, b"not a directory").expect("file root");
    assert!(list_packs(&file_root).is_err(), "a file is not a pack root");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn blank_or_missing_name_files_fall_back_to_the_directory_name() {
    let root = temp_root("names");
    pack_dir(&root, "blank-name", Some("  \n\t "));
    pack_dir(&root, "no-name-file", None);
    let declared = pack_dir(&root, "folder-name", Some("  Declared Name \n"));
    std::fs::write(declared.join("one.png"), b"png").expect("sticker");

    let packs = list_packs(&root).expect("list");
    let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Declared Name", "blank-name", "no-name-file"]);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn png_extensions_match_case_insensitively_and_sort_by_path() {
    let root = temp_root("extensions");
    let dir = pack_dir(&root, "mixed", Some("Mixed"));
    for file in ["b.PNG", "a.Png", "c.png", "d.jpg", "e.png.txt", "noext"] {
        std::fs::write(dir.join(file), b"x").expect("sticker file");
    }
    // A nested folder is not a sticker, whatever its name.
    std::fs::create_dir_all(dir.join("nested.png")).expect("nested dir");

    let packs = list_packs(&root).expect("list");
    assert_eq!(packs.len(), 1);
    let files: Vec<String> = packs[0]
        .stickers
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert_eq!(files, ["a.Png", "b.PNG", "c.png"]);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn loose_files_and_empty_packs_list_without_inventing_stickers() {
    let root = temp_root("loose");
    std::fs::write(root.join("loose.png"), b"x").expect("loose file");
    pack_dir(&root, "empty-pack", Some("Empty"));
    pack_dir(&root, "zeta", Some("Zeta"));
    pack_dir(&root, "alpha", Some("Alpha"));

    let packs = list_packs(&root).expect("list");
    let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Empty", "Zeta"], "packs sort by display name");
    assert!(packs.iter().all(|p| p.stickers.is_empty()));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn an_interrupted_default_pack_is_completed_not_duplicated() {
    let root = temp_root("interrupted");
    // A first run that died after naming the pack and writing
    // two of the six faces.
    let dir = pack_dir(&root, "whatnext-faces", Some("whatNext Faces"));
    std::fs::write(dir.join("face-0.png"), b"kept").expect("face 0");
    std::fs::write(dir.join("face-3.png"), b"kept").expect("face 3");

    let ensured = ensure_default_pack(&root).expect("ensure");
    assert_eq!(ensured, dir);
    let packs = list_packs(&root).expect("list");
    assert_eq!(packs.len(), 1, "no second default pack appears");
    assert_eq!(packs[0].stickers.len(), 6);
    // Faces that were already there are left untouched.
    assert_eq!(std::fs::read(dir.join("face-0.png")).expect("read"), b"kept");
    // Seeded faces are real PNGs.
    let seeded = std::fs::read(dir.join("face-1.png")).expect("read seeded");
    assert_eq!(&seeded[..8], b"\x89PNG\r\n\x1a\n");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn the_default_pack_seeds_into_a_root_that_does_not_exist_yet() {
    let root = temp_root("fresh");
    let nested = root.join("stickers");
    let dir = ensure_default_pack(&nested).expect("ensure");
    assert!(dir.starts_with(&nested));
    let packs = list_packs(&nested).expect("list");
    assert_eq!(packs.len(), 1);
    assert_eq!(packs[0].name, "whatNext Faces");
    assert_eq!(packs[0].stickers.len(), 6);
    std::fs::remove_dir_all(&root).ok();
}
