//! The reading of a calibre database (`calibre.rs`): what Armarius takes from `metadata.db`, as
//! calibre writes it, when a calibre library is opened or taken in. Asked of a database made here
//! with calibre's tables (`folder::create::tests::calibre_library`), with what a real one holds
//! besides: several authors, a series column of its own, a rating of none.

use super::scratch;
use crate::calibre::{self, CustomSeries};
use crate::folder::adopt::adopt;
use crate::folder::create::tests::calibre_library;
use rusqlite::Connection;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// The made-up library, and what a real one has besides.
fn richer_library(root: &Path) {
    calibre_library(root);
    Connection::open(root.join("metadata.db"))
        .unwrap()
        .execute_batch(
            "-- calibre writes a comma inside a name as a bar
             INSERT INTO authors VALUES (2, 'Gaiman| Neil');
             INSERT INTO books_authors_link (book, author) VALUES (9, 2);
             -- a rating of none, and a summary of blanks
             INSERT INTO ratings VALUES (2, 0);
             INSERT INTO books_ratings_link (book, rating) VALUES (8, 2);
             INSERT INTO comments (book, text) VALUES (8, '   ');
             -- a series column of the user's own (#cycle)
             INSERT INTO custom_columns VALUES (1, 'cycle', 'Cycle', 'series');
             CREATE TABLE custom_column_1 (id INTEGER PRIMARY KEY, value TEXT);
             CREATE TABLE books_custom_column_1_link (id INTEGER PRIMARY KEY, book INTEGER, value INTEGER, extra REAL);
             INSERT INTO custom_column_1 VALUES (1, 'Death');
             INSERT INTO books_custom_column_1_link (book, value, extra) VALUES (7, 1, 1.0);
             -- a column of another kind is not a series
             INSERT INTO custom_columns VALUES (2, 'mood', 'Mood', 'text');
             -- a series column whose tables are gone (a library half repaired)
             INSERT INTO custom_columns VALUES (3, 'lost', 'Lost', 'series');",
        )
        .unwrap();
}

