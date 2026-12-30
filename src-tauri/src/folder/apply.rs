//! Writing validated choices from the "To sort" page into the books' cards.
//!
//! Before a card changes, the current one goes to the book's `history/` folder (and the cover
//! too, when it is replaced), so that every change can be undone. The book's folder and files are
//! then renamed after its new title and author.

use super::card::{self, BookFile, COVER_FILE, Card, Open, SeriesRef, forget_entry, history};
use super::{edit, index, names, rules, waiting};
use crate::calibre::Book;
use crate::durable;
use crate::error::{AppError, AppResult};
use crate::net::Client;
use crate::sorting::order::{self, Order};
use crate::sorting::review::{self, BookChoice, ReviewBatch};
use crate::sorting::{Cover, Decision, Message};
use crate::titles::norm;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, ImageReader};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

/// Sites a cover may be downloaded from: the ones the sources of the engine point to.
const COVER_HOSTS: [&str; 6] = ["mzstatic.com", "openlibrary.org", "archive.org", "books.google.com", "googleusercontent.com", "hardcover.app"];
const MAX_COVER_BYTES: u64 = 60 << 20;

/// What was written for one book.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// Fields that changed, as the review page names them (title, authors, series, cycle,
    /// pubdate, comments, tags, languages, identifiers).
    pub fields: Vec<String>,
    pub cover: bool,
    /// Fields the batch proposed to change and left, changed in the card since it was made.
    #[serde(skip)]
    pub left: Vec<&'static str>,
    /// The book's folder after the change.
    pub folder: String,
    /// The entry of the book's `history/` that holds the card as it was before: undoing this
    /// change takes back that entry, and no other. None when nothing was kept (only the mark
    /// "organized" was written).
    #[serde(skip)]
    pub stamp: Option<String>,
}

fn same_series(a: &Option<SeriesRef>, b: &Option<SeriesRef>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.name == b.name && card::same_number(a.index, b.index),
        _ => false,
    }
}

fn set_of(values: &[String]) -> BTreeSet<&str> {
    values.iter().map(String::as_str).collect()
}

/// Notes that a field changed: when, and where the new value comes from.
fn mark(card: &mut Card, d: &Decision, now: i64, name: &str, sources: &[&str]) {
    card.changed.insert(name.to_string(), card::iso(now));
    match sources.iter().find_map(|s| d.sources.get(*s).filter(|v| !v.is_empty())) {
        Some(source) => card.sources.insert(name.to_string(), source.clone()),
        None => card.sources.remove(name),
    };
}

/// The proposal with the values the user typed in its place ("My choice"), and the fields they
/// replace. Those values are written as the proposal's would be, marked as typed by hand; one
/// that cannot be read (an empty title, a date that is none) is left out.
fn with_own(d: &Decision, own: &review::OwnValues) -> (Decision, Vec<&'static str>) {
    let mut d = d.clone();
    let mut typed: Vec<&'static str> = Vec::new();
    let mut by_hand = |d: &mut Decision, field: &'static str| {
        d.sources.insert(field.to_string(), vec![Message::new("manual")]);
        typed.push(field);
    };
    if let Some(title) = own.title.as_deref().map(edit::tidy_text).filter(|t| !t.is_empty()) {
        d.proposed.title = title;
        by_hand(&mut d, "title");
    }
    if let Some(authors) = own.authors.as_deref().map(edit::tidy_list).filter(|a| !a.is_empty()) {
        d.proposed.authors = authors;
        by_hand(&mut d, "authors");
    }
    let index = |i: Option<f64>| i.filter(|i| i.is_finite() && *i >= 0.0);
    if let Some(series) = &own.series {
        let name = edit::tidy_text(&series.name);
        d.proposed.series_index = index(series.index);
        d.proposed.series = (!name.is_empty()).then_some(name);
        by_hand(&mut d, "series");
    }
    if let Some(cycle) = &own.cycle {
        let name = edit::tidy_text(&cycle.name);
        d.proposed.cycle_index = index(cycle.index);
        d.proposed.cycle = (!name.is_empty()).then_some(name);
        by_hand(&mut d, "cycle");
    }
    if let Ok(Some(date)) = edit::tidy_date(&own.pubdate) {
        d.proposed.pubdate = Some(date);
        by_hand(&mut d, "pubdate");
    }
    if let Some(tags) = &own.tags {
        d.proposed.tags = Some(edit::tidy_list(tags));
        d.tags_replace = true;
        by_hand(&mut d, "tags");
    }
    // a summary or languages typed where the sources found none, or other ones
    if let Some(summary) = own.comments.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        d.proposed.comments_html = Some(summary.to_string());
        by_hand(&mut d, "comments");
    }
    if let Some(languages) = own.languages.as_deref().map(edit::tidy_list).filter(|l| !l.is_empty()) {
        d.proposed.languages = languages;
        by_hand(&mut d, "languages");
    }
    (d, typed)
}

/// What the card said the day the batch was made, as far as the batch notes it (of its summary, the
/// length alone: see `changed_since`). None for a batch that notes nothing.
fn card_then(d: &Decision) -> Option<Card> {
    let c = &d.current;
    let place = |name: &Option<String>, index: Option<f64>| name.clone().filter(|n| !n.trim().is_empty()).map(|name| SeriesRef { name, index });
    (!c.title.trim().is_empty()).then(|| Card {
        title: c.title.clone(),
        authors: c.authors.clone(),
        series: place(&c.series, c.series_index),
        cycle: place(&c.cycle, c.cycle_index),
        published: c.pubdate.clone(),
        tags: c.tags.clone(),
        languages: c.languages.clone(),
        ..Default::default()
    })
}

/// Whether the batch itself last wrote the field (`changed` names it): writing it again, another
/// choice made, is no change made by someone else since.
fn written_by_it(card: &Card, choice: &BookChoice, name: &str) -> bool {
    choice.applied_at.is_some_and(|at| card.changed.get(name) == Some(&card::iso(at)))
}

/// The fields that no longer hold what they held the day the batch was made (`then`): the batch
/// leaves them as they are. A proposal starts as a copy of the card, so written whole it would put
/// back what was corrected since, on lines the review shows as unchanged.
///
/// (A summary is compared by its length, which is all the batch notes of it.)
///
/// `order`: the batch is a saga's order, which numbers its books again over what another batch
/// wrote; there, only a series or a cycle changed by hand is left.
fn changed_since(card: &Card, then: &Card, d: &Decision, choice: &BookChoice, order: bool) -> Vec<&'static str> {
    // (calibre's dates, in a batch of the scripts, are read as they were when its books came in)
    let day = |date: &Option<String>| date.as_deref().map(|date| card::calibre_date(date).unwrap_or_else(|| date.to_string()));
    let summary = card.description.as_ref().map_or(0, |text| text.chars().count());
    let by_hand = |name: &str| card.sources.get(name).is_some_and(|from| from.iter().any(|m| m.code == "manual"));
    [
        ("title", "title", card.title != then.title),
        ("authors", "authors", card.authors != then.authors),
        ("series", "series", !same_series(&card.series, &then.series) && (!order || by_hand("series"))),
        ("cycle", "cycle", !same_series(&card.cycle, &then.cycle) && (!order || by_hand("cycle"))),
        ("pubdate", "published", day(&card.published) != day(&then.published)),
        ("comments", "description", summary != d.current.comments_len),
        ("languages", "languages", set_of(&card.languages) != set_of(&then.languages)),
    ]
    .into_iter()
    .filter(|(_, name, changed)| *changed && !written_by_it(card, choice, name))
    .map(|(field, ..)| field)
    .collect()
}

/// Puts the proposal's accepted values into the card, or the ones the user typed in their place.
/// Returns the fields that changed, as the review page names them. A value the card already has
/// is left alone, so applying twice changes nothing; so is one changed since the batch was made
/// (`changed_since`), unless the user typed it in the batch.
///
/// `protected`: the tags the user never wants replaced. A list that takes the place of the book's
/// own leaves the book those it has, whatever the list says; one typed by hand is the user's word.
///
/// `order`: the batch is a saga's order (see `changed_since`).
fn set_fields_of(card: &mut Card, d: &Decision, choice: &BookChoice, protected: &[String], order: bool, now: i64) -> Vec<String> {
    let since = card_then(d).map(|then| changed_since(card, &then, d, choice, order)).unwrap_or_default();
    put_fields(card, d, choice, protected, &since, now)
}

/// The fields a batch would have changed, had they not been changed since it was made: those its
/// proposal says otherwise than the card did that day, and than it does now.
fn left_as_they_are(card: &Card, d: &Decision, choice: &BookChoice, protected: &[String], order: bool) -> Vec<&'static str> {
    let Some(mut then) = card_then(d) else { return Vec::new() };
    let since = changed_since(card, &then, d, choice, order);
    if since.is_empty() {
        return since;
    }
    let proposed = put_fields(&mut then, d, choice, protected, &[], 0);
    let wanted = put_fields(&mut card.clone(), d, choice, protected, &[], 0);
    let written = put_fields(&mut card.clone(), d, choice, protected, &since, 0);
    let among = |fields: &[String], field: &str| fields.iter().any(|f| f == field);
    since.into_iter().filter(|field| among(&proposed, field) && among(&wanted, field) && !among(&written, field)).collect()
}

/// Writes the fields into the card; those of `since` are left, unless the user typed them.
fn put_fields(card: &mut Card, d: &Decision, choice: &BookChoice, protected: &[String], since: &[&str], now: i64) -> Vec<String> {
    let then = card_then(d);
    let (d, typed) = with_own(d, &choice.own);
    let d = &d;
    let p = &d.proposed;
    // a title typed by hand wins over the one picked among the book's titles
    let picked = choice.title.clone().filter(|t| !t.trim().is_empty() && !typed.contains(&"title"));
    let chosen = |field: &str| typed.contains(&field) || (field == "title" && picked.is_some());
    let accepted = |field: &str| typed.contains(&field) || (!choice.refused.iter().any(|r| r == field) && (chosen(field) || !since.contains(&field)));
    let mut fields: Vec<String> = Vec::new();

    let title = picked.clone().unwrap_or_else(|| p.title.clone());
    if accepted("title") && !title.trim().is_empty() && title != card.title {
        card.sort_title = Some(card::title_sort(&title, card.language()));
        card.title = title;
        mark(card, d, now, "title", &["title"]);
        fields.push("title".into());
    }
    if accepted("authors") && !p.authors.is_empty() && p.authors != card.authors {
        card.authors = p.authors.clone();
        card.author_sort = Some(card::author_sort(&card.authors));
        mark(card, d, now, "authors", &["authors"]);
        fields.push("authors".into());
    }
    if accepted("series") {
        // (a series proposed without a number is written without one: such a book is not its first)
        let series = p.series.clone().filter(|s| !s.trim().is_empty()).map(|name| SeriesRef { name, index: p.series_index });
        if !same_series(&series, &card.series) {
            card.series = series;
            mark(card, d, now, "series", &["series", "seriesIndex"]);
            fields.push("series".into());
        }
    }
    // a proposal without a cycle leaves the card's alone; "no cycle" typed by hand takes it away
    let cycle = p.cycle.clone().filter(|c| !c.trim().is_empty()).map(|name| SeriesRef { name, index: p.cycle_index });
    if accepted("cycle") && (cycle.is_some() || typed.contains(&"cycle")) && !same_series(&cycle, &card.cycle) {
        card.cycle = cycle;
        mark(card, d, now, "cycle", &["cycle", "cycleIndex"]);
        fields.push("cycle".into());
    }
    // the sources give a month at best: a change of day alone is not a change, unless it was typed
    let same_date = |date: &str| match typed.contains(&"pubdate") {
        true => card.published.as_deref() == Some(date),
        false => card.published.as_deref().and_then(|c| c.get(..7)) == date.get(..7),
    };
    if accepted("pubdate")
        && let Some(date) = p.pubdate.as_deref().filter(|d| d.len() >= 7)
        && !same_date(date)
    {
        card.published = Some(date.get(..10).unwrap_or(date).to_string());
        mark(card, d, now, "published", &["pubdate"]);
        fields.push("pubdate".into());
    }
    if accepted("comments")
        && let Some(html) = p.comments_html.as_ref().filter(|h| !h.trim().is_empty())
        && card.description.as_ref() != Some(html)
    {
        card.description = Some(html.clone());
        mark(card, d, now, "description", &["comments"]);
        fields.push("comments".into());
    }
    // a summary said to be another book's: the one that was seen, not one written since
    let seen = |text: &String| !text.is_empty() && text.chars().count() == d.current.comments_len;
    if accepted("comments") && p.summary_removed && p.comments_html.is_none() && card.description.as_ref().is_some_and(seen) {
        card.description = None;
        mark(card, d, now, "description", &["comments"]);
        fields.push("comments".into());
    }
    if accepted("tags")
        && let Some(proposed) = &p.tags
    {
        // the tags given to the book and those taken from it since the batch was made stay so: the
        // list is written for the others
        let then = then.filter(|_| !typed.contains(&"tags") && !written_by_it(card, choice, "tags"));
        let given = |tag: &String| then.as_ref().is_some_and(|then| !then.tags.contains(tag));
        let taken = |tag: &String| then.as_ref().is_some_and(|then| then.tags.contains(tag)) && !card.tags.contains(tag);
        let listed = proposed.iter().filter(|tag| !taken(tag));
        let kept = card.tags.iter().filter(|tag| !typed.contains(&"tags") && (protected.contains(tag) || given(tag)) && !proposed.contains(tag));
        let tags: Vec<String> = match d.tags_replace {
            true => listed.chain(kept).cloned().collect(),
            false => card.tags.iter().chain(listed).collect::<BTreeSet<_>>().into_iter().cloned().collect(),
        };
        if set_of(&tags) != set_of(&card.tags) {
            card.tags = tags;
            mark(card, d, now, "tags", &["tags"]);
            fields.push("tags".into());
        }
    }
    if accepted("languages") && !p.languages.is_empty() && set_of(&p.languages) != set_of(&card.languages) {
        card.languages = p.languages.clone();
        mark(card, d, now, "languages", &["languages"]);
        fields.push("languages".into());
    }
    if accepted("identifiers") {
        // (only while the card has that very value: another put there since is not the one meant)
        let had = card.identifiers.len();
        card.identifiers.retain(|kind, value| p.identifiers_removed.get(kind) != Some(value));
        if card.identifiers.len() != had {
            mark(card, d, now, "identifiers", &["identifiers"]);
            fields.push("identifiers".into());
        }
    }
    fields
}

// ---------------------------------------------------------------- Covers

fn host_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").split('@').next_back().unwrap_or("");
    let host = host.split(':').next().unwrap_or("").to_lowercase();
    COVER_HOSTS.iter().any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
}

