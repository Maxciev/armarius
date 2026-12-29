//! Babelio's file ("Biblio_export….csv"): text in the Windows code page, its fields between quotes
//! and parted by semicolons.
//!
//! ```text
//! "ISBN";"Titre";"Auteur";"Editeur";"Date de publication";"Date d`entrée dans Babelio";"Statut";"Note"
//! "9782253191230";"Les archives de Roshar, tome 1 : La voie des rois (1/2)";"Sanderson Brandon";…;"Lu";"0.0"
//! ```
//!
//! It lists paper editions, most often translations, where the library holds e-books, sometimes in
//! the language they were written in: when the user asks for it, the Bibliothèque nationale de France
//! says the original title it knows for an ISBN. The file has no day of reading.

use super::table::{self, Table, cell};
use super::{Line, Status};
use crate::sorting::bnf;
use crate::sorting::collect::Net;
use crate::titles::norm;
use std::collections::HashMap;

/// How many ISBNs one question to the BnF names (it answers twenty records at most).
const ASKED_AT_ONCE: usize = 8;
/// Questions left without an answer one after the other before the rest is given up.
const GIVEN_UP: usize = 2;

fn status(text: &str) -> Option<Status> {
    match norm(text).as_str() {
        "lu" => Some(Status::Read),
        "en cours" => Some(Status::Reading),
        // ("A lire", its first word taken for an English article by `norm`)
        "lire" | "a lire" => Some(Status::ToRead),
        // (thought, not seen in a file)
        "abandonne" => Some(Status::Aside),
        _ => None,
    }
}

/// The file's lines; None when it is not Babelio's.
pub fn lines(table: &Table) -> Option<Vec<Line>> {
    let (title, author, said) = (table.column("titre")?, table.column("auteur")?, table.column("statut")?);
    let (number, stars) = (table.column("isbn"), table.column("note"));
    let line = |row: &Vec<String>| {
        let get = |at| cell(row, at);
        Line::new(table::isbn(&get(number)), get(Some(title)), get(Some(author)), status(&get(Some(said)))).rated(table::stars(&get(stars)))
    };
    Some(table.rows.iter().map(line).collect())
}

/// The original titles the BnF knows for these ISBNs; an ISBN it was asked about and knows none
/// for has an empty list. Whether some were left without an answer.
pub fn originals(net: &Net, isbns: &[String], progress: &dyn Fn(usize, usize)) -> (HashMap<String, Vec<String>>, bool) {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let (mut unanswered, mut silent) = (false, 0);
    progress(0, isbns.len());
    for (at, some) in isbns.chunks(ASKED_AT_ONCE).enumerate() {
        if net.cancelled() || silent >= GIVEN_UP {
            break;
        }
        match bnf::by_isbns(net, some) {
            Ok(records) => {
                silent = 0;
                for isbn in some {
                    out.entry(isbn.clone()).or_default();
                }
                for (isbn, title) in records {
                    if let Some(titles) = table::isbn(&isbn).and_then(|isbn| out.get_mut(&isbn))
                        && !titles.contains(&title)
                    {
                        titles.push(title);
                    }
                }
            }
            Err(_) => {
                silent += 1;
                unanswered = true;
            }
        }
        progress(((at + 1) * ASKED_AT_ONCE).min(isbns.len()), isbns.len());
    }
    (out, unanswered && !net.cancelled())
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{Left, Service, parse};
    use super::*;

    const HEAD: &str = "\"ISBN\";\"Titre\";\"Auteur\";\"Editeur\";\"Date de publication\";\"Date d`entrée dans Babelio\";\"Statut\";\"Note\"\r\n";

    /// Such a file: ISBN, title, author, status, stars.
    pub fn file(lines: &[(&str, &str, &str, &str, &str)]) -> Vec<u8> {
        let mut text = HEAD.to_string();
        for (isbn, title, author, status, note) in lines {
            text.push_str(&format!("\"{isbn}\";\"{title}\";\"{author}\";\"Éditeur\";\"2015-05-20\";\"2026-12-26 20:49:28\";\"{status}\";\"{note}\"\r\n"));
        }
        encoding_rs::WINDOWS_1252.encode(&text).0.into_owned()
    }

    #[test]
    fn reads_the_file_babelio_writes() {
        let bytes = file(&[
            ("9782000000013", "La mer émeraude ", "Durand Zoé", "A lire", "0.0"),
            ("2-266-08068-7", "Le \"grand\" livre; suite", "Durand Zoé", "En cours", "3.5"),
            ("", "Un autre", "Durand Zoé", "Lu", "4.0"),
            ("", "Dit \"non\"", "Durand Zoé", "Abandonné", "7"),
        ]);
        assert!(std::str::from_utf8(&bytes).is_err());
        let (service, lines, left) = parse(&bytes).unwrap();
        assert_eq!((service, left), (Service::Babelio, Left::default()));
        let first = &lines[0];
        assert_eq!(
            (first.isbn.as_deref(), first.title.as_str(), first.author.as_str(), first.status, first.rating),
            (Some("9782000000013"), "La mer émeraude", "Durand Zoé", Some(Status::ToRead), None)
        );
        assert_eq!((lines[1].title.as_str(), lines[1].isbn.as_deref(), lines[1].rating), ("Le \"grand\" livre; suite", Some("9782266080682"), Some(3.5)));
        assert_eq!((lines[2].status, lines[2].isbn.as_deref(), lines[2].rating), (Some(Status::Read), None, Some(4.0)));
        assert_eq!((lines[3].title.as_str(), lines[3].status, lines[3].rating), ("Dit \"non\"", Some(Status::Aside), None));
        // the same in UTF-8, as a spreadsheet saves it, with commas and quotes only where needed
        let (_, saved, _) = parse("\u{feff}ISBN,Titre,Auteur,Statut\n,\"Dire \"\"non\"\"\",Durand Zoé,Lu".as_bytes()).unwrap();
        assert_eq!((saved.len(), saved[0].title.as_str(), saved[0].status), (1, "Dire \"non\"", Some(Status::Read)));
    }
}
