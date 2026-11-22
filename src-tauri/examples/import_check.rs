//! Outil de contrôle : importe une bibliothèque calibre dans un dossier de données
//! et écrit la liste des livres lus en JSON, pour la comparer à calibre.
//!
//! cargo run --release --example import_check -- "<bibliothèque calibre>" "<dossier de données>" [livres.json]

use librarian_lib::library;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage : import_check <bibliothèque calibre> <dossier de données> [livres.json]");
        std::process::exit(2);
    }
    let library = PathBuf::from(&args[0]);
    let data = PathBuf::from(&args[1]);
    let report = library::import(&library, &data, |p| {
        if p.done == p.total {
            eprintln!("{} : {}/{}", p.step, p.done, p.total);
        }
    })
    .unwrap_or_else(|e| {
        eprintln!("échec : {e}");
        std::process::exit(1);
    });
    println!(
        "{} livres · vignettes faites {} · réutilisées {} · couvertures illisibles {:?} · import {:.1} s · lecture de la base {} ms",
        report.view.books.len(),
        report.thumbs_made,
        report.thumbs_reused,
        report.covers_failed,
        report.seconds,
        report.view.load_ms
    );
    let reload = library::load(&data).expect("relecture").expect("bibliothèque importée");
    println!("réouverture : {} livres en {} ms", reload.books.len(), reload.load_ms);
    if let Some(out) = args.get(2) {
        std::fs::write(out, serde_json::to_string(&reload.books).unwrap()).unwrap();
        println!("liste écrite dans {out}");
    }
}