/// Checks that the bytes are the image expected, and returns it as a JPEG file. A JPEG is kept as
/// it is, so it is only checked, read at an eighth of its size: one too large to decode whole is
/// kept as well.
pub fn checked_jpeg(bytes: &[u8], cover: &Cover) -> Result<Vec<u8>, String> {
    // an AVIF image is decoded by the window, and what it hands back is checked like any picture
    let decoded = if crate::avif::is_avif(bytes) { Some(crate::avif::to_jpeg(bytes).ok_or("an AVIF image that could not be decoded")?) } else { None };
    let bytes = decoded.as_deref().unwrap_or(bytes);
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let format = reader.format();
    // (as small as the format allows: a JPEG is kept as it is, its pixels are not used)
    let read = crate::convert::bounds::cover_smaller(reader, Some(1)).map_err(|e| format!("not an image: {e}"))?;
    let ((w, h), image) = (read.full, read.image);
    if (h as f64) < cover.h as f64 * 0.95 || (w as f64) < cover.w as f64 * 0.95 {
        return Err(format!("unexpected image: {w}x{h} instead of {}x{}", cover.w, cover.h));
    }
    if format == Some(ImageFormat::Jpeg) {
        return Ok(bytes.to_vec());
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 92).encode_image(&image.to_rgb8()).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Downloads a cover chosen on the review page: its main address, then the original image
/// (archive.org) when the main site is down.
pub fn download_cover(cover: &Cover) -> AppResult<Vec<u8>> {
    let mut urls = vec![cover.full.clone()];
    if let Some(source) = &cover.source_url {
        urls.push(source.replace("http://www.archive.org", "https://archive.org"));
    }
    urls.retain(|u| host_allowed(u));
    download_from(&urls, cover, MAX_COVER_BYTES)
}

/// The first of `urls` that gives the cover expected, each read up to `limit` bytes: a cover
/// larger than that is stopped there and not decoded.
fn download_from(urls: &[String], cover: &Cover, limit: u64) -> AppResult<Vec<u8>> {
    let client = Client::new(Duration::from_secs(90), None);
    let mut last = AppError::new("coverUnavailable", &cover.full);
    for url in urls {
        let bytes = match client.get("cover", url, &[], limit) {
            Ok((200..=299, bytes)) => Ok(bytes),
            Ok((status, _)) => Err(format!("HTTP {status}")),
            Err(e) => Err(e),
        };
        match bytes.and_then(|b| checked_jpeg(&b, cover)) {
            Ok(jpeg) => return Ok(jpeg),
            Err(e) => last = AppError::new("coverUnavailable", format!("{url}: {e}")),
        }
    }
    Err(last)
}

// ---------------------------------------------------------------- Names

/// Writes the card `change` makes of the book's card, and gives the book's files and folder the
/// names it then calls for. Returns the folder (relative to the library), renamed or not: a
/// folder that cannot be renamed now (a file open elsewhere) keeps its name, and so does that file:
/// the names they should have are kept for later (`waiting.rs`).
///
/// A file changes name only once a card naming it both ways is on the disk (see
/// `Card::renaming`); the card is written again afterwards with the names the files have.
pub fn tidy(library: &Path, data: &Path, folder: &str, open: &mut Open, change: impl Fn(&mut Card)) -> AppResult<String> {
    tidy_back(library, data, folder, open, change, &Names { folder: None, files: &[], wait: true })
}

/// Frees the name of `file`, which comes back to the book at the place `at` of its card, when another
/// of its files has it: that one takes the name the card's order then calls for (`… (2)`), as does
/// the one that has that name, and so on. When one of those names cannot be freed (a file the card
/// does not name has it, a file is open elsewhere), it is not: whoever puts the file back sees it taken.
pub fn room_for(open: &mut Open, file: &BookFile, at: usize) -> AppResult<()> {
    let dir = open.dir.clone();
    let stem = names::file_stem(&open.card.authors, &open.card.title);
    let mut then: Vec<&BookFile> = open.card.files.iter().collect();
    let at = at.min(then.len());
    then.insert(at, file);
    // each file's name now, and the one its place calls for
    let mut called: BTreeMap<String, usize> = BTreeMap::new();
    let wanted = |file: &BookFile| {
        let extension = card::extension_of(file);
        let n = called.entry(extension.to_lowercase()).and_modify(|n| *n += 1).or_insert(1);
        if *n == 1 { format!("{stem}.{extension}") } else { format!("{stem} ({n}).{extension}") }
    };
    let wanted: Vec<String> = then.iter().copied().map(wanted).collect();
    let mut others: Vec<(String, String)> = then.iter().map(|file| file.name.clone()).zip(wanted).collect();
    others.remove(at);
    let mut moves: Vec<&(String, String)> = Vec::new();
    let mut name = &file.name;
    while let Some(holder) = others.iter().find(|(now, _)| names::key(now) == names::key(name)) {
        if names::key(&holder.0) == names::key(&holder.1) || moves.contains(&holder) {
            return Ok(());
        }
        moves.push(holder);
        name = &holder.1;
    }
    // (the last goes first, to a name nobody has)
    for (old, new) in moves.into_iter().rev() {
        if dir.join(new).exists() {
            return Ok(());
        }
        let there = card::own_file(&dir, old).is_some();
        let named = |card: &mut Card, from: &str, to: &str| card.files.iter_mut().filter(|f| f.name == from).for_each(|f| f.name = to.to_string());
        open.write(|card| {
            named(card, old, new);
            if there {
                card.renaming.insert(new.clone(), old.clone());
            }
        })?;
        super::cut_point();
        let renamed = !there || durable::rename_waiting(&dir.join(old), &dir.join(new), true).is_ok();
        open.write(|card| {
            if !renamed {
                named(card, new, old);
            }
            card.renaming.clear();
        })?;
        super::cut_point();
        if !renamed {
            return Ok(());
        }
    }
    Ok(())
}

/// The names a book had, for `tidy_back`. `wait`: ask again for one that is refused, a third of a
/// second in all for the book.
pub struct Names<'a> {
    pub folder: Option<&'a str>,
    pub files: &'a [BookFile],
    pub wait: bool,
}

/// As `tidy`, but the folder is given the name it had when that is free (or is the folder
/// already): Ctrl+Z putting a card back puts back the folder's name the gesture took away, a
/// calibre number included (`Title (901)`). Taken, it is named as the card calls for. So are the
/// files, which are given back the names they had when those are the card's files, one for one: a
/// gesture made before finds the book as it left it.
pub fn tidy_back(library: &Path, data: &Path, folder: &str, open: &mut Open, change: impl Fn(&mut Card), before: &Names) -> AppResult<String> {
    let Names { folder: back_to, files: had, mut wait } = *before;
    let dir = library.join(folder);
    open.write(|card| {
        change(card);
        let stem = names::file_stem(&card.authors, &card.title);
        // the names given in this pass, as the disk compares them: no file is on the disk under
        // its new name yet, so looking at the disk alone would give two files the same one
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let same = |(a, b): (&BookFile, &BookFile)| (&a.format, a.size, &a.sha256) == (&b.format, b.size, &b.sha256);
        let had = if had.len() == card.files.len() && had.iter().zip(&card.files).all(same) { had } else { &[] };
        for (n, file) in card.files.iter_mut().enumerate() {
            // ".kepub.epub" is kept whole: cut at its last dot, a KEPUB would take the EPUB's name
            let extension = card::extension_of(file);
            // two files of one format: the second is "… (2)", as a conversion names it
            let then = had.get(n).map(|then| then.name.clone()).filter(|name| card::plain_name(name) && (*name == file.name || !dir.join(name).exists()));
            let wanted = then
                .into_iter()
                .chain((1..).map(|n| if n == 1 { format!("{stem}.{extension}") } else { format!("{stem} ({n}).{extension}") }))
                .find(|name| !taken.contains(&name.to_lowercase()))
                .expect("a name not given yet");
            if wanted != file.name && !dir.join(&wanted).exists() && card::own_file(&dir, &file.name).is_some() {
                card.renaming.insert(wanted.clone(), file.name.clone());
                file.name = wanted;
            }
            taken.insert(file.name.to_lowercase());
        }
    })?;
    super::cut_point();
    let called: Vec<String> = open.card.files.iter().map(|file| file.name.clone()).collect();
    // a file that cannot be renamed now (open elsewhere) keeps its name; it is waited for once, for
    // the others and the folder too
    let mut renamed = |new: &str, old: &str| {
        card::to_rename(&dir, &open.card, new, old).is_some_and(|from| {
            let done = durable::rename_waiting(&from, &dir.join(new), wait);
            wait &= done.is_ok();
            done.is_ok()
        })
    };
    let kept_name: Vec<(String, String)> = open.card.renaming.iter().filter(|(new, old)| !renamed(new, old)).map(|(new, old)| (new.clone(), old.clone())).collect();
    open.write(|card| {
        change(card);
        for (new, old) in &kept_name {
            for file in card.files.iter_mut().filter(|f| &f.name == new) {
                file.name = old.clone();
            }
        }
        card.renaming.clear();
    })?;
    super::cut_point();

    let (now, wanted) = folder_named(library, folder, &open.card, back_to, wait);
    waiting::note(library, data, &open.card, &now, &wanted, &called);
    Ok(now)
}

/// Gives the book's folder the name its card calls for, or `back_to` when that is free. Where it is
/// now, and where it should be.
fn folder_named(library: &Path, folder: &str, card: &Card, back_to: Option<&str>, wait: bool) -> (String, String) {
    let stays = || (folder.to_string(), folder.to_string());
    if back_to.is_some_and(|back| names::key(back) == names::key(folder)) {
        return stays();
    }
    let author = names::author_dir(&card.authors);
    let base = format!("{author}/{}", names::clean(&card.title, names::MAX_TITLE));
    let free_back = back_to.filter(|back| !library.join(back).exists());
    if free_back.is_none() && names::key(&base) == names::key(folder) {
        return stays();
    }
    let wanted = match free_back {
        Some(back) => back.to_string(),
        None => {
            let mut wanted = base.clone();
            let mut n = 2;
            while library.join(&wanted).exists() {
                wanted = format!("{base} ({n})");
                n += 1;
            }
            wanted
        }
    };
    let parent = Path::new(&wanted).parent().map_or_else(|| library.to_path_buf(), |p| library.join(p));
    let dir = library.join(folder);
    if fs::create_dir_all(parent).is_err() || durable::rename_folder(&dir, &library.join(&wanted), wait).is_err() {
        return (folder.to_string(), wanted);
    }
    // the author's folder, when this was its last book
    if let Some(parent) = dir.parent() {
        let _ = fs::remove_dir(parent);
    }
    (wanted.clone(), wanted)
}

// ---------------------------------------------------------------- One book

/// The covers kept in reserve for a book: files named `cover-reserve…` in its `extras` folder
/// (and next to the book itself, where the reference scripts put theirs).
pub fn spare_covers(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found: Vec<std::path::PathBuf> = [dir.join(card::EXTRAS_DIR), dir.to_path_buf()]
        .iter()
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()))
        .filter(|path| {
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            path.is_file() && name.starts_with("cover-reserve") && [".jpg", ".jpeg", ".png"].iter().any(|e| name.ends_with(e))
        })
        .collect();
    found.sort();
    found
}

/// Keeps a cover in reserve next to the book. The same picture is not kept twice.
pub fn save_spare(dir: &Path, jpeg: &[u8]) -> AppResult<()> {
    if fs::read(dir.join(COVER_FILE)).is_ok_and(|bytes| bytes == jpeg) {
        return Ok(());
    }
    write_spare(dir, jpeg)
}

/// The book's cover, put in its reserve: the book has none any more, and the picture is not lost.
fn cover_to_reserve(dir: &Path) -> AppResult<()> {
    let cover = dir.join(COVER_FILE);
    if cover.is_file() {
        write_spare(dir, &fs::read(&cover)?)?;
        fs::remove_file(&cover)?;
    }
    Ok(())
}

fn write_spare(dir: &Path, jpeg: &[u8]) -> AppResult<()> {
    if spare_covers(dir).iter().any(|path| fs::read(path).is_ok_and(|bytes| bytes == jpeg)) {
        return Ok(());
    }
    let extras = dir.join(card::EXTRAS_DIR);
    fs::create_dir_all(&extras)?;
    let target = (1..).map(|n| extras.join(if n == 1 { "cover-reserve.jpg".to_string() } else { format!("cover-reserve-{n}.jpg") })).find(|path| !path.exists()).expect("a free name");
    durable::write(&target, jpeg)?;
    Ok(())
}

pub(crate) fn write_cover(dir: &Path, jpeg: &[u8]) -> AppResult<()> {
    let target = dir.join(COVER_FILE);
    durable::write(&target, jpeg)?;
    Ok(())
}

/// Whether the book found under a batch's number can be the book the batch looked at: it is
/// still in the folder it was in then, or bears a title the batch knows it by. Only asked for a
/// batch made in the app before batches noted their books' cards, which has the number alone
/// to go by; a number the index has since given to another book is refused here.
fn looks_the_same(d: &Decision, choice: Option<&BookChoice>, folder: &str, title: &str) -> bool {
    let known = [Some(d.current.title.as_str()), Some(d.proposed.title.as_str()), choice.and_then(|c| c.title.as_deref()), choice.and_then(|c| c.own.title.as_deref())];
    let plain = |text: &str| text.trim().to_lowercase();
    names::key(folder) == names::key(&d.path) || known.into_iter().flatten().any(|known| !known.trim().is_empty() && plain(known) == plain(title))
}

/// Where the book of a batch is in the library now. A batch made in the app names its books by
/// the id in their cards; one prepared by the scripts, by calibre's number, which the card keeps
/// too. Neither depends on the number the index gives a book, which can change.
pub(crate) fn locate(library: &Path, data: &Path, batch: &ReviewBatch, d: &Decision) -> AppResult<Option<index::Location>> {
    if !batch.library_ids {
        return index::by_calibre_id(data, d.id);
    }
    if let Some(card) = batch.cards.get(&d.id) {
        return index::by_card_id(data, card);
    }
    let Some(location) = index::by_id(data, d.id)? else { return Ok(None) };
    let title = Card::read(&library.join(&location.folder))?.title;
    Ok(looks_the_same(d, batch.choices.get(&d.id), &location.folder, &title).then_some(location))
}

/// The batch as the interface needs it: for one made in the app, with the number each of its
/// books has in the library now (`in_library`). The page shows a book's cover and opens its
/// card by that number, never by the batch's own.
pub fn placed(data: &Path, mut batch: ReviewBatch) -> ReviewBatch {
    if !batch.library_ids {
        return batch;
    }
    let books = index::load(data).unwrap_or_default();
    let by_card: HashMap<&str, &Book> = books.iter().filter_map(|b| Some((b.uuid.as_deref()?, b))).collect();
    let by_number: HashMap<i64, &Book> = books.iter().map(|b| (b.id, b)).collect();
    let mut now = BTreeMap::new();
    for d in &batch.batch.books {
        let found = match batch.cards.get(&d.id) {
            Some(card) => by_card.get(card.as_str()).copied(),
            None => by_number.get(&d.id).copied().filter(|b| looks_the_same(d, batch.choices.get(&d.id), &b.path, &b.title)),
        };
        if let Some(book) = found {
            now.insert(d.id, book.id);
        }
    }
    batch.in_library = Some(now);
    batch
}

/// Downloads a cover.
pub type Fetch<'a> = &'a dyn Fn(&Cover) -> AppResult<Vec<u8>>;

