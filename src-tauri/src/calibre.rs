//! Lecture d'une base calibre (`metadata.db`), toujours en lecture seule.
//! Librarian ne lit jamais que sa propre copie de la base, jamais l'originale.

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Une colonne personnalisée de calibre de type « série » (par exemple `#cycle`).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CustomSeries {
    pub label: String,
    pub name: String,
    pub value: String,
    pub index: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: i64,
    pub title: String,
    pub sort: String,
    pub authors: Vec<String>,
    pub author_sort: String,
    pub series: Option<String>,
    pub series_index: f64,
    pub custom_series: Vec<CustomSeries>,
    pub tags: Vec<String>,
    pub languages: Vec<String>,
    pub formats: Vec<String>,
    /// Date de publication telle que calibre l'enregistre (`AAAA-MM-JJ…`), absente si inconnue.
    pub pubdate: Option<String>,
    /// Date d'ajout à la bibliothèque.
    pub added: Option<String>,
    /// Note calibre, de 0 à 10 (2 = une étoile).
    pub rating: Option<i64>,
    pub has_cover: bool,
    pub has_comments: bool,
    /// Dossier du livre, relatif à la bibliothèque (`Auteur/Titre (id)`).
    pub path: String,
    pub uuid: Option<String>,
}

pub fn open_read_only(db: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Impossible d'ouvrir la base calibre : {e}"))
}

/// calibre enregistre une date inconnue comme l'an 101.
fn clean_date(raw: Option<String>) -> Option<String> {
    raw.filter(|d| !d.is_empty() && !d.starts_with("0101") && !d.starts_with("0100"))
}

fn multi(conn: &Connection, sql: &str) -> Result<HashMap<i64, Vec<String>>, String> {
    let mut out: HashMap<i64, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (book, value) = row.map_err(|e| e.to_string())?;
        out.entry(book).or_default().push(value);
    }
    Ok(out)
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |_| Ok(()),
    )
    .is_ok()
}

pub fn read_books(db: &Path) -> Result<Vec<Book>, String> {
    let conn = open_read_only(db)?;

    // calibre remplace la virgule par « | » dans les noms d'auteurs ; l'ordre est celui du lien.
    let authors = multi(
        &conn,
        "SELECT l.book, a.name FROM books_authors_link l JOIN authors a ON a.id = l.author ORDER BY l.book, l.id",
    )?;
    let tags = multi(
        &conn,
        "SELECT l.book, t.name FROM books_tags_link l JOIN tags t ON t.id = l.tag ORDER BY l.book, t.name",
    )?;
    let languages = multi(
        &conn,
        "SELECT l.book, g.lang_code FROM books_languages_link l JOIN languages g ON g.id = l.lang_code ORDER BY l.book, l.item_order",
    )?;
    let formats = multi(&conn, "SELECT book, format FROM data ORDER BY book, format")?;
    let series = multi(
        &conn,
        "SELECT l.book, s.name FROM books_series_link l JOIN series s ON s.id = l.series",
    )?;

    let mut ratings: HashMap<i64, i64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT l.book, r.rating FROM books_ratings_link l JOIN ratings r ON r.id = l.rating")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (book, rating) = row.map_err(|e| e.to_string())?;
            if let Some(rating) = rating.filter(|r| *r > 0) {
                ratings.insert(book, rating);
            }
        }
    }

    let mut with_comments: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn
            .prepare("SELECT book FROM comments WHERE length(trim(text)) > 0")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string())?;
        for row in rows {
            with_comments.insert(row.map_err(|e| e.to_string())?);
        }
    }

    // Colonnes personnalisées de type « série » (le #cycle de nos grandes sagas, par exemple).
    let mut custom: HashMap<i64, Vec<CustomSeries>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, label, name FROM custom_columns WHERE datatype = 'series' ORDER BY id")
            .map_err(|e| e.to_string())?;
        let columns: Vec<(i64, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        for (id, label, name) in columns {
            let link = format!("books_custom_column_{id}_link");
            let values = format!("custom_column_{id}");
            if !table_exists(&conn, &link) || !table_exists(&conn, &values) {
                continue;
            }
            let sql = format!("SELECT l.book, c.value, l.extra FROM {link} l JOIN {values} c ON c.id = l.value");
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<f64>>(2)?))
                })
                .map_err(|e| e.to_string())?;
            for row in rows {
                let (book, value, index) = row.map_err(|e| e.to_string())?;
                custom.entry(book).or_default().push(CustomSeries {
                    label: label.clone(),
                    name: name.clone(),
                    value,
                    index,
                });
            }
        }
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, title, COALESCE(sort, title), COALESCE(author_sort, ''), series_index,
                    pubdate, timestamp, has_cover, path, uuid
             FROM books ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<f64>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, Option<bool>>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, Option<String>>(9)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut books = Vec::new();
    for row in rows {
        let (id, title, sort, author_sort, series_index, pubdate, added, has_cover, path, uuid) =
            row.map_err(|e| e.to_string())?;
        books.push(Book {
            id,
            title,
            sort,
            authors: authors
                .get(&id)
                .map(|v| v.iter().map(|a| a.replace('|', ",")).collect())
                .unwrap_or_default(),
            author_sort,
            series: series.get(&id).and_then(|v| v.first().cloned()),
            series_index: series_index.unwrap_or(1.0),
            custom_series: custom.remove(&id).unwrap_or_default(),
            tags: tags.get(&id).cloned().unwrap_or_default(),
            languages: languages.get(&id).cloned().unwrap_or_default(),
            formats: formats.get(&id).cloned().unwrap_or_default(),
            pubdate: clean_date(pubdate),
            added: clean_date(added),
            rating: ratings.get(&id).copied(),
            has_cover: has_cover.unwrap_or(false),
            has_comments: with_comments.contains(&id),
            path,
            uuid,
        });
    }
    Ok(books)
}
