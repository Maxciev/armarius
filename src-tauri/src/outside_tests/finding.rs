//! The filter "On a reader" of the search (`folder::find`), and shelves whose file is damaged
//! (`folder::shelves`): what the audit's "The Rust written that day" left without a test.

use super::{Made, library_of, scratch};
use crate::folder::find::{Filters, NO_READER, find};
use crate::folder::shelves;
use crate::library;
use std::fs;
use std::path::Path;

/// Four books, by their card's id; the library opened once, so that its index is built.
fn four_books(root: &Path) -> (std::path::PathBuf, std::path::PathBuf, Vec<(String, i64)>) {
    let made = |id, title| Made { id, title, author: "Tove Jansson", cover: None };
    let (folder, data) =
        library_of(root, &[made("card-1", "Comet in Moominland"), made("card-2", "Finn Family Moomintroll"), made("card-3", "Moominsummer Madness"), made("card-4", "Moominland Midwinter")]);
    assert_eq!(library::load(&data).unwrap().unwrap().books, 4);
    let ids = crate::folder::index::load(&data).unwrap().iter().map(|b| (b.uuid.clone().unwrap(), b.id)).collect();
    (folder, data, ids)
}

fn id(ids: &[(String, i64)], card: &str) -> i64 {
    ids.iter().find(|(uuid, _)| uuid == card).unwrap().1
}

/// What the library remembers of a reader, as `device::shelf::remember` writes it.
fn reader(folder: &Path, key: &str, name: &str, books: &[&str]) {
    let dir = folder.join(".armarius/readers");
    fs::create_dir_all(&dir).unwrap();
    let remembered = serde_json::json!({ "key": key, "name": name, "profile": "kobo", "seenAt": "2026-12-01T10:00:00Z", "books": books });
    fs::write(dir.join(format!("{key}.json")), serde_json::to_vec(&remembered).unwrap()).unwrap();
}

fn on(data: &Path, folder: &Path, reader: &str) -> Vec<i64> {
    let filters = Filters { reader: Some(reader.into()), ..Default::default() };
    let mut ids = find(data, Some(folder), "", &filters, 0).unwrap().ids;
    ids.sort();
    ids
}

#[test]
fn the_filter_by_reader_shows_what_each_reader_holds_and_what_none_does() {
    let root = scratch("readers");
    let (folder, data, ids) = four_books(&root);
    reader(&folder, "kobo-1", "Léa's Kobo", &["card-1", "card-2"]);
    // a book on two readers, and one the library no longer has
    reader(&folder, "kindle-1", "Kindle", &["card-2", "card-gone"]);
    let mut expected = vec![id(&ids, "card-1"), id(&ids, "card-2")];
    expected.sort();
    assert_eq!(on(&data, &folder, "kobo-1"), expected);
    assert_eq!(on(&data, &folder, "kindle-1"), [id(&ids, "card-2")]);
    // "On no reader"
    let mut none = vec![id(&ids, "card-3"), id(&ids, "card-4")];
    none.sort();
    assert_eq!(on(&data, &folder, NO_READER), none);
    // a reader not known holds nothing; the filter and what is typed both hold
    assert!(on(&data, &folder, "unknown").is_empty());
    let typed = find(&data, Some(&folder), "comet", &Filters { reader: Some("kobo-1".into()), ..Default::default() }, 0).unwrap().ids;
    assert_eq!(typed, [id(&ids, "card-1")]);
    // a reader's file damaged hides that reader only
    fs::write(folder.join(".armarius/readers/kindle-1.json"), b"{\"key\": \"kindle-1\", \"books\": [").unwrap();
    assert_eq!(on(&data, &folder, "kobo-1"), expected);
    assert!(on(&data, &folder, "kindle-1").is_empty());
    crate::folder::index::close(&data);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_damaged_shelf_file_hides_that_shelf_alone() {
    let root = scratch("shelves");
    let (folder, data, ids) = four_books(&root);
    let summer = shelves::create(&folder, &data, "Summer", None, &[id(&ids, "card-3")], 0).unwrap();
    let winter = shelves::create(&folder, &data, "Winter", None, &[id(&ids, "card-4")], 0).unwrap();
    let file = folder.join(".armarius/shelves").join(format!("{}.json", winter.id));
    assert!(file.is_file(), "a shelf is one file in the library");
    // the file cut short, as a drive pulled out while writing could leave it
    let bytes = fs::read(&file).unwrap();
    fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    let listed = shelves::list(&folder, &data, 0).unwrap();
    assert_eq!(listed.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Summer"]);
    assert_eq!(listed[0].books, [id(&ids, "card-3")]);
    // what is asked of the damaged one says it is not there; the file is left for the user
    assert_eq!(shelves::put(&folder, &data, &winter.id, &[id(&ids, "card-1")], true, 0).unwrap_err().code, "shelfMissing");
    assert_eq!(fs::read(&file).unwrap(), &bytes[..bytes.len() / 2]);
    // the other one still takes books
    assert_eq!(shelves::put(&folder, &data, &summer.id, &[id(&ids, "card-1")], true, 0).unwrap().books.len(), 2);
    crate::folder::index::close(&data);
    let _ = fs::remove_dir_all(&root);
}