/// Writes the choices validated for one book into the card of the book at `location`. Returns
/// what changed and, when something did, the book as the interface now shows it.
///
/// What is downloaded is downloaded first, before the book is held: other writers of the book
/// do not wait for the network.
///
/// `organized`: the book no longer counts among those to organize. False for a saga's order alone,
/// which looked at its place and nothing else.
#[allow(clippy::too_many_arguments)]
pub fn apply_at(
    library: &Path,
    data: &Path,
    location: &index::Location,
    d: &Decision,
    choice: &BookChoice,
    protected: &[String],
    organized: bool,
    now: i64,
    fetch: Fetch,
) -> AppResult<(Applied, Option<Book>)> {
    let seen = Card::read(&library.join(&location.folder))?;
    let key = choice.cover.clone().or_else(|| d.cover_recommended.clone()).filter(|k| k != "current");
    let cover = match &key {
        Some(key) => {
            let cover = d.covers.iter().find(|c| &c.key == key).ok_or_else(|| AppError::new("coverUnavailable", key))?;
            // the cover the card already names as its source is not downloaded again
            let current = seen.sources.get("cover").and_then(|s| s.first()).map(|m| m.str("url").to_string());
            (current.as_deref() != Some(cover.full.as_str())).then_some(cover)
        }
        None => None,
    };
    // covers the user liked too, kept next to the book (one that cannot be fetched is left out)
    let spares: Vec<Vec<u8>> = choice.reserve.iter().filter(|k| Some(*k) != key.as_ref()).filter_map(|k| d.covers.iter().find(|c| &c.key == k)).filter_map(|c| fetch(c).ok()).collect();
    let order = !organized;
    let changes = !set_fields_of(&mut seen.clone(), d, choice, protected, order, now).is_empty() || cover.is_some();
    // Everything that can fail is done before the first write.
    let jpeg = if changes { cover.map(fetch).transpose()? } else { None };

    let (location, mut open) = Open::book(library, data, location.id)?;
    let dir = open.dir.clone();
    for spare in &spares {
        save_spare(&dir, spare)?;
    }
    let change = |card: &mut Card| {
        set_fields_of(card, d, choice, protected, order, now);
        // validated by the user, whatever changes
        if organized {
            card.organized = Some(card::iso(now));
        }
        if let (Some(_), Some(cover)) = (&jpeg, cover) {
            card.cover = Some(COVER_FILE.to_string());
            card.changed.insert("cover".into(), card::iso(now));
            card.sources.insert("cover".into(), vec![Message::new("coverFrom").with("kind", cover.kind.as_str()).with("url", cover.full.as_str())]);
        }
    };
    // (the card as it is now, which another writer may have changed since it was first read)
    let fields = set_fields_of(&mut open.card.clone(), d, choice, protected, order, now);
    let left = left_as_they_are(&open.card, d, choice, protected, order);
    if fields.is_empty() && jpeg.is_none() {
        if organized {
            open.write(change)?;
        }
        let book = index::refresh(library, data, location.id, &location.folder)?;
        return Ok((Applied { fields, cover: false, left, folder: location.folder, stamp: None }, Some(book)));
    }
    let stamp = open.keep(now, jpeg.is_some())?;
    if let Some(jpeg) = &jpeg {
        // the cover it replaces is kept in reserve, unless the user agreed to let it go: the one the
        // review showed, not one given to the book since (told by its size, all the batch notes of it)
        let size = image::image_dimensions(dir.join(COVER_FILE)).ok();
        let another = d.current.cover.as_ref().is_some_and(|then| size.is_some_and(|now| now != (then.w, then.h)));
        let earlier = (!choice.drop_current || another).then(|| fs::read(dir.join(COVER_FILE)).ok()).flatten();
        write_cover(&dir, jpeg)?;
        if let Some(earlier) = earlier {
            save_spare(&dir, &earlier)?;
        }
    }
    let folder = tidy(library, data, &location.folder, &mut open, change)?;
    let book = index::refresh(library, data, location.id, &folder)?;
    Ok((Applied { fields, cover: jpeg.is_some(), left, folder, stamp: Some(stamp) }, Some(book)))
}

/// Undoes the last change written to a book: its card and cover go back to the version kept in
/// `history/`, which is then removed. The book's files are untouched.
pub fn revert(library: &Path, data: &Path, calibre_id: i64) -> AppResult<Book> {
    let location = index::by_calibre_id(data, calibre_id)?.ok_or_else(|| AppError::new("bookNotInLibrary", calibre_id))?;
    revert_at(library, data, &location)
}

/// Undoes the last change written to the book at `location`, whatever made it.
pub fn revert_at(library: &Path, data: &Path, location: &index::Location) -> AppResult<Book> {
    revert_entry(library, data, location.id, None)
}

/// What a card keeps as it is when a change is taken back: who the book is, and its files as
/// they are now, whatever they were called then.
const NOT_TAKEN_BACK: [&str; 4] = ["id", "format", "files", "renaming"];

/// What is said of a book beside its card's edits: the mark of reading (the place reached with it)
/// and the stars. Set by a button or an e-reader, they keep no entry in `history/`; the stars a list
/// of readings brings keep one, of the same second as they are.
const SAID_APART: [&str; 4] = ["reading", "aside", "finished", "rating"];

/// Takes out of `before` and `after` the marks set after the change that the entry `stamp` of
/// `history/` was kept for: they are not that change's, though the card it is compared with has
/// them. Those the change itself wrote (two books made one) bear its second or an earlier one.
fn leave_marks_since(stamp: &str, before: &mut Map<String, Value>, after: &mut Map<String, Value>) {
    for name in SAID_APART {
        let when = after.get("changed").and_then(|changed| changed.get(name)).and_then(Value::as_str);
        if when.is_some_and(|when| card::after_entry(when, stamp)) {
            for card in [&mut *before, &mut *after] {
                card.remove(name);
                for of_each in ["changed", "sources"] {
                    if let Some(Value::Object(values)) = card.get_mut(of_each) {
                        values.remove(name);
                    }
                }
            }
        }
    }
}

/// The days a book was finished that the change took off the card, when a day was written since: the
/// entry that is about to go is the only place that has them. (Without one since, they come back
/// with the field.)
fn days_lost(stamp: &str, before: &Map<String, Value>, after: &Map<String, Value>) -> Vec<String> {
    let card = |map: &Map<String, Value>| serde_json::from_value::<Card>(Value::Object(map.clone())).unwrap_or_default();
    let (before, after) = (card(before), card(after));
    if !after.changed.get("finished").is_some_and(|when| card::after_entry(when, stamp)) {
        return Vec::new();
    }
    before.finished.into_iter().filter(|day| !after.finished.contains(day)).collect()
}

/// Takes back, in `target`, the change that made `after` of `before`: a field that changed then,
/// and still holds what it was changed to, gets back what it held before; a field changed again
/// since keeps its new value. Where each value comes from (`sources`) and when it changed
/// (`changed`) are taken back field by field the same way.
fn take_back(target: &mut Map<String, Value>, before: &Map<String, Value>, after: &Map<String, Value>) {
    let keys: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for key in keys {
        if NOT_TAKEN_BACK.contains(&key.as_str()) {
            continue;
        }
        if key == "changed" || key == "sources" {
            let object = |m: &Map<String, Value>| m.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
            let mut inner = object(target);
            take_back_values(&mut inner, &object(before), &object(after));
            if inner.is_empty() {
                target.remove(key);
            } else {
                target.insert(key.clone(), Value::Object(inner));
            }
            continue;
        }
        take_back_value(target, key, before.get(key), after.get(key));
    }
}

fn take_back_values(target: &mut Map<String, Value>, before: &Map<String, Value>, after: &Map<String, Value>) {
    let keys: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for key in keys {
        take_back_value(target, key, before.get(key), after.get(key));
    }
}

fn take_back_value(target: &mut Map<String, Value>, key: &str, before: Option<&Value>, after: Option<&Value>) {
    if before != after && target.get(key) == after {
        match before {
            Some(value) => target.insert(key.to_string(), value.clone()),
            None => target.remove(key),
        };
    }
}

fn json_map(path: &Path) -> AppResult<Map<String, Value>> {
    let bad = |e: String| AppError::new("badCard", format!("{}: {e}", path.display()));
    match serde_json::from_slice::<Value>(&fs::read(path)?).map_err(|e| bad(e.to_string()))? {
        Value::Object(map) => Ok(map),
        _ => Err(bad("not an object".into())),
    }
}

fn card_map(card: &Card) -> AppResult<Map<String, Value>> {
    match serde_json::to_value(card).map_err(|e| AppError::new("internal", e))? {
        Value::Object(map) => Ok(map),
        _ => Err(AppError::new("internal", "a card that is not an object")),
    }
}

/// Takes back the change whose earlier card is the entry `stamp` of the book's `history/` (the
/// newest entry when None), and removes the entry.
///
/// What that change wrote is what the next entry holds (the card as it was before the next
/// change), or the card itself when it was the last change. Only what it wrote is taken back: a
/// change made since, by hand or otherwise, stays, and the entries kept after this one no longer
/// hold what is taken back, so that undoing them later does not bring it back. A mark of reading
/// or stars set since stay too, though no entry was kept for them; the days finished it took off
/// come back beside those written since. Its cover comes back only when
/// no change since replaced it; the first cover of a book that had none goes to its reserve.
///
/// Nothing is taken back past two versions put together (`card::first_to_undo`): `changedSince`.
pub(super) fn revert_entry(library: &Path, data: &Path, id: i64, stamp: Option<&str>) -> AppResult<Book> {
    let (location, mut open) = Open::book(library, data, id)?;
    let dir = open.dir.clone();
    let entries = history(&dir);
    let at = match stamp {
        Some(stamp) => entries.iter().position(|e| e.stamp == stamp),
        None => entries.len().checked_sub(1),
    }
    .ok_or_else(|| AppError::new("nothingToUndo", &open.card.title))?;
    if at < card::first_to_undo(&entries) {
        return Err(AppError::new("changedSince", &open.card.title));
    }
    let entry = &entries[at];
    let mut before = json_map(&entry.card)?;
    if before.get("id").and_then(Value::as_str) != Some(open.card.id.as_str()) {
        return Err(AppError::new("badCard", entry.card.display()));
    }
    let mut after = match entries.get(at + 1) {
        Some(next) => json_map(&next.card)?,
        None => card_map(&open.card)?,
    };
    let lost = days_lost(&entry.stamp, &before, &after);
    leave_marks_since(&entry.stamp, &mut before, &mut after);
    for later in &entries[at + 1..] {
        let mut kept = json_map(&later.card)?;
        let was = kept.clone();
        take_back(&mut kept, &before, &after);
        if kept != was {
            durable::write(&later.card, &card::json_bytes(&kept)?)?;
        }
    }
    let same_cover = !entries[at + 1..].iter().any(|e| e.cover.is_some());
    let first_cover = same_cover && entry.cover.is_none() && !before.contains_key("cover") && after.contains_key("cover");
    if let Some(cover) = entry.cover.as_ref().filter(|_| same_cover) {
        write_cover(&dir, &fs::read(cover)?)?;
    }
    let change = |card: &mut Card| {
        let Ok(mut map) = card_map(card) else { return };
        take_back(&mut map, &before, &after);
        if let Ok(back) = serde_json::from_value::<Card>(Value::Object(map)) {
            *card = back;
            if !lost.is_empty() {
                card.finished = super::marks::days_of(card.finished.iter().chain(&lost).cloned());
            }
        }
    };
    let folder = tidy(library, data, &location.folder, &mut open, change)?;
    let dir = library.join(&folder);
    // (once the card no longer names it: a cut before leaves a cover the card says nothing of)
    if first_cover
        && open.card.cover.is_none()
        && let Err(error) = cover_to_reserve(&dir)
    {
        // (the change is taken back all the same: the picture stays where it is)
        crate::faults::note_error("cover", &error);
    }
    forget_entry(&dir, &entry.stamp);
    index::refresh(library, data, location.id, &folder)
}