#[test]
fn the_books_are_read_as_calibre_shows_them() {
    let root = scratch("calibre-books");
    richer_library(&root);
    let db = root.join("metadata.db");
    let before = fs::read(&db).unwrap();
    let books = calibre::read_books(&db).unwrap();
    assert_eq!(books.iter().map(|b| b.id).collect::<Vec<_>>(), [7, 8, 9]);

    let mort = &books[0];
    assert_eq!((mort.title.as_str(), mort.sort.as_str(), mort.author_sort.as_str()), ("Mort: a novel?", "Mort", "Pratchett, Terry"));
    assert_eq!(mort.authors, ["Terry Pratchett"]);
    assert_eq!((mort.series.as_deref(), mort.series_index), (Some("Discworld"), Some(4.0)));
    assert_eq!(mort.custom_series, [CustomSeries { label: "cycle".into(), name: "Cycle".into(), value: "Death".into(), index: Some(1.0) }]);
    assert_eq!((mort.tags.clone(), mort.languages.clone(), mort.formats.clone()), (vec!["Fantasy".to_string()], vec!["eng".to_string()], vec!["EPUB".to_string(), "PDF".to_string()]));
    // calibre keeps 1987-10-31 at 23:00 for a book of 1 November seen from Europe: the day shown is its own
    assert_eq!(mort.pubdate.as_deref(), Some("1987-11-01"));
    assert_eq!(mort.added.as_deref(), Some("2021-01-09 16:11:28+00:00"));
    assert_eq!((mort.rating, mort.has_cover, mort.has_comments), (Some(8), true, true));
    assert_eq!((mort.path.as_str(), mort.uuid.as_deref()), ("Terry Pratchett/Mort (7)", Some("uuid-7")));

    // an unknown date (calibre's year 101), a rating of none and a summary of blanks are not there
    let second = &books[1];
    assert_eq!((second.pubdate.as_deref(), second.rating, second.has_comments, second.has_cover), (None, None, false, false));
    assert!(second.series.is_none() && second.custom_series.is_empty());
    // a name with a comma in it, a book with no date, no uuid, no series index
    let sourcery = &books[2];
    assert_eq!(sourcery.authors, ["Terry Pratchett", "Gaiman, Neil"]);
    assert_eq!((sourcery.pubdate.as_deref(), sourcery.added.as_deref(), sourcery.uuid.as_deref()), (None, None, None));

    // what the copy of a library needs besides: summary, publisher, identifiers, files
    let details = calibre::read_details(&db).unwrap();
    assert_eq!(details[&7].comments.as_deref(), Some("<p>Death takes an apprentice.</p>"));
    assert_eq!(details[&7].publisher.as_deref(), Some("Gollancz"));
    assert_eq!(details[&7].identifiers["isbn"], "9780552131063");
    assert_eq!(details[&7].files.iter().map(|f| (f.file_name(), f.size)).collect::<Vec<_>>(), [("Mort - Terry Pratchett.epub".to_string(), 9), ("Mort - Terry Pratchett.pdf".to_string(), 3)]);
    assert!(details[&8].comments.is_none());
    assert_eq!(calibre::library_id(&db).as_deref(), Some("lib-1"));

    // calibre's database is only read
    assert_eq!(fs::read(&db).unwrap(), before);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_database_that_is_not_there_or_not_calibres_is_told() {
    let root = scratch("calibre-damaged");
    assert_eq!(calibre::read_books(&root.join("metadata.db")).unwrap_err().code, "databaseUnreadable");
    assert!(calibre::library_id(&root.join("metadata.db")).is_none());
    // a file that is not a database
    fs::write(root.join("metadata.db"), b"not a database, a page of text and nothing more").unwrap();
    assert!(calibre::read_books(&root.join("metadata.db")).is_err());
    // a database of something else
    fs::remove_file(root.join("metadata.db")).unwrap();
    Connection::open(root.join("metadata.db")).unwrap().execute_batch("CREATE TABLE photos (id INTEGER PRIMARY KEY, name TEXT);").unwrap();
    assert!(calibre::read_books(&root.join("metadata.db")).is_err());
    // an older calibre's, without the identifier of the library
    fs::remove_file(root.join("metadata.db")).unwrap();
    calibre_library(&root.join("old"));
    Connection::open(root.join("old/metadata.db")).unwrap().execute_batch("DROP TABLE library_id;").unwrap();
    assert!(calibre::library_id(&root.join("old/metadata.db")).is_none());
    assert_eq!(calibre::read_books(&root.join("old/metadata.db")).unwrap().len(), 3);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_calibre_library_taken_in_keeps_its_authors_and_series_of_its_own() {
    // taking a calibre library in where it is (`adopt`, the first page's "Use this folder")
    let root = scratch("calibre-adopt");
    let library = root.join("Calibre Library");
    richer_library(&library);
    let report = adopt(&root.join("data"), &library, 1_795_429_800, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
    assert_eq!(report.view.unwrap().books, report.books);
    let books = crate::folder::index::load(&root.join("data")).unwrap();
    let mort = books.iter().find(|b| b.id == 7).unwrap();
    assert_eq!(mort.custom_series.iter().map(|s| (s.label.as_str(), s.value.as_str(), s.index)).collect::<Vec<_>>(), [("cycle", "Death", Some(1.0))]);
    assert_eq!(mort.series.as_deref(), Some("Discworld"));
    let sourcery = books.iter().find(|b| b.id == 9).unwrap();
    assert_eq!(sourcery.authors, ["Terry Pratchett", "Gaiman, Neil"]);
    crate::folder::index::close(&root.join("data"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_columns_calibre_keeps_and_armarius_does_not_take_in_are_named_and_counted() {
    // session 63: the first opening's plan, and Settings › My library, name the columns of the
    // user's own that stay in calibre's file (`calibre::columns_left`, `adopt::calibre_columns`)
    let root = scratch("calibre-columns");
    let library = root.join("Calibre Library");
    calibre_library(&library);
    Connection::open(library.join("metadata.db"))
        .unwrap()
        .execute_batch(
            "-- calibre's own table has these two fields besides
             ALTER TABLE custom_columns ADD COLUMN mark_for_delete BOOL DEFAULT 0;
             ALTER TABLE custom_columns ADD COLUMN normalized BOOL DEFAULT 1;
             -- tags of the user's own, shared by several books: values and their links
             INSERT INTO custom_columns (id, label, name, datatype) VALUES (2, 'shelves', 'Shelves', 'text');
             CREATE TABLE custom_column_2 (id INTEGER PRIMARY KEY, value TEXT);
             CREATE TABLE books_custom_column_2_link (id INTEGER PRIMARY KEY, book INTEGER, value INTEGER);
             INSERT INTO custom_column_2 VALUES (1, 'Bedside'), (2, 'Lent');
             INSERT INTO books_custom_column_2_link (book, value) VALUES (7, 1), (7, 2), (8, 1), (9, 2);
             -- a date each book has its own of, kept beside the book
             INSERT INTO custom_columns (id, label, name, datatype, normalized) VALUES (3, 'read_on', 'Read on', 'datetime', 0);
             CREATE TABLE custom_column_3 (id INTEGER PRIMARY KEY, book INTEGER, value TIMESTAMP);
             INSERT INTO custom_column_3 (book, value) VALUES (7, '2024-03-01 00:00:00+00:00');
             -- yes or no
             INSERT INTO custom_columns (id, label, name, datatype, normalized) VALUES (4, 'owned', 'Owned on paper', 'bool', 0);
             CREATE TABLE custom_column_4 (id INTEGER PRIMARY KEY, book INTEGER, value BOOL);
             INSERT INTO custom_column_4 (book, value) VALUES (7, 1), (9, 0);
             -- worked out from the others: no table, nothing counted
             INSERT INTO custom_columns (id, label, name, datatype, normalized) VALUES (5, 'shown', 'Shown as', 'composite', 0);
             -- left out: a column no book has a value in, one calibre is deleting, a series (read)
             INSERT INTO custom_columns (id, label, name, datatype, normalized) VALUES (6, 'notes', 'Notes', 'comments', 0);
             CREATE TABLE custom_column_6 (id INTEGER PRIMARY KEY, book INTEGER, value TEXT);
             INSERT INTO custom_columns (id, label, name, datatype, mark_for_delete) VALUES (7, 'gone', 'Gone', 'text', 1);
             CREATE TABLE custom_column_7 (id INTEGER PRIMARY KEY, value TEXT);
             CREATE TABLE books_custom_column_7_link (id INTEGER PRIMARY KEY, book INTEGER, value INTEGER);
             INSERT INTO custom_column_7 VALUES (1, 'x');
             INSERT INTO books_custom_column_7_link (book, value) VALUES (7, 1);
             INSERT INTO custom_columns (id, label, name, datatype) VALUES (1, 'cycle', 'Cycle', 'series');
             CREATE TABLE custom_column_1 (id INTEGER PRIMARY KEY, value TEXT);
             CREATE TABLE books_custom_column_1_link (id INTEGER PRIMARY KEY, book INTEGER, value INTEGER, extra REAL);
             INSERT INTO custom_column_1 VALUES (1, 'Death');
             INSERT INTO books_custom_column_1_link (book, value, extra) VALUES (7, 1, 1.0);",
        )
        .unwrap();
    let db = library.join("metadata.db");
    let before = fs::read(&db).unwrap();
    let said = |columns: Vec<calibre::Column>| columns.into_iter().map(|c| (c.label, c.name, c.kind, c.books)).collect::<Vec<_>>();
    let expected = vec![
        ("shelves".to_string(), "Shelves".to_string(), "text".to_string(), Some(3)),
        ("read_on".to_string(), "Read on".to_string(), "datetime".to_string(), Some(1)),
        ("owned".to_string(), "Owned on paper".to_string(), "bool".to_string(), Some(2)),
        ("shown".to_string(), "Shown as".to_string(), "composite".to_string(), None),
    ];
    assert_eq!(said(calibre::columns_left(&calibre::open_read_only(&db).unwrap())), expected);
    // the plan of the folder chosen, and what Settings asks once it is the library
    let found = crate::folder::adopt::inspect(&library).unwrap();
    assert_eq!((found.kind, found.books), ("calibre", 3));
    assert_eq!(said(found.columns), expected);
    assert_eq!(said(crate::folder::adopt::calibre_columns(&library)), expected);
    // calibre's database is only read
    assert_eq!(fs::read(&db).unwrap(), before);

    // a calibre library without columns of its own (an older calibre's table too), a folder
    // without calibre: nothing to say
    let plain = root.join("Plain");
    calibre_library(&plain);
    assert!(crate::folder::adopt::inspect(&plain).unwrap().columns.is_empty());
    assert!(crate::folder::adopt::calibre_columns(&plain).is_empty());
    assert!(crate::folder::adopt::calibre_columns(&root.join("data")).is_empty());
    let _ = fs::remove_dir_all(&root);
}