// ---------------------------------------------------------------- A batch

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub book: i64,
    pub title: String,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Written {
    pub book: i64,
    #[serde(flatten)]
    pub applied: Applied,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatchOutcome {
    /// Books written, with what changed.
    pub applied: Vec<Written>,
    pub failed: Vec<Failure>,
}

/// Writes every validated book of a batch. A book that fails stays "validated"; the others
/// become "applied". A book written whose choice cannot be noted afterwards is counted as
/// written and named among the failures: the batch goes on to the next book (session 75d). So is
/// one that kept a value changed since the batch was made (`changedSince`, its fields named).
///
/// A batch is not written twice at once (`alreadyRunning`). Each book is written as the user has
/// chosen when its turn comes: what they change meanwhile is followed for the books still to come,
/// and kept, still to be written, for the one under way (session C4).
///
/// A saga's order is kept among the library's rules just before its first book is written: from then
/// on no source numbers the saga's books. Not kept, no book is written.
pub fn apply_batch<F>(library: &Path, data: &Path, batch_id: &str, now: i64, fetch: Fetch, progress: F) -> AppResult<BatchOutcome>
where
    F: Fn(usize, usize),
{
    let (_writing, batch) = review::start_writing(data, batch_id)?;
    let todo: Vec<&Decision> = batch.batch.books.iter().filter(|d| batch.choices.get(&d.id).is_some_and(|c| c.status == "validated")).collect();
    let mut outcome = BatchOutcome::default();
    let mut saga_before = None;
    progress(0, todo.len());
    for (n, d) in todo.iter().enumerate() {
        // (as chosen when the batch was started, if the choices cannot be read just now)
        let choice = match review::choice_now(data, batch_id, d.id) {
            Ok(now) => now.unwrap_or_default(),
            Err(_) => batch.choices[&d.id].clone(),
        };
        if choice.status != "validated" {
            progress(n + 1, todo.len());
            continue;
        }
        // (what an order says nothing of is not written, whatever the card has become since)
        let mut wanted = choice.clone();
        if let Some(order) = &batch.order {
            wanted.refused.extend(order::left_alone(d));
            if saga_before.is_none() {
                saga_before = Some(rules::keep_saga(library, &order.name, Some(&saga_of(order)), |_| true)?);
            }
        }
        let written = locate(library, data, &batch, d)
            .and_then(|found| found.ok_or_else(|| AppError::new("bookNotInLibrary", &d.proposed.title)))
            .and_then(|location| Ok((location, never_replaced(library, &batch, d)?)))
            .and_then(|(location, protected)| apply_at(library, data, &location, d, &wanted, &protected, batch.order.is_none(), now, fetch));
        match written {
            Ok((applied, book)) => {
                // (written, but for what was changed in the book since the batch was made: said apart)
                if !applied.left.is_empty() {
                    let title = book.map_or_else(|| d.proposed.title.clone(), |book| book.title);
                    outcome.failed.push(Failure { book: d.id, title, code: "changedSince", detail: applied.left.join(" ") });
                }
                let noted = review::change_choice(data, batch_id, d.id, |kept| {
                    // (changed while it was being written: the newer choice stays, to be written)
                    if *kept == choice {
                        kept.status = "applied".into();
                    }
                    kept.applied_at = Some(now);
                    // the entry undoing it takes back ("" when only the mark "organized" was written;
                    // the same batch written again with nothing new keeps the entry of the first time)
                    kept.history = Some(applied.stamp.clone().or(choice.history.clone().filter(|s| !s.is_empty())).unwrap_or_default());
                });
                // (the book is written whatever comes of its choice: it stays "validated" if the
                // choice cannot be noted, and writing the batch again finds nothing new in it)
                // (said apart from the books not written: "choiceNotNoted", session 75g)
                if let Err(e) = noted {
                    outcome.failed.push(Failure { book: d.id, title: d.proposed.title.clone(), code: "choiceNotNoted", detail: e.detail });
                }
                outcome.applied.push(Written { book: d.id, applied });
            }
            Err(e) => outcome.failed.push(Failure { book: d.id, title: d.proposed.title.clone(), code: e.code, detail: e.detail }),
        }
        progress(n + 1, todo.len());
    }
    // no book was written: the saga is as it was
    if let (Some(order), Some(before)) = (&batch.order, saga_before)
        && outcome.applied.is_empty()
        && !batch.choices.values().any(|choice| choice.status == "applied")
    {
        rules::keep_saga(library, &order.name, before.as_ref(), |_| true)?;
    }
    Ok(outcome)
}

/// The tags a book keeps when a list takes the place of its own: those the library's rules name
/// now, which may be more than when the list was made. Rules that cannot be read write no such
/// book: it stays to be written. (A batch of the scripts follows its own file.)
fn never_replaced(library: &Path, batch: &ReviewBatch, d: &Decision) -> AppResult<Vec<String>> {
    match batch.library_ids && d.tags_replace {
        true => Ok(rules::read(library)?.tags_protected),
        false => Ok(Vec::new()),
    }
}

/// An order, as the library's rules keep it.
fn saga_of(order: &Order) -> rules::Saga {
    rules::Saga { numbers: order.numbers.clone(), read: order.read.clone() }
}

/// After a book of a saga's order was taken back: with none of the order's books left written, the
/// order is no longer kept, unless another batch of the same saga is still written, whose order it is
/// again. One the user forgot meanwhile, or replaced, is not touched.
fn order_given_back(library: &Path, data: &Path, batch_id: &str) -> AppResult<()> {
    let written = |batch: &ReviewBatch| batch.choices.values().any(|choice| choice.status == "applied");
    let batch = review::load(data, batch_id)?;
    let Some(order) = batch.order.as_ref().filter(|_| !written(&batch)) else { return Ok(()) };
    let other = review::list(data)
        .into_iter()
        .filter(|other| other.id != batch.id && other.applied > 0 && other.kind.as_deref() == Some(review::ORDER))
        .filter_map(|other| review::load(data, &other.id).ok()?.order)
        .find(|other| norm(&other.name) == norm(&order.name));
    let mine = saga_of(order);
    rules::keep_saga(library, &order.name, other.as_ref().map(saga_of).as_ref(), |there| there == Some(&mine)).map(drop)
}

/// After a batch is taken back, when the book's cover is again the one it had: the cover the batch
/// had put (the shop's) is kept in reserve, as a cover replaced by a batch is; and the copy of the
/// book's own cover the batch kept in reserve goes, since it is the cover again. Taken back, a
/// batch left the book's own cover twice and lost the shop's (session 67; 75d of the audit).
fn cover_given_back(dir: &Path, replaced: Option<Vec<u8>>) -> AppResult<()> {
    let Ok(now) = fs::read(dir.join(COVER_FILE)) else { return Ok(()) };
    let Some(replaced) = replaced.filter(|replaced| *replaced != now) else { return Ok(()) };
    for spare in spare_covers(dir) {
        if fs::read(&spare).is_ok_and(|bytes| bytes == now) {
            fs::remove_file(&spare)?;
        }
    }
    save_spare(dir, &replaced)
}

/// Undoes what was written for one book of a batch, and only that: the entry of `history/` the
/// batch made, whatever was changed since; the book goes back to "to review".
pub fn revert_in_batch(library: &Path, data: &Path, batch_id: &str, book: i64) -> AppResult<Book> {
    let batch = review::load(data, batch_id)?;
    let choice = batch.choices.get(&book).ok_or_else(|| AppError::new("notFound", book))?;
    let d = batch.batch.books.iter().find(|d| d.id == book).ok_or_else(|| AppError::new("notFound", book))?;
    let location = locate(library, data, &batch, d)?.ok_or_else(|| AppError::new("bookNotInLibrary", &d.proposed.title))?;
    let cover_then = fs::read(library.join(&location.folder).join(COVER_FILE)).ok();
    let restored = match choice.history.as_deref() {
        // only the mark "organized" was written: there is no card to take back
        Some("") => index::load(data)?.into_iter().find(|b| b.id == location.id).ok_or_else(|| AppError::new("bookNotInLibrary", &d.proposed.title))?,
        Some(stamp) => revert_entry(library, data, location.id, Some(stamp))?,
        // written before batches noted their entry: the one made when it was written, which bears
        // the same second (several made that second have "-2", "-3"… after it)
        None => {
            let at = choice.applied_at.map(card::stamp).ok_or_else(|| AppError::new("nothingToUndo", &d.proposed.title))?;
            let entry = history(&library.join(&location.folder))
                .into_iter()
                .rfind(|e| e.stamp == at || e.stamp.strip_prefix(&at).is_some_and(|rest| rest.starts_with('-')))
                .ok_or_else(|| AppError::new("nothingToUndo", &d.proposed.title))?;
            revert_entry(library, data, location.id, Some(&entry.stamp))?
        }
    };
    cover_given_back(&library.join(&restored.path), cover_then)?;
    review::change_choice(data, batch_id, book, |choice| {
        choice.status = "pending".into();
        choice.applied_at = None;
        choice.history = None;
    })?;
    // (the book is taken back whatever comes of the rule, which the user can forget themself)
    if let Err(error) = order_given_back(library, data, batch_id) {
        crate::faults::note_error("rules", &error);
    }
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{BookFile, CARD_FILE, CARD_FORMAT, CalibreOrigin, HISTORY_DIR, Origin};
    use crate::folder::ensure_marker;
    use crate::sorting::Proposed;
    use crate::sorting::evidence::CoverSize;
    use std::path::PathBuf;

    fn jpeg(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(w, h, image::Rgb([shade, shade, shade]));
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 80).encode_image(&image).unwrap();
        out
    }

    fn library(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-apply-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (lib, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&lib, 0).unwrap();
        let dir = lib.join("Terry Pratchett/Mort [4]");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Mort [4] - Terry Pratchett.epub"), b"the book").unwrap();
        fs::write(dir.join(COVER_FILE), jpeg(20, 30, 10)).unwrap();
        Card {
            format: CARD_FORMAT,
            id: "book-7".into(),
            title: "Mort [4]".into(),
            authors: vec!["Terry Pratchett".into()],
            series: Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }),
            tags: vec!["Fantasy".into(), "Humour".into()],
            languages: vec!["eng".into()],
            published: Some("1988-02-01".into()),
            files: vec![BookFile { name: "Mort [4] - Terry Pratchett.epub".into(), format: "EPUB".into(), size: 8, sha256: None, converted: None }],
            cover: Some(COVER_FILE.into()),
            origin: Some(Origin { calibre: Some(CalibreOrigin { id: 7, library: None }) }),
            ..Default::default()
        }
        .write(&dir)
        .unwrap();
        index::scan(&lib, &data, |_, _| {}).unwrap();
        (tmp, lib, data)
    }

    fn decision() -> Decision {
        Decision {
            id: 7,
            tags_replace: false,
            proposed: Proposed {
                title: "Mort".into(),
                authors: vec!["Terry Pratchett".into()],
                series: Some("Discworld".into()),
                series_index: Some(4.0),
                pubdate: Some("1987-11-01".into()),
                tags: Some(vec!["Fantasy".into(), "Novel".into()]),
                languages: vec!["eng".into()],
                ..Default::default()
            },
            sources: [("title".to_string(), vec![Message::new("numberRemoved")]), ("pubdate".to_string(), vec![Message::new("isfdb")])].into(),
            covers: vec![Cover { key: "apple-1".into(), w: 40, h: 60, kind: "apple".into(), full: "https://is1-ssl.mzstatic.com/x.jpg".into(), ..Default::default() }],
            cover_recommended: Some("apple-1".into()),
            ..Default::default()
        }
    }

    /// Writes a proposal into the book calibre gave its number to, as a batch prepared by the
    /// scripts names its books.
    fn apply_decision(library: &Path, data: &Path, d: &Decision, choice: &BookChoice, now: i64, fetch: Fetch) -> AppResult<(Applied, Option<Book>)> {
        let location = index::by_calibre_id(data, d.id)?.ok_or_else(|| AppError::new("bookNotInLibrary", &d.proposed.title))?;
        apply_at(library, data, &location, d, choice, &[], true, now, fetch)
    }

    /// The values of a batch the sources were asked for, put into a card.
    fn set_fields(card: &mut Card, d: &Decision, choice: &BookChoice, protected: &[String], now: i64) -> Vec<String> {
        set_fields_of(card, d, choice, protected, false, now)
    }

    fn plain_book(lib: &Path, folder: &str, id: &str, title: &str) {
        let dir = lib.join(folder);
        fs::create_dir_all(&dir).unwrap();
        Card { format: CARD_FORMAT, id: id.into(), title: title.into(), authors: vec!["Ann Author".into()], ..Default::default() }.write(&dir).unwrap();
    }

    /// A batch made in the app, kept where `review` keeps batches.
    fn keep_batch(data: &Path, id: &str, book: Decision, cards: &[(i64, &str)]) {
        let number = book.id;
        let batch = ReviewBatch {
            id: id.into(),
            library_ids: true,
            batch: crate::sorting::Batch { books: vec![book], ..Default::default() },
            cards: cards.iter().map(|(n, card)| (*n, card.to_string())).collect(),
            ..Default::default()
        };
        let dir = data.join("sorting").join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("batch.json"), serde_json::to_vec(&batch).unwrap()).unwrap();
        review::set_choice(data, id, number, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
    }

    #[test]
    fn a_batch_finds_its_book_by_its_card_whatever_its_number() {
        let tmp = std::env::temp_dir().join(format!("armarius-apply-identity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (lib, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&lib, 0).unwrap();
        plain_book(&lib, "Ann Author/Alpha", "card-alpha", "Alpha");
        plain_book(&lib, "Ann Author/Beta", "card-beta", "Beta");
        index::scan(&lib, &data, |_, _| {}).unwrap();
        let number = |card: &str| index::by_card_id(&data, card).unwrap().unwrap().id;
        assert_eq!((number("card-alpha"), number("card-beta")), (1, 2));

        // two batches about "Alpha", book 1 that day: one notes its card, one (as batches were
        // made before) has the number alone
        let proposal = || Decision {
            id: 1,
            path: "Ann Author/Alpha".into(),
            current: crate::sorting::CurrentView { title: "Alpha".into(), ..Default::default() },
            proposed: Proposed { title: "Alpha, the First".into(), authors: vec!["Ann Author".into()], ..Default::default() },
            ..Default::default()
        };
        keep_batch(&data, "noted", proposal(), &[(1, "card-alpha")]);
        keep_batch(&data, "number-only", proposal(), &[]);

        // the index is built again, and a book added since now comes first: every number moves
        plain_book(&lib, "Aaron First/Prelude", "card-prelude", "Prelude");
        index::close(&data);
        fs::remove_file(index::index_path(&data)).unwrap();
        index::scan(&lib, &data, |_, _| {}).unwrap();
        assert_eq!((number("card-prelude"), number("card-alpha"), number("card-beta")), (1, 2, 3));
        let title = |folder: &str| Card::read(&lib.join(folder)).unwrap().title;
        let none: Fetch = &|_| Err(AppError::new("coverUnavailable", "no network in tests"));

        // the batch without cards finds another book under its number: it writes nothing
        assert_eq!(placed(&data, review::load(&data, "number-only").unwrap()).in_library, Some(BTreeMap::new()));
        let refused = apply_batch(&lib, &data, "number-only", 1_795_429_800, none, |_, _| {}).unwrap();
        assert_eq!((refused.applied.len(), refused.failed.len(), refused.failed[0].code), (0, 1, "bookNotInLibrary"));
        assert_eq!((title("Aaron First/Prelude"), title("Ann Author/Alpha")), ("Prelude".to_string(), "Alpha".to_string()));
        assert_eq!(revert_in_batch(&lib, &data, "number-only", 1).unwrap_err().code, "bookNotInLibrary");

        // the batch that noted the card writes to "Alpha", now book 2, and tells the page so
        assert_eq!(placed(&data, review::load(&data, "noted").unwrap()).in_library, Some(BTreeMap::from([(1, 2)])));
        let written = apply_batch(&lib, &data, "noted", 1_795_429_800, none, |_, _| {}).unwrap();
        assert_eq!((written.applied.len(), written.failed.len()), (1, 0));
        assert_eq!(written.applied[0].applied.folder, "Ann Author/Alpha, the First");
        assert_eq!((title("Aaron First/Prelude"), title("Ann Author/Alpha, the First")), ("Prelude".to_string(), "Alpha, the First".to_string()));
        // … and undoes it there
        assert_eq!(revert_in_batch(&lib, &data, "noted", 1).unwrap().title, "Alpha");
        assert_eq!(title("Aaron First/Prelude"), "Prelude");

        // a batch without cards whose book kept its number is still written: the folder is the one it knew
        keep_batch(&data, "number-still-right", Decision { id: 2, ..proposal() }, &[]);
        assert_eq!(placed(&data, review::load(&data, "number-still-right").unwrap()).in_library, Some(BTreeMap::from([(2, 2)])));
        assert_eq!(apply_batch(&lib, &data, "number-still-right", 1_795_429_900, none, |_, _| {}).unwrap().applied.len(), 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn writes_accepted_fields_keeps_history_and_undoes() {
        let (tmp, lib, data) = library("fields");
        let choice = BookChoice { status: "validated".into(), refused: vec!["tags".into()], ..Default::default() };
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        let (applied, book) = apply_decision(&lib, &data, &decision(), &choice, 1_795_429_800, &fetch).unwrap();
        assert_eq!(applied.fields, vec!["title", "pubdate"]);
        assert!(applied.cover);
        // the folder and the file follow the new title
        assert_eq!(applied.folder, "Terry Pratchett/Mort");
        let dir = lib.join("Terry Pratchett/Mort");
        assert!(dir.join("Mort - Terry Pratchett.epub").is_file());
        assert!(!lib.join("Terry Pratchett/Mort [4]").exists());
        let card = Card::read(&dir).unwrap();
        assert_eq!((card.title.as_str(), card.published.as_deref()), ("Mort", Some("1987-11-01")));
        assert_eq!(card.tags, vec!["Fantasy", "Humour"]);
        assert_eq!(card.sources["title"][0].code, "numberRemoved");
        assert_eq!(card.changed["published"], "2026-11-23T10:30:00Z");
        assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), jpeg(40, 60, 200));
        let book = book.unwrap();
        assert_eq!((book.title.as_str(), book.path.as_str()), ("Mort", "Terry Pratchett/Mort"));
        // the book is now known as organized
        assert_eq!((card.organized.as_deref(), book.organized), (Some("2026-11-23T10:30:00Z"), true));
        assert_eq!(index::load(&data).unwrap()[0].title, "Mort");
        // the earlier card and cover are kept
        let kept = history(&dir);
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read(kept[0].cover.as_ref().unwrap()).unwrap(), jpeg(20, 30, 10));

        // applying again changes nothing and downloads nothing
        let none = |_: &Cover| -> AppResult<Vec<u8>> { panic!("no download expected") };
        let (again, _) = apply_decision(&lib, &data, &decision(), &choice, 1_795_429_900, &none).unwrap();
        assert!(again.fields.is_empty() && !again.cover);
        assert_eq!(history(&dir).len(), 1);

        // undo: card, cover and names come back; the book's file is the same file
        let book = revert(&lib, &data, 7).unwrap();
        assert_eq!((book.title.as_str(), book.path.as_str()), ("Mort [4]", "Terry Pratchett/Mort [4]"));
        let dir = lib.join("Terry Pratchett/Mort [4]");
        assert_eq!(fs::read(dir.join("Mort [4] - Terry Pratchett.epub")).unwrap(), b"the book");
        assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), jpeg(20, 30, 10));
        assert_eq!(Card::read(&dir).unwrap().published.as_deref(), Some("1988-02-01"));
        assert!(!dir.join(HISTORY_DIR).exists());
        assert_eq!(revert(&lib, &data, 7).unwrap_err().code, "nothingToUndo");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn undoing_a_batch_takes_back_what_it_wrote_and_leaves_an_edit_made_since() {
        let (tmp, lib, data) = library("undo-own");
        let id = index::load(&data).unwrap()[0].id;
        keep_batch(&data, "mine", decision(), &[(7, "book-7")]);
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        let written = apply_batch(&lib, &data, "mine", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        assert_eq!(written.applied[0].applied.fields, vec!["title", "pubdate", "tags"]);
        let noted = review::load(&data, "mine").unwrap().choices[&7].history.clone().unwrap();
        assert_eq!(noted, "20261123T103000Z");
        let folder = || index::by_id(&data, id).unwrap().unwrap().folder;
        let card = || Card::read(&lib.join(folder())).unwrap();
        assert_eq!((card().title.as_str(), card().published.as_deref()), ("Mort", Some("1987-11-01")));

        // then an edit by hand: another title, and tags of the user's own
        let by_hand = edit::Edit {
            title: "Mort, a Discworld novel".into(),
            authors: vec!["Terry Pratchett".into()],
            series: Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }),
            tags: vec!["Death".into(), "Favourites".into()],
            languages: vec!["eng".into()],
            published: Some("1987-11-01".into()),
            ..Default::default()
        };
        edit::update(&lib, &data, id, &by_hand, 1_795_430_000).unwrap();
        assert_eq!(history(&lib.join(folder())).len(), 2);

        // the batch is undone: what it wrote and nothing changed since goes back (the date, the
        // cover, the mark "organized"); the title and the tags typed since stay
        let book = revert_in_batch(&lib, &data, "mine", 7).unwrap();
        assert_eq!(book.title, "Mort, a Discworld novel");
        let now = card();
        assert_eq!(now.published.as_deref(), Some("1988-02-01"));
        assert_eq!(now.tags, vec!["Death", "Favourites"]);
        assert_eq!(now.organized, None);
        assert_eq!(now.sources["title"][0].code, "manual");
        assert!(!now.sources.contains_key("published") && !now.changed.contains_key("published"));
        assert_eq!(fs::read(lib.join(folder()).join(COVER_FILE)).unwrap(), jpeg(20, 30, 10));
        assert_eq!(review::load(&data, "mine").unwrap().choices[&7].status, "pending");
        // the edit by hand is still there to undo, and undoing it does not bring the batch back
        let kept = history(&lib.join(folder()));
        assert_eq!(kept.len(), 1);
        let book = edit::undo(&lib, &data, id).unwrap();
        assert_eq!(book.title, "Mort [4]");
        assert_eq!(card().published.as_deref(), Some("1988-02-01"));
        assert_eq!(card().tags, vec!["Fantasy", "Humour"]);
        assert!(!lib.join(folder()).join(HISTORY_DIR).exists());
        assert_eq!(edit::undo(&lib, &data, id).unwrap_err().code, "nothingToUndo");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_batch_written_before_it_noted_its_entry_undoes_the_one_of_its_second() {
        let (tmp, lib, data) = library("undo-older");
        let id = index::load(&data).unwrap()[0].id;
        keep_batch(&data, "older", decision(), &[(7, "book-7")]);
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        apply_batch(&lib, &data, "older", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        // as such a batch is kept: applied, with the time, without the entry
        let mut choice = review::load(&data, "older").unwrap().choices[&7].clone();
        choice.history = None;
        review::set_choice(&data, "older", 7, choice).unwrap();
        let folder = index::by_id(&data, id).unwrap().unwrap().folder;
        let mut by_hand = Card::read(&lib.join(&folder)).unwrap();
        // a change made since by another writer, with its own entry
        let (_, mut open) = Open::book(&lib, &data, id).unwrap();
        open.keep(1_795_430_000, false).unwrap();
        by_hand.rating = Some(4.0);
        open.write(|card| card.rating = Some(4.0)).unwrap();
        drop(open);
        revert_in_batch(&lib, &data, "older", 7).unwrap();
        let card = Card::read(&lib.join(index::by_id(&data, id).unwrap().unwrap().folder)).unwrap();
        assert_eq!((card.title.as_str(), card.rating), ("Mort [4]", Some(4.0)));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_list_of_tags_takes_the_place_of_the_books_own_or_is_added_to_them() {
        let texts = |tags: &[&str]| tags.iter().map(|tag| tag.to_string()).collect::<Vec<String>>();
        let book = |tags: &[&str]| Card { title: "Mort".into(), authors: vec!["Terry Pratchett".into()], tags: texts(tags), ..Default::default() };
        let list = |tags: &[&str], replace: bool| Decision { tags_replace: replace, proposed: Proposed { tags: Some(texts(tags)), ..decision().proposed }, ..decision() };
        let choice = BookChoice { status: "validated".into(), ..Default::default() };
        // the book's tags once written, and whether writing changed them
        let written = |card: &mut Card, d: &Decision, protected: &[&str]| {
            let changed = set_fields(card, d, &choice, &texts(protected), 1_795_429_800).contains(&"tags".to_string());
            (card.tags.clone(), changed)
        };
        let (sf, wh) = ("Science Fiction", "Warhammer 40K");

        // an assistant's list takes the place of the book's own: what it leaves out goes
        assert_eq!(written(&mut book(&["Fantasy"]), &list(&[sf, wh], true), &[]), (texts(&[sf, wh]), true));
        // a tag taken away and none added is a change too
        let mut card = book(&["Graphic Novel", sf, wh]);
        assert_eq!(written(&mut card, &list(&[sf, wh], true), &[]), (texts(&[sf, wh]), true));
        // (written again, nothing changes)
        assert_eq!(written(&mut card, &list(&[sf, wh], true), &[]), (texts(&[sf, wh]), false));
        // a tag never replaced stays, whether the list has it or not, and is not written twice
        assert_eq!(written(&mut book(&["Fantasy", "Signed"]), &list(&[sf], true), &["Signed"]), (texts(&[sf, "Signed"]), true));
        assert_eq!(written(&mut book(&["Fantasy", "Signed"]), &list(&["Signed", sf], true), &["Signed"]), (texts(&["Signed", sf]), true));
        // (one the book does not have is not given to it)
        assert_eq!(written(&mut book(&["Fantasy"]), &list(&[sf], true), &["Signed"]), (texts(&[sf]), true));
        // a book without a tag takes the list; an empty list leaves a book the tags never replaced
        assert_eq!(written(&mut book(&[]), &list(&[sf, wh], true), &[]), (texts(&[sf, wh]), true));
        assert_eq!(written(&mut book(&["Fantasy", "Signed"]), &list(&[], true), &["Signed"]), (texts(&["Signed"]), true));
        assert_eq!(written(&mut book(&[]), &list(&[], true), &["Signed"]), (texts(&[]), false));

        // the sources' tags are added to the book's own, as they were: none is taken away
        assert_eq!(written(&mut book(&["Fantasy"]), &list(&[sf, wh], false), &["Signed"]), (texts(&["Fantasy", sf, wh]), true));
        assert_eq!(written(&mut book(&["Graphic Novel", sf, wh]), &list(&[sf, wh], false), &[]), (texts(&["Graphic Novel", sf, wh]), false));
        // a list typed by hand is the user's word, on a tag never replaced too
        let typed = BookChoice { own: review::OwnValues { tags: Some(texts(&["Humour"])), ..Default::default() }, ..choice.clone() };
        let mut card = book(&["Fantasy", "Signed"]);
        set_fields(&mut card, &list(&[sf], false), &typed, &texts(&["Signed"]), 1_795_429_800);
        assert_eq!(card.tags, texts(&["Humour"]));
    }

    #[test]
    fn a_summary_and_an_identifier_of_another_book_are_taken_away_and_come_back() {
        let (tmp, lib, data) = library("wrong-ones");
        let wrong = "<p>The life of a whaler.</p>";
        let id = index::load(&data).unwrap()[0].id;
        let ids = |ids: &[(&str, &str)]| ids.iter().map(|(kind, id)| (kind.to_string(), id.to_string())).collect::<BTreeMap<String, String>>();
        let both = ids(&[("isbn", "9780306406157"), ("goodreads", "12")]);
        let (_, mut open) = Open::book(&lib, &data, id).unwrap();
        open.write(|card| (card.description, card.identifiers) = (Some(wrong.into()), both.clone())).unwrap();
        drop(open);
        let mut d = Decision { covers: vec![], cover_recommended: None, sources: BTreeMap::new(), ..decision() };
        d.proposed = Proposed { title: "Mort [4]".into(), summary_removed: true, identifiers_removed: ids(&[("isbn", "9780306406157")]), ..Default::default() };
        d.current.comments_len = wrong.chars().count();
        d.sources.insert("comments".into(), vec![Message::assistant("It tells of another book.")]);
        d.sources.insert("identifiers".into(), vec![Message::assistant("It is the omnibus's.")]);
        let card = Card::read(&lib.join("Terry Pratchett/Mort [4]")).unwrap();
        let written = |card: &Card, d: &Decision, choice: &BookChoice| {
            let mut card = card.clone();
            let fields = set_fields(&mut card, d, choice, &[], 1_795_429_800);
            (fields.join(" ").replace("series", "").trim().to_string(), card.description, card.identifiers.len())
        };
        let choice = BookChoice { status: "validated".into(), refused: vec!["series".into()], ..Default::default() };
        let refusing = |field: &str| BookChoice { refused: vec!["series".into(), field.into()], ..choice.clone() };
        assert_eq!(written(&card, &d, &choice), ("comments identifiers".into(), None, 1));
        // each refused by itself
        assert_eq!(written(&card, &d, &refusing("comments")), ("identifiers".into(), Some(wrong.into()), 1));
        assert_eq!(written(&card, &d, &refusing("identifiers")), ("comments".into(), None, 2));
        // a summary typed by hand takes the place of the one said wrong
        let typed = BookChoice { own: review::OwnValues { comments: Some("<p>Mine.</p>".into()), ..Default::default() }, ..choice.clone() };
        assert_eq!(written(&card, &d, &typed), ("comments identifiers".into(), Some("<p>Mine.</p>".into()), 1));
        // changed since the assistant spoke, neither is the one it meant
        let since = Card { description: Some("<p>Written since.</p>".into()), identifiers: ids(&[("isbn", "9780552131063")]), ..card.clone() };
        assert_eq!(written(&since, &d, &choice), (String::new(), Some("<p>Written since.</p>".into()), 1));

        // written in the library, with where it comes from, and taken back whole
        let none: Fetch = &|_| Err(AppError::new("coverUnavailable", "no network in tests"));
        apply_decision(&lib, &data, &d, &choice, 1_795_429_800, none).unwrap();
        let read = || Card::read(&lib.join(index::by_id(&data, id).unwrap().unwrap().folder)).unwrap();
        let now = read();
        assert_eq!((now.description.clone(), now.identifiers.clone()), (None, ids(&[("goodreads", "12")])));
        assert_eq!((now.sources["description"][0].str("reason"), now.sources["identifiers"][0].str("reason")), ("It tells of another book.", "It is the omnibus's."));
        assert_eq!(written(&now, &d, &choice).0, "", "written again, nothing changes");
        revert(&lib, &data, 7).unwrap();
        let back = read();
        assert_eq!((back.description.as_deref(), back.identifiers), (Some(wrong), both));
        assert!(!back.sources.contains_key("description") && !back.sources.contains_key("identifiers"));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_assistants_tags_are_written_as_the_books_whole_list() {
        use crate::sorting::proposal::Proposal;
        use review::Answer;
        let tmp = std::env::temp_dir().join(format!("armarius-apply-whole-tags-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (lib, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&lib, 0).unwrap();
        let texts = |tags: &[&str]| tags.iter().map(|tag| tag.to_string()).collect::<Vec<String>>();
        let (sf, wh) = ("Science Fiction", "Warhammer 40K");
        let books: [(&str, &[&str]); 5] = [("Rebel", &["Fantasy"]), ("Legion", &["Graphic Novel", sf, wh]), ("Signed", &["Fantasy", "Signed"]), ("Bare", &[]), ("Alone", &["Humour"])];
        for (title, tags) in books {
            let dir = lib.join(format!("Ann Author/{title}"));
            fs::create_dir_all(&dir).unwrap();
            Card { format: CARD_FORMAT, id: format!("card-{title}"), title: title.into(), authors: vec!["Ann Author".into()], tags: texts(tags), languages: vec!["eng".into()], ..Default::default() }
                .write(&dir)
                .unwrap();
        }
        index::scan(&lib, &data, |_, _| {}).unwrap();
        let number = |title: &str| index::by_card_id(&data, &format!("card-{title}")).unwrap().unwrap().id;
        let tags = |title: &str| {
            let mut tags = Card::read(&lib.join(format!("Ann Author/{title}"))).unwrap().tags;
            tags.sort();
            tags
        };
        rules::set(&lib, &rules::Rules { tags_protected: texts(&["Signed"]), ..Default::default() }).unwrap();

        // what the sources answered: nothing, but for "Alone", which two of them file under Fantasy
        fs::create_dir_all(review::cand_dir(&data, "mine")).unwrap();
        for (title, tags) in books {
            let n = number(title);
            let mut found = serde_json::json!({
                "id": n, "card": format!("card-{title}"),
                "current": { "id": n, "title": title, "authors": ["Ann Author"], "tags": tags, "languages": ["eng"], "comments_len": 500, "path": format!("Ann Author/{title}") },
            });
            if title == "Alone" {
                found["hardcover"] = serde_json::json!({ "genres": ["Fantasy"] });
                found["apple"] = serde_json::json!([{ "store": "us", "trackId": 1, "genres": ["Fantasy"] }]);
            }
            fs::write(review::cand_dir(&data, "mine").join(format!("{n}.json")), found.to_string()).unwrap();
        }
        let kept = rules::read(&lib).unwrap();
        review::create_collected(&data, "mine", "Mine", 1_795_429_800, &kept, review::Whose::default()).unwrap();

        // an assistant says the tags of four of them, and nothing of "Alone"
        let said = |tags: &[&str]| -> Proposal { serde_json::from_value(serde_json::json!({ "proposed": { "tags": tags }, "reasons": { "tags": "Its publisher files it so." } })).unwrap() };
        let words = [(number("Rebel"), said(&[sf, wh])), (number("Legion"), said(&[sf, wh])), (number("Signed"), said(&[sf])), (number("Bare"), said(&[sf, wh]))];
        let answers = review::propose(&data, "mine", &words.into(), &kept).unwrap();
        assert!(answers.values().all(|answer| matches!(answer, Answer::Kept { decision, .. } if decision.tags_replace)), "{answers:?}");
        // (the tag never replaced is in the list it is shown)
        assert!(matches!(&answers[&number("Signed")], Answer::Kept { decision, .. } if decision.proposed.tags == Some(texts(&[sf, "Signed"]))), "{answers:?}");
        let batch = review::load(&data, "mine").unwrap();
        assert!(!batch.batch.books.iter().find(|d| d.id == number("Alone")).unwrap().tags_replace);

        // since then the user lent the book, and never wants that tag replaced either
        let (_, mut open) = Open::book(&lib, &data, number("Signed")).unwrap();
        open.write(|card| card.tags.push("Lent".into())).unwrap();
        drop(open);
        rules::set(&lib, &rules::Rules { tags_protected: texts(&["Signed", "Lent"]), ..Default::default() }).unwrap();

        for (title, _) in books {
            review::set_choice(&data, "mine", number(title), BookChoice { status: "validated".into(), cover: Some("current".into()), ..Default::default() }).unwrap();
        }
        let none: Fetch = &|_| Err(AppError::new("coverUnavailable", "no network in tests"));
        let outcome = apply_batch(&lib, &data, "mine", 1_795_429_900, none, |_, _| {}).unwrap();
        assert_eq!((outcome.applied.len(), outcome.failed.len()), (5, 0), "{:?}", outcome.failed.iter().map(|f| (f.code, &f.detail)).collect::<Vec<_>>());
        // the list takes the place of the book's own; a tag taken away alone is written too
        assert_eq!((tags("Rebel"), tags("Legion")), (texts(&[sf, wh]), texts(&[sf, wh])));
        // the tags never replaced stay, the one the book got since among them
        assert_eq!(tags("Signed"), texts(&["Lent", sf, "Signed"]));
        // a book without a tag takes the list
        assert_eq!(tags("Bare"), texts(&[sf, wh]));
        // no assistant spoke of this one: the sources' tag is added to its own, as before
        assert_eq!(tags("Alone"), texts(&["Fantasy", "Humour"]));
        // what was written is taken back as any batch's is
        revert_in_batch(&lib, &data, "mine", number("Rebel")).unwrap();
        assert_eq!(tags("Rebel"), texts(&["Fantasy"]));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn writes_the_values_typed_in_place_of_the_proposal() {
        use review::{OwnSeries, OwnValues};
        let fresh = || Card {
            title: "Mort [4]".into(),
            authors: vec!["Terry Pratchett".into()],
            series: Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }),
            cycle: Some(SeriesRef { name: "Death".into(), index: Some(1.0) }),
            tags: vec!["Fantasy".into(), "Humour".into()],
            published: Some("1987-11-01".into()),
            ..Default::default()
        };
        let own = OwnValues {
            title: Some("  Mort,   a Discworld novel ".into()),
            series: Some(OwnSeries { name: "Discworld".into(), index: Some(6.0) }),
            cycle: Some(OwnSeries { name: " ".into(), index: None }),
            pubdate: Some("1987-11-12".into()),
            tags: Some(vec!["Humour".into(), " ".into()]),
            ..Default::default()
        };
        // typed values win over a refusal and over the title picked among the book's titles
        let choice = BookChoice { status: "validated".into(), refused: vec!["series".into(), "pubdate".into()], title: Some("Mortality".into()), own, ..Default::default() };
        let mut card = fresh();
        let fields = set_fields(&mut card, &decision(), &choice, &[], 1_795_429_800);
        assert_eq!(fields, vec!["title", "series", "cycle", "pubdate", "tags", "languages"]);
        assert_eq!(card.title, "Mort, a Discworld novel");
        assert_eq!(card.series, Some(SeriesRef { name: "Discworld".into(), index: Some(6.0) }));
        assert_eq!(card.cycle, None);
        // a day typed by hand is a change, where one from the sources is not
        assert_eq!(card.published.as_deref(), Some("1987-11-12"));
        assert_eq!(card.tags, vec!["Humour"]);
        assert_eq!(card.sources["series"][0].code, "manual");
        assert_eq!(card.sources["published"][0].code, "manual");
        // writing the same choice again changes nothing
        assert!(set_fields(&mut card, &decision(), &choice, &[], 1_795_429_900).is_empty());

        // a value that cannot be read is left out: the proposal goes on as if nothing was typed
        let unreadable = OwnValues { title: Some("  ".into()), pubdate: Some("soon".into()), ..Default::default() };
        let mut card = fresh();
        let choice = BookChoice { status: "validated".into(), refused: vec!["pubdate".into()], own: unreadable, ..Default::default() };
        let fields = set_fields(&mut card, &decision(), &choice, &[], 1_795_429_800);
        assert_eq!(card.title, "Mort");
        assert!(!fields.contains(&"pubdate".to_string()));
    }

    #[test]
    fn writes_a_summary_and_languages_typed_where_the_sources_found_none() {
        use review::OwnValues;
        // the sources found no summary, and a language the user refused
        let mut d = decision();
        d.proposed.comments_html = None;
        d.proposed.languages = vec![];
        let own = OwnValues { comments: Some(" <p>Death takes an apprentice.</p> ".into()), languages: Some(vec!["fra".into(), " ".into(), "eng".into()]), ..Default::default() };
        let choice = BookChoice { status: "validated".into(), refused: vec!["languages".into()], own, ..Default::default() };
        let mut card = Card { title: "Mort".into(), authors: vec!["Terry Pratchett".into()], ..Default::default() };
        let fields = set_fields(&mut card, &d, &choice, &[], 1_795_429_800);
        assert!(fields.contains(&"comments".to_string()) && fields.contains(&"languages".to_string()));
        assert_eq!(card.description.as_deref(), Some("<p>Death takes an apprentice.</p>"));
        assert_eq!(card.languages, vec!["fra", "eng"]);
        assert_eq!((card.sources["description"][0].code.as_str(), card.sources["languages"][0].code.as_str()), ("manual", "manual"));
        // an empty summary typed is left out: the book keeps its own
        let blank = BookChoice { status: "validated".into(), own: OwnValues { comments: Some("  ".into()), ..Default::default() }, ..Default::default() };
        let mut card = Card { description: Some("<p>Kept.</p>".into()), ..Default::default() };
        set_fields(&mut card, &d, &blank, &[], 1_795_429_800);
        assert_eq!(card.description.as_deref(), Some("<p>Kept.</p>"));
    }

    #[test]
    fn writes_the_cycle_of_a_batch_and_undoes_it() {
        use review::{OwnSeries, OwnValues};
        let (tmp, lib, data) = library("cycle");
        let id = index::load(&data).unwrap()[0].id;
        // what the sources answered: ISFDB places the book's series inside a saga
        let found = serde_json::json!({
            "id": id,
            "current": {"id": id, "title": "Mort [4]", "authors": ["Terry Pratchett"], "series": "Discworld", "series_index": 4.0, "pubdate": "1988-02-01", "languages": ["eng"]},
            "isfdb": [{"title": "Mort", "authors": ["Terry Pratchett"], "date": "1987-11-00", "type": "NOVEL", "series": "Death", "series_number": "1", "series_count": 5,
                       "saga": [{"name": "Discworld", "position": 4, "total": 41}]}],
        });
        fs::create_dir_all(review::cand_dir(&data, "death")).unwrap();
        fs::write(review::cand_dir(&data, "death").join(format!("{id}.json")), found.to_string()).unwrap();
        let batch = review::create_collected(&data, "death", "Death", 1_795_429_700, &Default::default(), Default::default()).unwrap();
        let proposed = &batch.batch.books[0].proposed;
        assert_eq!((proposed.cycle.as_deref(), proposed.cycle_index), (Some("Discworld"), Some(4.0)));
        let card = || Card::read(&lib.join(index::by_id(&data, id).unwrap().unwrap().folder)).unwrap();
        let none = |_: &Cover| -> AppResult<Vec<u8>> { panic!("no download expected") };
        let validated = |own: OwnValues, refused: &[&str]| BookChoice {
            status: "validated".into(),
            cover: Some("current".into()),
            refused: refused.iter().map(|r| r.to_string()).collect(),
            own,
            ..Default::default()
        };

        // the proposed cycle and its number are written with the rest, with where they come from
        review::set_choice(&data, "death", id, validated(OwnValues::default(), &[])).unwrap();
        let outcome = apply_batch(&lib, &data, "death", 1_795_429_800, &none, |_, _| {}).unwrap();
        assert!(outcome.failed.is_empty());
        assert_eq!(outcome.applied[0].applied.fields, vec!["title", "series", "cycle", "pubdate"]);
        assert_eq!(card().series, Some(SeriesRef { name: "Death".into(), index: Some(1.0) }));
        assert_eq!(card().cycle, Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }));
        assert_eq!(card().sources["cycle"].iter().map(|m| m.code.as_str()).collect::<Vec<_>>(), vec!["isfdb", "isfdbSagaPlace"]);
        assert_eq!(review::load(&data, "death").unwrap().choices[&id].status, "applied");
        // undone: the book has no cycle again, and waits to be reviewed
        let book = revert_in_batch(&lib, &data, "death", id).unwrap();
        assert_eq!(book.title, "Mort [4]");
        assert_eq!((card().cycle, card().series), (None, Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) })));
        assert!(!card().sources.contains_key("cycle"));
        assert_eq!(review::load(&data, "death").unwrap().choices[&id].status, "pending");

        // a refused cycle is not written
        review::set_choice(&data, "death", id, validated(OwnValues::default(), &["cycle"])).unwrap();
        let outcome = apply_batch(&lib, &data, "death", 1_795_429_900, &none, |_, _| {}).unwrap();
        assert_eq!(outcome.applied[0].applied.fields, vec!["title", "series", "pubdate"]);
        assert_eq!(card().cycle, None);
        revert_in_batch(&lib, &data, "death", id).unwrap();

        // a cycle and its number typed by hand are written in place of the proposal's
        let typed = OwnValues { cycle: Some(OwnSeries { name: " Ankh-Morpork ".into(), index: Some(2.5) }), ..Default::default() };
        review::set_choice(&data, "death", id, validated(typed, &[])).unwrap();
        apply_batch(&lib, &data, "death", 1_795_430_000, &none, |_, _| {}).unwrap();
        assert_eq!(card().cycle, Some(SeriesRef { name: "Ankh-Morpork".into(), index: Some(2.5) }));
        assert_eq!(card().sources["cycle"][0].code, "manual");
        // "no cycle" typed by hand takes it away; undoing that gives back the cycle and its number
        let emptied = OwnValues { cycle: Some(OwnSeries::default()), ..Default::default() };
        review::set_choice(&data, "death", id, validated(emptied, &[])).unwrap();
        let outcome = apply_batch(&lib, &data, "death", 1_795_430_100, &none, |_, _| {}).unwrap();
        assert_eq!(outcome.applied[0].applied.fields, vec!["cycle"]);
        assert_eq!(card().cycle, None);
        revert_in_batch(&lib, &data, "death", id).unwrap();
        assert_eq!(card().cycle, Some(SeriesRef { name: "Ankh-Morpork".into(), index: Some(2.5) }));
        assert_eq!(card().sources["cycle"][0].code, "manual");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn keeps_covers_in_reserve_and_swaps_them() {
        let (tmp, lib, data) = library("spare");
        // (the book's first cover let go on the user's word, for a reserve that starts empty)
        let choice = BookChoice { status: "validated".into(), drop_current: true, ..Default::default() };
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        let (_, book) = apply_decision(&lib, &data, &decision(), &choice, 1_795_429_800, &fetch).unwrap();
        let book = book.unwrap();
        let dir = lib.join(&book.path);
        // a second cover the user liked is kept next to the book, once
        let liked = BookChoice { status: "validated".into(), reserve: vec![decision().covers[0].key.clone(), "current".into()], cover: Some("current".into()), ..Default::default() };
        let spare = |_: &Cover| Ok(jpeg(60, 90, 90));
        apply_decision(&lib, &data, &decision(), &liked, 1_795_429_850, &spare).unwrap();
        apply_decision(&lib, &data, &decision(), &liked, 1_795_429_860, &spare).unwrap();
        assert_eq!(spare_covers(&dir).iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/")).collect::<Vec<_>>(), vec!["extras/cover-reserve.jpg"]);
        assert_eq!(fs::read(dir.join("extras/cover-reserve.jpg")).unwrap(), jpeg(60, 90, 90));
        // put in use, it becomes the cover and the cover it replaces goes into the reserve
        let swapped = crate::folder::edit::use_spare(&lib, &data, book.id, "extras/cover-reserve.jpg", 1_795_429_870).unwrap();
        assert!(swapped.has_cover);
        assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), jpeg(60, 90, 90));
        assert_eq!(fs::read(dir.join("extras/cover-reserve.jpg")).unwrap(), jpeg(40, 60, 200));
        assert_eq!(crate::folder::edit::use_spare(&lib, &data, swapped.id, "../cover.jpg", 1_795_429_880).unwrap_err().code, "notFound");
        assert_eq!(
            crate::folder::edit::spares(&lib, &data, swapped.id).unwrap().iter().map(|s| (s.name.clone(), s.w, s.h)).collect::<Vec<_>>(),
            vec![("extras/cover-reserve.jpg".to_string(), 40, 60)]
        );
        crate::folder::edit::use_spare(&lib, &data, swapped.id, "extras/cover-reserve.jpg", 1_795_429_890).unwrap();
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn keeps_the_replaced_cover_unless_told_to_let_it_go() {
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        // the user agreed to let it go: the cover replaced is only in the history
        let (tmp, lib, data) = library("replaced-not-kept");
        let choice = BookChoice { status: "validated".into(), cover: Some("apple-1".into()), drop_current: true, ..Default::default() };
        let book = apply_decision(&lib, &data, &decision(), &choice, 1_795_429_800, &fetch).unwrap().1.unwrap();
        assert!(spare_covers(&lib.join(&book.path)).is_empty());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);

        // nothing said: the book's own cover stays next to it, in reserve
        let (tmp, lib, data) = library("replaced-kept");
        let choice = BookChoice { status: "validated".into(), cover: Some("apple-1".into()), ..Default::default() };
        let book = apply_decision(&lib, &data, &decision(), &choice, 1_795_429_800, &fetch).unwrap().1.unwrap();
        let dir = lib.join(&book.path);
        assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), jpeg(40, 60, 200));
        assert_eq!(spare_covers(&dir).len(), 1);
        assert_eq!(fs::read(dir.join("extras/cover-reserve.jpg")).unwrap(), jpeg(20, 30, 10));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// "Let it go" was said of the cover the review showed: one the user gave the book since is
    /// kept in reserve all the same when the batch's takes its place.
    #[test]
    fn a_cover_given_since_the_batch_was_made_is_kept_in_reserve_whatever_was_said_of_the_earlier() {
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        let choice = BookChoice { status: "validated".into(), drop_current: true, ..Default::default() };
        let mut d = decision();
        d.current.cover = Some(CoverSize { w: 20, h: 30, bytes: None });
        for since in [true, false] {
            let (tmp, lib, data) = library(&format!("cover-since-{since}"));
            let own = jpeg(50, 70, 120);
            if since {
                let picture = tmp.join("own.jpg");
                fs::write(&picture, &own).unwrap();
                edit::set_cover(&lib, &data, index::load(&data).unwrap()[0].id, &picture, 1_795_429_700).unwrap();
            }
            let dir = lib.join(&index::load(&data).unwrap()[0].path);
            let given = fs::read(dir.join(COVER_FILE)).unwrap();
            let book = apply_decision(&lib, &data, &d, &choice, 1_795_429_800, &fetch).unwrap().1.unwrap();
            let dir = lib.join(&book.path);
            assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), jpeg(40, 60, 200));
            assert_eq!(spare_covers(&dir).iter().any(|spare| fs::read(spare).unwrap() == given), since);
            index::close(&data);
            let _ = fs::remove_dir_all(&tmp);
        }
    }

    /// Session 75d of the audit, point 4 (seen by session 67): taken back, a batch left the book's
    /// own cover twice (in use, and the copy it had kept in reserve) and lost the shop's.
    #[test]
    fn a_batch_taken_back_leaves_its_first_cover_once_and_keeps_the_one_it_put_in_reserve() {
        let (tmp, lib, data) = library("taken-back-cover");
        let id = index::load(&data).unwrap()[0].id;
        keep_batch(&data, "shop", decision(), &[(7, "book-7")]);
        let (first, shop) = (jpeg(20, 30, 10), jpeg(40, 60, 200));
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        apply_batch(&lib, &data, "shop", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        let dir = || lib.join(index::by_id(&data, id).unwrap().unwrap().folder);
        let in_reserve = |dir: &Path, bytes: &[u8]| spare_covers(dir).iter().filter(|p| fs::read(p).unwrap() == bytes).count();
        // written: the shop's cover in use, the book's own in reserve
        assert_eq!(fs::read(dir().join(COVER_FILE)).unwrap(), shop);
        assert_eq!(in_reserve(&dir(), &first), 1);

        revert_in_batch(&lib, &data, "shop", 7).unwrap();
        let dir = dir();
        // its own cover, once: in use, no copy of it left in reserve
        assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), first);
        assert_eq!(in_reserve(&dir, &first), 0);
        // the shop's cover is kept, in reserve, where the book's page offers it again
        assert_eq!(in_reserve(&dir, &shop), 1);
        assert_eq!(spare_covers(&dir).len(), 1);
        assert!(!dir.join(HISTORY_DIR).exists());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Session 75d of the audit, point 5: a choice that could not be noted after its book was
    /// written stopped the batch there, the books after it not written and nothing said.
    #[test]
    fn a_batch_whose_choice_cannot_be_noted_writes_every_book_and_says_so_at_the_end() {
        let (tmp, lib, data, alpha) = two_validated("choice-not-noted");
        // the choices cannot be written any more once the first book is under way: a folder
        // stands where their file was
        let choices = data.join("sorting").join("two").join("choices.json");
        let fetch = |_: &Cover| {
            let _ = fs::remove_file(&choices);
            fs::create_dir_all(choices.join("in the way")).unwrap();
            Ok(jpeg(40, 60, 200))
        };
        let told = std::cell::RefCell::new(vec![]);
        let outcome = apply_batch(&lib, &data, "two", 1_795_429_800, &fetch, |done, all| told.borrow_mut().push((done, all))).unwrap();
        let told = told.into_inner();
        // both books written, and counted
        assert_eq!(outcome.applied.iter().map(|w| w.book).collect::<Vec<_>>(), vec![7, alpha]);
        assert_eq!(Card::read(&lib.join("Terry Pratchett/Mort")).unwrap().title, "Mort");
        assert_eq!(Card::read(&lib.join("Ann Author/Alpha, the First")).unwrap().title, "Alpha, the First");
        // what could not be noted is said, book by book, once all were done
        assert_eq!(outcome.failed.iter().map(|f| (f.book, f.title.as_str())).collect::<Vec<_>>(), vec![(7, "Mort"), (alpha, "Alpha, the First")]);
        assert!(outcome.failed.iter().all(|f| !f.detail.is_empty() && f.code == "choiceNotNoted"));
        assert_eq!(told, vec![(0, 2), (1, 2), (2, 2)]);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Two books of a made-up library in one batch, both validated: the batch's book 7 ("Mort [4]",
    /// whose cover is downloaded) and "Alpha", written after it. Its data folder, and Alpha's number.
    fn two_validated(name: &str) -> (PathBuf, PathBuf, PathBuf, i64) {
        let (tmp, lib, data) = library(name);
        plain_book(&lib, "Ann Author/Alpha", "card-alpha", "Alpha");
        index::scan(&lib, &data, |_, _| {}).unwrap();
        let alpha = index::by_card_id(&data, "card-alpha").unwrap().unwrap().id;
        let second = Decision {
            id: alpha,
            path: "Ann Author/Alpha".into(),
            current: crate::sorting::CurrentView { title: "Alpha".into(), ..Default::default() },
            proposed: Proposed { title: "Alpha, the First".into(), authors: vec!["Ann Author".into()], ..Default::default() },
            ..Default::default()
        };
        let batch = ReviewBatch {
            id: "two".into(),
            library_ids: true,
            batch: crate::sorting::Batch { books: vec![decision(), second], ..Default::default() },
            cards: [(7, "book-7".to_string()), (alpha, "card-alpha".to_string())].into(),
            ..Default::default()
        };
        let folder = data.join("sorting").join("two");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("batch.json"), serde_json::to_vec(&batch).unwrap()).unwrap();
        for book in [7, alpha] {
            review::set_choice(&data, "two", book, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
        }
        (tmp, lib, data, alpha)
    }

    /// Session C4 of the audit, the [thought] tried first: the batch was read once, at the start,
    /// so a choice the user changed while it was being written was written over by the older one,
    /// and the book written although the user had taken their word back.
    #[test]
    fn a_choice_changed_while_a_batch_is_written_is_followed_and_kept() {
        let (tmp, lib, data, alpha) = two_validated("changed-meanwhile");
        // while the first book's cover is downloaded: "Alpha" is put aside, and a title typed for
        // the book under way
        let typed = review::OwnValues { title: Some("Mort, typed meanwhile".into()), ..Default::default() };
        let fetch = |_: &Cover| {
            review::set_choice(&data, "two", alpha, BookChoice { status: "skipped".into(), ..Default::default() }).unwrap();
            review::set_choice(&data, "two", 7, BookChoice { status: "validated".into(), own: typed.clone(), ..Default::default() }).unwrap();
            Ok(jpeg(40, 60, 200))
        };
        let outcome = apply_batch(&lib, &data, "two", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        assert_eq!((outcome.applied.iter().map(|w| w.book).collect::<Vec<_>>(), outcome.failed.len()), (vec![7], 0));
        assert_eq!(Card::read(&lib.join("Ann Author/Alpha")).unwrap().title, "Alpha");
        let choices = review::load(&data, "two").unwrap().choices;
        assert_eq!(choices[&alpha].status, "skipped");
        // the book under way was written as it was chosen when its turn came; what was typed since
        // is kept, still to be written, and the entry that takes the writing back is noted
        assert_eq!(Card::read(&lib.join("Terry Pratchett/Mort")).unwrap().title, "Mort");
        assert_eq!((choices[&7].status.as_str(), &choices[&7].own, choices[&7].history.as_deref()), ("validated", &typed, Some("20261123T103000Z")));
        let none = |_: &Cover| -> AppResult<Vec<u8>> { panic!("no download expected") };
        apply_batch(&lib, &data, "two", 1_795_429_900, &none, |_, _| {}).unwrap();
        assert_eq!(Card::read(&lib.join("Terry Pratchett/Mort, typed meanwhile")).unwrap().title, "Mort, typed meanwhile");
        assert_eq!(review::load(&data, "two").unwrap().choices[&7].status, "applied");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The other half of the same [thought]: nothing kept a batch from being written twice at once.
    #[test]
    fn a_batch_is_not_written_twice_at_once() {
        let (tmp, lib, data, _) = two_validated("twice-at-once");
        let asked_again = std::cell::RefCell::new(None);
        let fetch = |_: &Cover| {
            if asked_again.borrow().is_none() {
                *asked_again.borrow_mut() = Some(Err("not answered".to_string()));
                let keep = |_: &Cover| Ok(jpeg(40, 60, 200));
                let second = apply_batch(&lib, &data, "two", 1_795_429_801, &keep, |_, _| {});
                *asked_again.borrow_mut() = Some(second.map(|o| o.applied.len()).map_err(|e| e.code.to_string()));
            }
            Ok(jpeg(40, 60, 200))
        };
        let outcome = apply_batch(&lib, &data, "two", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        assert_eq!(*asked_again.borrow(), Some(Err("alreadyRunning".to_string())));
        assert_eq!((outcome.applied.len(), outcome.failed.len()), (2, 0));
        // written once: one entry in the book's history
        assert_eq!(history(&lib.join("Terry Pratchett/Mort")).len(), 1);
        // and once it is over the batch can be written again
        assert!(apply_batch(&lib, &data, "two", 1_795_429_900, &fetch, |_, _| {}).unwrap().applied.is_empty());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_failed_cover_writes_nothing() {
        let (tmp, lib, data) = library("cover");
        let dir = lib.join("Terry Pratchett/Mort [4]");
        let before = fs::read(dir.join(CARD_FILE)).unwrap();
        let choice = BookChoice { status: "validated".into(), ..Default::default() };
        let fails = |_: &Cover| -> AppResult<Vec<u8>> { Err(AppError::new("coverUnavailable", "down")) };
        assert_eq!(apply_decision(&lib, &data, &decision(), &choice, 1, &fails).unwrap_err().code, "coverUnavailable");
        assert_eq!(fs::read(dir.join(CARD_FILE)).unwrap(), before);
        assert!(!dir.join(HISTORY_DIR).exists());
        // keeping the current cover: only the fields are written; tags are added, not replaced
        let keep = BookChoice { status: "validated".into(), cover: Some("current".into()), ..Default::default() };
        let (applied, _) = apply_decision(&lib, &data, &decision(), &keep, 1, &fails).unwrap();
        assert_eq!(applied.fields, vec!["title", "pubdate", "tags"]);
        assert_eq!(Card::read(&lib.join(&applied.folder)).unwrap().tags, vec!["Fantasy", "Humour", "Novel"]);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn checks_covers_and_their_addresses() {
        let cover = Cover { w: 40, h: 60, ..Default::default() };
        assert!(checked_jpeg(&jpeg(40, 60, 1), &cover).is_ok());
        assert!(checked_jpeg(&jpeg(20, 30, 1), &cover).is_err());
        assert!(checked_jpeg(b"<html>not found</html>", &cover).is_err());
        let mut png = Vec::new();
        image::RgbImage::new(40, 60).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let converted = checked_jpeg(&png, &cover).unwrap();
        assert_eq!(image::guess_format(&converted).unwrap(), ImageFormat::Jpeg);
        // a source that serves AVIF: decoded by the window, then checked like the others
        crate::avif::tests::window_stand_in();
        let served = checked_jpeg(&crate::avif::tests::avif(40, 60), &cover).unwrap();
        assert_eq!(image::load_from_memory(&served).unwrap().height(), 60);
        assert!(checked_jpeg(&crate::avif::tests::avif(77, 60), &cover).unwrap_err().contains("AVIF"));
        assert!(checked_jpeg(&crate::avif::tests::avif(20, 30), &cover).unwrap_err().contains("unexpected image"));
        assert!(host_allowed("https://is1-ssl.mzstatic.com/image/x.jpg"));
        assert!(host_allowed("https://covers.openlibrary.org/b/id/1-L.jpg"));
        assert!(!host_allowed("http://covers.openlibrary.org/b/id/1-L.jpg"));
        assert!(!host_allowed("https://evil.example/mzstatic.com/x.jpg"));
        assert!(!host_allowed("https://mzstatic.com.evil.example/x.jpg"));
        assert!(!host_allowed("https://192.168.1.1/x.jpg"));
    }

    #[test]
    fn a_cover_that_never_ends_is_stopped_at_its_limit() {
        // (`download_cover` keeps the addresses of its six sites only: the server here is asked
        // through what it calls after)
        let (url, _) = crate::net::testing::endless();
        let cover = Cover { w: 40, h: 60, full: url.clone(), ..Default::default() };
        let error = download_from(&[url], &cover, 1 << 20).unwrap_err();
        assert_eq!(error.code, "coverUnavailable");
        assert!(error.detail.ends_with("the answer is larger than 1 MB: the download was stopped there"), "{}", error.detail);
    }

    #[test]
    fn a_jpeg_cover_too_large_to_decode_whole_is_checked_smaller_and_kept_whole() {
        // 30,000 pixels a side: beyond what is decoded whole, checked at an eighth of its size
        let huge = crate::convert::bounds::jpeg_said(30_000, 30_000);
        assert_eq!(checked_jpeg(&huge, &Cover { w: 30_000, h: 30_000, ..Default::default() }).unwrap(), huge);
        // and still refused when it is not the size the source announced
        assert!(checked_jpeg(&huge, &Cover { w: 40_000, h: 40_000, ..Default::default() }).is_err());
    }

    #[test]
    fn a_series_without_a_number_is_written_without_one_and_nought_stays_nought() {
        let choice = BookChoice { status: "validated".into(), ..Default::default() };
        let proposing = |index: Option<f64>| Decision { proposed: Proposed { series_index: index, ..decision().proposed }, ..decision() };
        let card = |index: Option<f64>| Card { title: "Mort".into(), authors: vec!["Terry Pratchett".into()], series: Some(SeriesRef { name: "Discworld".into(), index }), ..Default::default() };
        let in_series = |card: &Card| card.series.as_ref().map(|s| (s.name.clone(), s.index));
        let changed = |fields: Vec<String>| fields.contains(&"series".to_string());
        // proposed without a number: the number the card had goes, a 1 as any other
        for had in [Some(1.0), Some(0.0), Some(4.0)] {
            let mut c = card(had);
            assert!(changed(set_fields(&mut c, &proposing(None), &choice, &[], 0)));
            assert_eq!(in_series(&c), Some(("Discworld".to_string(), None)));
            // written so, and read back so: no number in the card, not a 1
            let kept = serde_json::to_value(&c).unwrap();
            assert_eq!(kept["series"], serde_json::json!({ "name": "Discworld" }));
            assert_eq!(in_series(&serde_json::from_value::<Card>(kept).unwrap()), Some(("Discworld".to_string(), None)));
            // (said twice, written once)
            assert!(!changed(set_fields(&mut c, &proposing(None), &choice, &[], 0)));
        }
        // nought and one are numbers: proposed, they are written; the card's own stay where the
        // proposal says them again
        for number in [0.0, 1.0] {
            let mut c = card(None);
            assert!(changed(set_fields(&mut c, &proposing(Some(number)), &choice, &[], 0)));
            assert_eq!(in_series(&c), Some(("Discworld".to_string(), Some(number))));
            assert!(!changed(set_fields(&mut c, &proposing(Some(number)), &choice, &[], 0)));
            assert_eq!(serde_json::to_value(&c).unwrap()["series"]["index"], serde_json::json!(number));
        }
        // the series refused by the user: the card keeps what it had
        let mut c = card(Some(1.0));
        set_fields(&mut c, &proposing(None), &BookChoice { status: "validated".into(), refused: vec!["series".into()], ..Default::default() }, &[], 0);
        assert_eq!(in_series(&c), Some(("Discworld".to_string(), Some(1.0))));
        // typed in "To organize" with its number left empty, over a proposal that gave one
        let own = review::OwnValues { series: Some(review::OwnSeries { name: " Discworld ".into(), index: None }), ..Default::default() };
        let mut c = card(Some(1.0));
        assert!(changed(set_fields(&mut c, &decision(), &BookChoice { status: "validated".into(), own: own.clone(), ..Default::default() }, &[], 0)));
        assert_eq!((in_series(&c), c.sources["series"][0].code.as_str()), (Some(("Discworld".to_string(), None)), "manual"));
        // and a cycle's number likewise
        let own = review::OwnValues { cycle: Some(review::OwnSeries { name: "Death".into(), index: None }), ..Default::default() };
        let mut c = Card { cycle: Some(SeriesRef { name: "Death".into(), index: Some(1.0) }), ..card(Some(4.0)) };
        set_fields(&mut c, &decision(), &BookChoice { status: "validated".into(), own, ..Default::default() }, &[], 0);
        assert_eq!(c.cycle, Some(SeriesRef { name: "Death".into(), index: None }));
    }

    /// The card of the only book of `library`, wherever its folder is now.
    fn mort(lib: &Path, data: &Path) -> Card {
        Card::read(&mort_dir(lib, data)).unwrap()
    }

    fn mort_dir(lib: &Path, data: &Path) -> PathBuf {
        lib.join(index::by_card_id(data, "book-7").unwrap().unwrap().folder)
    }

    /// What the card of `library` said the day a batch was made.
    fn that_day() -> crate::sorting::CurrentView {
        crate::sorting::CurrentView {
            title: "Mort [4]".into(),
            authors: vec!["Terry Pratchett".into()],
            series: Some("Discworld".into()),
            series_index: Some(4.0),
            pubdate: Some("1988-02-01".into()),
            tags: vec!["Fantasy".into(), "Humour".into()],
            languages: vec!["eng".into()],
            ..Default::default()
        }
    }

    /// The review of 2026-12-28: a proposal starts as a copy of the card, so a title and a series
    /// corrected by hand after the sources were asked went back to the old ones with the cover.
    #[test]
    fn a_batch_leaves_what_was_changed_since_it_was_made() {
        let (tmp, lib, data) = library("changed-since");
        let id = index::by_card_id(&data, "book-7").unwrap().unwrap().id;
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        // the sources found a cover and a date; the rest is as the card had it
        let mut d = decision();
        d.current = that_day();
        d.proposed = Proposed { title: "Mort [4]".into(), tags: None, ..d.proposed };
        keep_batch(&data, "cover", d.clone(), &[(7, "book-7")]);
        // and another batch, whose sources propose another title too
        let mut titled = d;
        titled.proposed.title = "Mort".into();
        (titled.covers, titled.cover_recommended) = (vec![], None);
        keep_batch(&data, "title", titled, &[(7, "book-7")]);

        let (_, mut open) = Open::book(&lib, &data, id).unwrap();
        open.write(|c| {
            c.title = "Mort, corrected by hand".into();
            c.authors = vec!["Sir Terry Pratchett".into()];
            c.series = Some(SeriesRef { name: "Death".into(), index: Some(1.0) });
            c.languages = vec!["fra".into()];
        })
        .unwrap();
        drop(open);
        let as_by_hand = |card: Card| {
            assert_eq!((card.title.as_str(), card.authors.join(" & ").as_str()), ("Mort, corrected by hand", "Sir Terry Pratchett"));
            assert_eq!((card.series, card.languages), (Some(SeriesRef { name: "Death".into(), index: Some(1.0) }), vec!["fra".to_string()]));
        };

        let done = apply_batch(&lib, &data, "cover", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        as_by_hand(mort(&lib, &data));
        // what the sources did find is written, and there is nothing to say: they proposed none of the rest
        assert_eq!((done.applied[0].applied.fields.clone(), done.applied[0].applied.cover), (vec!["pubdate".to_string()], true));
        assert!(done.failed.is_empty(), "{:?}", done.failed.iter().map(|f| (f.code, &f.detail)).collect::<Vec<_>>());

        // a title they do propose, changed by hand since: it stays, and the batch says so
        let done = apply_batch(&lib, &data, "title", 1_795_429_900, &fetch, |_, _| {}).unwrap();
        as_by_hand(mort(&lib, &data));
        assert_eq!(done.applied.len(), 1);
        assert_eq!(done.failed.iter().map(|f| (f.book, f.title.as_str(), f.code, f.detail.as_str())).collect::<Vec<_>>(), [(7, "Mort, corrected by hand", "changedSince", "title")]);
        assert_eq!(review::load(&data, "title").unwrap().choices[&7].status, "applied");

        // typed in the batch, it is the user's last word
        let own = review::OwnValues { title: Some("Mort, typed".into()), ..Default::default() };
        review::set_choice(&data, "title", 7, BookChoice { status: "validated".into(), own, ..Default::default() }).unwrap();
        let done = apply_batch(&lib, &data, "title", 1_795_430_000, &fetch, |_, _| {}).unwrap();
        assert_eq!((mort(&lib, &data).title.as_str(), done.failed.len()), ("Mort, typed", 0));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn each_field_changed_since_the_batch_was_made_stays() {
        let day = Card {
            title: "Mort [4]".into(),
            authors: vec!["Terry Pratchett".into()],
            series: Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }),
            published: Some("1988-02-01".into()),
            tags: vec!["Fantasy".into(), "Humour".into()],
            languages: vec!["eng".into()],
            ..Default::default()
        };
        // the sources propose another value for each of them
        let mut d = Decision { current: that_day(), ..decision() };
        d.proposed = Proposed {
            title: "Mort".into(),
            authors: vec!["T. Pratchett".into()],
            series: Some("The Discworld".into()),
            series_index: Some(4.0),
            cycle: Some("Death".into()),
            cycle_index: Some(1.0),
            pubdate: Some("1987-11-01".into()),
            comments_html: Some("<p>Found.</p>".into()),
            languages: vec!["fra".into()],
            ..Default::default()
        };
        let choice = BookChoice { status: "validated".into(), ..Default::default() };
        let all = ["title", "authors", "series", "cycle", "pubdate", "comments", "languages"];
        assert_eq!(set_fields(&mut day.clone(), &d, &choice, &[], 9), all);
        type Change = fn(&mut Card);
        let changes: [(&str, Change); 7] = [
            ("title", |c| c.title = "Mine".into()),
            ("authors", |c| c.authors = vec!["Mine".into()]),
            ("series", |c| c.series = None),
            ("cycle", |c| c.cycle = Some(SeriesRef { name: "Mine".into(), index: None })),
            ("pubdate", |c| c.published = Some("1988-02-14".into())),
            ("comments", |c| c.description = Some("<p>Mine.</p>".into())),
            ("languages", |c| c.languages = vec!["deu".into()]),
        ];
        for (field, change) in changes {
            let mut card = day.clone();
            change(&mut card);
            let others: Vec<&str> = all.into_iter().filter(|f| *f != field).collect();
            assert_eq!(set_fields(&mut card, &d, &choice, &[], 9), others, "{field} changed since");
        }
        // a title picked in the batch among the book's is the user's word, as one typed is
        let mut card = Card { title: "Mine".into(), ..day.clone() };
        set_fields(&mut card, &d, &BookChoice { title: Some("Mort: A Novel".into()), ..choice.clone() }, &[], 9);
        assert_eq!(card.title, "Mort: A Novel");
        // a batch that does not say what the card was is written as it always was
        let blind = Decision { current: Default::default(), ..d.clone() };
        assert_eq!(set_fields(&mut Card { title: "Mine".into(), ..day.clone() }, &blind, &choice, &[], 9), all);

        // the tags: those given and those taken away since stay so, the list is written for the rest
        let texts = |tags: &[&str]| tags.iter().map(|tag| tag.to_string()).collect::<Vec<String>>();
        let since = |replace: bool, list: &[&str]| {
            let mut d = Decision { tags_replace: replace, ..d.clone() };
            d.proposed.tags = Some(texts(list));
            let mut card = Card { tags: texts(&["Fantasy", "Lent"]), ..day.clone() };
            set_fields(&mut card, &d, &choice, &[], 9);
            card.tags.sort();
            card.tags
        };
        assert_eq!(since(false, &["Fantasy", "Humour", "Novel"]), ["Fantasy", "Lent", "Novel"]);
        assert_eq!(since(true, &["Humour", "Novel"]), ["Lent", "Novel"]);
    }

    /// A saga's order numbers its books again over the numbers another order wrote; a number typed
    /// by hand since it was made stays.
    #[test]
    fn an_order_numbers_again_what_another_wrote_and_leaves_what_was_typed() {
        let mut d = Decision { current: that_day(), ..decision() };
        d.proposed = Proposed { title: "Mort [4]".into(), series: Some("Discworld".into()), series_index: Some(7.0), ..Default::default() };
        d.sources = BTreeMap::from([("seriesIndex".to_string(), vec![Message::assistant("The story's order.")])]);
        let choice = BookChoice { status: "validated".into(), refused: order::left_alone(&d), ..Default::default() };
        for (from, number, left) in [(Message::assistant("The order of publication."), 7.0, vec![]), (Message::new("manual"), 9.0, vec!["series"])] {
            let series = Some(SeriesRef { name: "Discworld".into(), index: Some(9.0) });
            let mut card = Card { title: "Mort [4]".into(), series, sources: BTreeMap::from([("series".to_string(), vec![from])]), ..Default::default() };
            assert_eq!(left_as_they_are(&card, &d, &choice, &[], true), left);
            set_fields_of(&mut card, &d, &choice, &[], true, 9);
            assert_eq!(card.series.unwrap().index, Some(number));
        }
    }

    /// The stars a list of readings brings have their own entry: taken back, they go with it.
    #[test]
    fn stars_brought_by_a_list_of_readings_go_when_that_is_taken_back() {
        let (tmp, lib, data) = library("stars-brought");
        let id = index::by_card_id(&data, "book-7").unwrap().unwrap().id;
        let before = mort(&lib, &data);
        let (_, mut open) = Open::book(&lib, &data, id).unwrap();
        edit::bring(&mut open, id, &edit::Brought { status: Some("read"), rating: Some(4.0), ..Default::default() }, "Babelio", 1_795_500_000).unwrap().unwrap();
        drop(open);
        assert_eq!(mort(&lib, &data).rating, Some(4.0));
        edit::undo(&lib, &data, id).unwrap();
        let now = mort(&lib, &data);
        assert_eq!((now.rating, now.reading), (before.rating, before.reading));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Taken back, by the batch or by "Undo the last change", a change takes with it neither the
    /// mark, nor the place reached, nor the stars set after it: those keep no entry in `history/`.
    #[test]
    fn taking_back_a_change_leaves_the_mark_and_the_stars_set_since() {
        let (tmp, lib, data) = library("marks-since");
        let none: Fetch = &|_: &Cover| Ok(jpeg(40, 60, 200));
        let id = index::by_card_id(&data, "book-7").unwrap().unwrap().id;
        type Set = fn(&Path, &Path, i64);
        let read: Set = |lib, data, id| drop(edit::set_read(lib, data, id, true, 1_795_500_000).unwrap());
        let place: Set = |lib, data, id| drop(edit::mark_reading(lib, data, id, 40, 1_795_500_000).unwrap());
        // (as an e-reader's stars are taken)
        let stars: Set = |lib, data, id| {
            let (_, mut open) = Open::book(lib, data, id).unwrap();
            open.write(|card| {
                card.rating = Some(4.0);
                card.changed.insert("rating".into(), card::iso(1_795_500_000));
            })
            .unwrap();
        };
        let said = |card: &Card| (card.reading.clone(), card.rating, card.changed.get("reading").cloned(), card.changed.get("rating").cloned());
        for (n, set) in [read, place, stars].into_iter().enumerate() {
            for by_the_batch in [true, false] {
                // (an edit made after the mark: the mark is then in that edit's entry too)
                for edited_after in [false, true] {
                    let what = format!("mark {n}, by the batch {by_the_batch}, edited after {edited_after}");
                    let name = format!("marks-{n}-{by_the_batch}-{edited_after}");
                    let before = mort(&lib, &data);
                    keep_batch(&data, &name, decision(), &[(7, "book-7")]);
                    apply_batch(&lib, &data, &name, 1_795_429_800, none, |_, _| {}).unwrap();
                    set(&lib, &data, id);
                    let since = said(&mort(&lib, &data));
                    assert_ne!(since, said(&before), "{what}");
                    if edited_after {
                        let (_, mut open) = Open::book(&lib, &data, id).unwrap();
                        open.keep(1_795_600_000, false).unwrap();
                        open.write(|card| card.publisher = Some("Corgi".into())).unwrap();
                    }
                    if by_the_batch {
                        revert_in_batch(&lib, &data, &name, 7).unwrap();
                        if edited_after {
                            assert_eq!(said(&mort(&lib, &data)), since, "{what}");
                            edit::undo(&lib, &data, id).unwrap();
                        }
                    } else {
                        for _ in 0..=usize::from(edited_after) {
                            edit::undo(&lib, &data, id).unwrap();
                        }
                    }
                    let now = mort(&lib, &data);
                    assert_eq!(said(&now), since, "{what}");
                    assert_eq!((now.title.as_str(), now.publisher.as_deref()), ("Mort [4]", None), "{what}");
                    // as it was, for the next
                    let (_, mut open) = Open::book(&lib, &data, id).unwrap();
                    open.write(|card| (card.reading, card.rating, card.changed) = (None, None, before.changed.clone())).unwrap();
                }
            }
        }
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A first cover given by a batch goes with it, kept in reserve as any cover a batch had put.
    #[test]
    fn a_first_cover_given_by_a_batch_goes_with_it() {
        let (tmp, lib, data) = library("first-cover");
        fs::remove_file(mort_dir(&lib, &data).join(COVER_FILE)).unwrap();
        let id = index::by_card_id(&data, "book-7").unwrap().unwrap().id;
        let (_, mut open) = Open::book(&lib, &data, id).unwrap();
        open.write(|card| card.cover = None).unwrap();
        drop(open);
        index::scan(&lib, &data, |_, _| {}).unwrap();
        let fetch = |_: &Cover| Ok(jpeg(40, 60, 200));
        for by_the_batch in [true, false] {
            let name = format!("shop-{by_the_batch}");
            keep_batch(&data, &name, decision(), &[(7, "book-7")]);
            apply_batch(&lib, &data, &name, 1_795_429_800, &fetch, |_, _| {}).unwrap();
            assert!(mort(&lib, &data).cover.is_some() && mort_dir(&lib, &data).join(COVER_FILE).is_file());
            let book = if by_the_batch { revert_in_batch(&lib, &data, &name, 7).unwrap() } else { edit::undo(&lib, &data, id).unwrap() };
            let dir = mort_dir(&lib, &data);
            assert_eq!((book.has_cover, dir.join(COVER_FILE).exists(), mort(&lib, &data).cover), (false, false, None), "{name}");
            assert_eq!(spare_covers(&dir).iter().map(|spare| fs::read(spare).unwrap()).collect::<Vec<_>>(), [jpeg(40, 60, 200)], "{name}");
        }

        // a cover put in its place since is not the batch's to take
        keep_batch(&data, "replaced", decision(), &[(7, "book-7")]);
        apply_batch(&lib, &data, "replaced", 1_795_429_800, &fetch, |_, _| {}).unwrap();
        let mine = tmp.join("mine.jpg");
        fs::write(&mine, jpeg(50, 70, 90)).unwrap();
        edit::set_cover(&lib, &data, id, &mine, 1_795_430_000).unwrap();
        revert_in_batch(&lib, &data, "replaced", 7).unwrap();
        assert_eq!(fs::read(mort_dir(&lib, &data).join(COVER_FILE)).unwrap(), jpeg(50, 70, 90));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
