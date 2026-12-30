//! A book seen and changed by hand: its full details, edits to its card, a new cover, and
//! removal from the library.
//!
//! Like every change to a card, an edit first puts the current card (and cover) in the book's
//! `history/` folder, so it can be undone. A removed book goes to the system's recycle bin, or
//! to the library's own where the disk has none (`bin.rs`), never into thin air.

use super::apply::{Fetch, save_spare, spare_covers, tidy, write_cover};
use super::bin::{self, Gone};
use super::card::{self, BookFile, COVER_FILE, Card, Open, Reading, SeriesRef, history};
use super::marks::{Held, Holds};
use super::undo::Way;
use super::{days, fields, find, index, marks, people, shelves, waiting};
use crate::bookfile;
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::sorting::collect::{Net, collect_covers};
use crate::sorting::evidence::{CoverSize, Evidence, Override};
use crate::sorting::{Cover, Message, SortConfig, arbitrate, review};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const MAX_IMAGE_BYTES: u64 = 40 << 20;

/// Everything Armarius knows about one book.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub book: Book,
    /// The summary, as HTML.
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub identifiers: BTreeMap<String, String>,
    pub files: Vec<BookFile>,
    /// Field → where its value comes from.
    pub sources: BTreeMap<String, Vec<Message>>,
    /// Earlier versions kept: how many changes can be undone.
    pub history: usize,
    /// How many highlights, notes and bookmarks it has (`notes.rs`).
    pub notes: usize,
    /// The book's folder on disk.
    pub folder: String,
    /// The days it was read to its end, the oldest first.
    pub finished: Vec<String>,
}

/// The editable part of a card, as the edit form sends it back.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Edit {
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<SeriesRef>,
    pub cycle: Option<SeriesRef>,
    pub tags: Vec<String>,
    pub languages: Vec<String>,
    /// `YYYY`, `YYYY-MM` or `YYYY-MM-DD`; empty for unknown.
    pub published: Option<String>,
    pub publisher: Option<String>,
    /// New summary (HTML); None leaves the summary alone.
    pub description: Option<String>,
    /// Stars, 0 to 5 by halves; 0 or None for no rating.
    pub rating: Option<f64>,
    /// Fields of one's own, by their identity: a value, or null to empty one. A field not named is
    /// left alone.
    pub fields: Given,
}

/// Values given to fields of one's own (`fields.rs`), None emptying one.
pub type Given = BTreeMap<String, Option<serde_json::Value>>;

/// The names of the fields of a card that changed: its own, and "fields.<identity>" for each of
/// the user's.
type Fields = Vec<Cow<'static, str>>;

fn located(data: &Path, id: i64) -> AppResult<index::Location> {
    index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))
}

pub fn details(library: &Path, data: &Path, id: i64) -> AppResult<Details> {
    let location = located(data, id)?;
    let dir = library.join(&location.folder);
    let person = index::shown(data)?;
    let card = people::as_shown(library, data, Card::read(&dir)?)?;
    let book = index::view(id, &location.folder, &card, dir.join(COVER_FILE).is_file());
    let earlier = history(&dir);
    Ok(Details {
        book,
        finished: marks::days(&card),
        description: card.description,
        publisher: card.publisher,
        identifiers: card.identifiers,
        files: card.files,
        sources: card.sources,
        history: earlier.len() - card::first_to_undo(&earlier),
        notes: super::notes::count(&dir, person.as_deref()),
        folder: dir.to_string_lossy().into_owned(),
    })
}

/// The book's cover file, if it has one.
pub fn cover(library: &Path, data: &Path, id: i64) -> AppResult<Vec<u8>> {
    let location = located(data, id)?;
    Ok(fs::read(library.join(&location.folder).join(COVER_FILE))?)
}

pub(crate) fn tidy_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn tidy_list(values: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values.iter().map(|v| tidy_text(v)).filter(|v| !v.is_empty()) {
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

fn tidy_series(series: &Option<SeriesRef>) -> Option<SeriesRef> {
    let series = series.as_ref()?;
    let name = tidy_text(&series.name);
    (!name.is_empty()).then(|| SeriesRef { name, index: series.index.filter(|i| i.is_finite()) })
}

/// "1987", "1987-11", "1987-11-12" → "1987-01-01", "1987-11-01", "1987-11-12".
pub(crate) fn tidy_date(raw: &Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = raw.as_deref().map(str::trim).filter(|r| !r.is_empty()) else { return Ok(None) };
    let parts: Vec<&str> = raw.split('-').collect();
    let number = |i: usize, digits: usize, range: std::ops::RangeInclusive<u32>| match parts.get(i) {
        None => Some(1),
        Some(part) if part.len() == digits => part.parse::<u32>().ok().filter(|n| range.contains(n)),
        Some(_) => None,
    };
    match (parts.len() <= 3, number(0, 4, 1..=2999), number(1, 2, 1..=12), number(2, 2, 1..=31)) {
        (true, Some(year), Some(month), Some(day)) => Ok(Some(format!("{year:04}-{month:02}-{day:02}"))),
        _ => Err(AppError::new("badDate", raw)),
    }
}

/// Writes an edit made by hand into the book's card. Fields that did not change are left alone
/// (with what they say about their source); a card that does not change is not rewritten.
pub fn update(library: &Path, data: &Path, id: i64, edit: &Edit, now: i64) -> AppResult<Book> {
    update_noted(library, data, id, edit, now, &mut Vec::new())
}

/// `update`, noting in `noted` how the change is taken back, for the journal of gestures
/// (`undo.rs`): nothing when the card did not change.
pub fn update_noted(library: &Path, data: &Path, id: i64, edit: &Edit, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let title = tidy_text(&edit.title);
    if title.is_empty() {
        return Err(AppError::new("emptyTitle", ""));
    }
    let published = tidy_date(&edit.published)?;
    // (looked at before the book is held: a value refused writes nothing, nor do stars that would
    // have nowhere to go)
    let shown = index::stars_unsure(data, id)?;
    let theirs = people::at_window(library, data)?;
    theirs.as_deref().map(|person| people::marks_of(library, person)).transpose()?;
    let own = match edit.fields.is_empty() {
        true => Given::new(),
        false => fields::checked(library, &edit.fields, Some(&Card::read(&library.join(&located(data, id)?.folder))?.fields))?,
    };
    let book = write_noted(library, data, id, now, noted, |card| edited(card, edit, &title, &published, &own, on_card(&theirs, Some(edit.rating)), now))?;
    // (the stars of another than the library's first person are not on the card)
    // (nor are those the form was given as they could not be read, and gives back, said by anyone)
    if theirs.is_some() && shown != Some(index::halves(edit.rating)) { marks::rate(library, data, id, edit.rating, now, noted) } else { Ok(book) }
}

/// The stars an edit writes on the card: those given when they are the library's first person's
/// (None: at the window), none of its own when they are another's.
fn on_card(person: &Option<String>, rating: Option<Option<f64>>) -> Option<Option<f64>> {
    rating.filter(|_| person.is_none())
}

/// The path of every change made by hand to a card: the book held (one writer at a time), the
/// card as it is kept in `history/`, the change written (its folder renamed when its author or
/// title changed), the way back noted, the index told. `change` puts the change into a card and
/// says which fields changed; a card it does not change is not rewritten, and gives no way.
fn write_noted(library: &Path, data: &Path, id: i64, now: i64, noted: &mut Vec<Way>, change: impl Fn(&mut Card) -> Fields) -> AppResult<Book> {
    let (location, mut open) = Open::book(library, data, id)?;
    if change(&mut open.card.clone()).is_empty() {
        return Ok(index::view(id, &location.folder, &people::as_shown(library, data, open.card.clone())?, open.dir.join(COVER_FILE).is_file()));
    }
    let kept = open.keep(now, false)?;
    let called = waiting::called(library, data, &open.card, &location.folder);
    let folder = tidy(library, data, &location.folder, &mut open, |card| {
        change(card);
    })?;
    noted.push(Way::card_moved(id, &open.card, kept, called, &waiting::called(library, data, &open.card, &folder)));
    index::refresh(library, data, id, &folder)
}

/// Puts an edit made by hand into a card (the title and the date already tidied). Returns the
/// fields that changed, each marked as changed now by hand. `rating`: the stars to write, None
/// leaving them alone.
fn edited(card: &mut Card, edit: &Edit, title: &str, published: &Option<String>, own: &Given, rating: Option<Option<f64>>, now: i64) -> Fields {
    let mut changed = Fields::new();
    if title != card.title {
        card.title = title.to_string();
        changed.push("title".into());
    }
    let authors = tidy_list(&edit.authors);
    if authors != card.authors {
        card.authors = authors;
        card.author_sort = Some(card::author_sort(&card.authors)).filter(|s| !s.is_empty());
        changed.push("authors".into());
    }
    let languages = tidy_list(&edit.languages);
    if languages != card.languages {
        card.languages = languages;
        changed.push("languages".into());
    }
    if changed.iter().any(|field| field == "title" || field == "languages") {
        card.sort_title = Some(card::title_sort(&card.title, card.language()));
    }
    // (a number left empty is no number: the book is in the series, and is not its first)
    let series = tidy_series(&edit.series);
    if series != card.series {
        card.series = series;
        changed.push("series".into());
    }
    let cycle = tidy_series(&edit.cycle);
    if cycle != card.cycle {
        card.cycle = cycle;
        changed.push("cycle".into());
    }
    let tags = tidy_list(&edit.tags);
    if tags != card.tags {
        card.tags = tags;
        changed.push("tags".into());
    }
    // a date kept as it was typed stays as it was stored (the card may hold the exact day)
    if *published != card.published {
        card.published = published.clone();
        changed.push("published".into());
    }
    let publisher = edit.publisher.as_deref().map(tidy_text).filter(|p| !p.is_empty());
    if publisher != card.publisher {
        card.publisher = publisher;
        changed.push("publisher".into());
    }
    if let Some(description) = &edit.description {
        let description = Some(description.trim().to_string()).filter(|d| !d.is_empty());
        if description != card.description {
            card.description = description;
            changed.push("description".into());
        }
    }
    if let Some(rating) = rating.map(stars).filter(|rating| *rating != card.rating) {
        card.rating = rating;
        changed.push("rating".into());
    }
    changed.extend(fields::put(&mut card.fields, own).into_iter().map(Cow::from));
    by_hand(card, &changed, now);
    changed
}

/// Stars as a card keeps them: 0.5 to 5 by halves; None for 0 or none.
pub(super) fn stars(rating: Option<f64>) -> Option<f64> {
    rating.filter(|r| r.is_finite() && *r > 0.0).map(|r| (r.clamp(0.5, 5.0) * 2.0).round() / 2.0)
}

/// Marks the fields as changed now, by hand.
fn by_hand(card: &mut Card, changed: &[Cow<'static, str>], now: i64) {
    for field in changed {
        card.changed.insert(field.to_string(), card::iso(now));
        card.sources.insert(field.to_string(), vec![Message::new("manual")]);
    }
}

/// The same change for several books, as the dialog of the books chosen sends it: a field left
/// alone (None, or no tag named) is not written.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    /// Tags given to each book that has them not yet (put after its own).
    pub tags_added: Vec<String>,
    /// Tags taken from each book that has them.
    pub tags_removed: Vec<String>,
    /// One series for all, each book numbered from `start` in the order the books are given; an
    /// empty name takes the books out of their series.
    pub series: Option<SeriesFrom>,
    /// The authors, in order (an empty list is not written: a book keeps its own).
    pub authors: Option<Vec<String>>,
    /// The language's code; empty for none.
    pub language: Option<String>,
    /// Empty for none.
    pub publisher: Option<String>,
    /// Stars, 0 to 5 by halves; 0 for none.
    pub rating: Option<f64>,
    /// Fields of one's own, by their identity: a value for all, or null to empty one.
    pub fields: Given,
}

/// A series given to several books, numbered from `start` (the first book `start`, the next
/// `start + 1`…).
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeriesFrom {
    pub name: String,
    pub start: f64,
}

/// Puts the change into the card of the book that comes `at`-th (from 0) among those changed;
/// the fields that changed, each marked as changed now by hand. `own` is `change.fields`, looked
/// at (`fields::checked`); `rating`, the stars to write, None leaving them alone.
fn changed_by(card: &mut Card, change: &Change, own: &Given, rating: Option<Option<f64>>, at: usize, now: i64) -> Fields {
    let mut changed = Fields::new();
    let removed = tidy_list(&change.tags_removed);
    // (the tags added take the place of the first tag taken away, a tag renamed keeping its own;
    // after the book's own when it had none of those taken away)
    let mut place = card.tags.iter().position(|t| removed.contains(&tidy_text(t)));
    let mut tags: Vec<String> = card.tags.iter().filter(|t| !removed.contains(&tidy_text(t))).cloned().collect();
    for tag in tidy_list(&change.tags_added) {
        if !tags.iter().any(|t| tidy_text(t) == tag) {
            match place.as_mut() {
                Some(place) => {
                    tags.insert(*place, tag);
                    *place += 1;
                }
                None => tags.push(tag),
            }
        }
    }
    if tags != card.tags {
        card.tags = tags;
        changed.push("tags".into());
    }
    if let Some(from) = &change.series {
        let name = tidy_text(&from.name);
        let start = if from.start.is_finite() { from.start } else { 1.0 };
        #[allow(clippy::cast_precision_loss)]
        let series = (!name.is_empty()).then_some(SeriesRef { name, index: Some(start + at as f64) });
        if series != card.series {
            card.series = series;
            changed.push("series".into());
        }
    }
    if let Some(authors) = change.authors.as_deref().map(tidy_list).filter(|a| !a.is_empty())
        && authors != card.authors
    {
        card.authors = authors;
        card.author_sort = Some(card::author_sort(&card.authors)).filter(|s| !s.is_empty());
        changed.push("authors".into());
    }
    if let Some(language) = &change.language {
        let languages = tidy_list(std::slice::from_ref(language));
        if languages != card.languages {
            card.languages = languages;
            card.sort_title = Some(card::title_sort(&card.title, card.language()));
            changed.push("languages".into());
        }
    }
    if let Some(publisher) = &change.publisher {
        let publisher = Some(tidy_text(publisher)).filter(|p| !p.is_empty());
        if publisher != card.publisher {
            card.publisher = publisher;
            changed.push("publisher".into());
        }
    }
    if let Some(rating) = rating.map(stars).filter(|rating| *rating != card.rating) {
        card.rating = rating;
        changed.push("rating".into());
    }
    changed.extend(fields::put(&mut card.fields, own).into_iter().map(Cow::from));
    by_hand(card, &changed, now);
    changed
}

/// Writes the change into one book's card, the `at`-th of those changed, by the path of an edit
/// by hand (`write_noted`): the earlier card kept, the way back noted.
pub fn change_noted(library: &Path, data: &Path, id: i64, change: &Change, at: usize, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let own = fields::checked(library, &change.fields, None)?;
    let (theirs, rating) = (people::at_window(library, data)?, change.rating.map(Some));
    theirs.as_deref().filter(|_| rating.is_some()).map(|person| people::marks_of(library, person)).transpose()?;
    let book = write_noted(library, data, id, now, noted, |card| changed_by(card, change, &own, on_card(&theirs, rating), at, now))?;
    // (the stars of another than the library's first person are not on the card)
    match rating.filter(|_| theirs.is_some()) {
        Some(rating) => marks::rate(library, data, id, rating, now, noted),
        None => Ok(book),
    }
}

/// Gives the book a new cover (a JPEG already checked), saying where it comes from; the earlier
/// cover is kept in the history and in reserve next to the book, where the user still sees it and
/// can put it back: a cover is never lost unasked.
fn new_cover(library: &Path, data: &Path, id: i64, jpeg: &[u8], source: Message, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let (location, mut open) = Open::book(library, data, id)?;
    let earlier = fs::read(open.dir.join(COVER_FILE)).ok();
    let kept = open.keep(now, true)?;
    write_cover(&open.dir, jpeg)?;
    if let Some(earlier) = earlier {
        save_spare(&open.dir, &earlier)?;
    }
    open.write(|card| {
        card.cover = Some(COVER_FILE.to_string());
        card.changed.insert("cover".into(), card::iso(now));
        card.sources.insert("cover".into(), vec![source.clone()]);
    })?;
    noted.push(Way::card(id, &open.card, kept, waiting::called(library, data, &open.card, &location.folder)));
    index::refresh(library, data, id, &location.folder)
}

/// Gives the book the image in `image` (any format Armarius reads) as its cover.
pub fn set_cover(library: &Path, data: &Path, id: i64, image: &Path, now: i64) -> AppResult<Book> {
    set_cover_noted(library, data, id, image, now, &mut Vec::new())
}

/// `set_cover`, noting how it is taken back (see `update_noted`).
pub fn set_cover_noted(library: &Path, data: &Path, id: i64, image: &Path, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    located(data, id)?;
    if fs::metadata(image).is_ok_and(|m| m.len() > MAX_IMAGE_BYTES) {
        return Err(AppError::new("badImage", image.display()));
    }
    let jpeg = fs::read(image).ok().and_then(|bytes| bookfile::to_jpeg(&bytes)).ok_or_else(|| AppError::new("badImage", image.display()))?;
    new_cover(library, data, id, &jpeg, Message::new("manual"), now, noted)
}

/// The covers the sources hold for one book.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CoverSearch {
    /// Best first.
    pub covers: Vec<Cover>,
    pub recommended: Option<String>,
    /// The size of the cover the book has now.
    pub current: Option<CoverSize>,
    /// A key the service refused, a service that did not answer.
    pub warnings: Vec<Message>,
}

/// Asks the sources that hold cover images about the book, and orders what they have as the
/// review page does. `asking` is told the name of each source as its turn comes.
pub fn search_covers(library: &Path, data: &Path, id: i64, net: &Net, asking: &dyn Fn(&str)) -> AppResult<CoverSearch> {
    let location = located(data, id)?;
    let card = Card::read(&library.join(&location.folder))?;
    let (current, _) = super::gather::describe(library, id, &location.folder, &card, None);
    let found = collect_covers(net, &current, asking);
    if net.cancelled() {
        return Err(AppError::new("cancelled", ""));
    }
    let warnings = review::source_warnings(&found);
    let evidence: Evidence = serde_json::from_value(found).map_err(|e| AppError::new("internal", e))?;
    let decision = arbitrate(&evidence, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
    Ok(CoverSearch { covers: decision.covers, recommended: decision.cover_recommended.filter(|key| key != "current"), current: evidence.current.cover, warnings })
}

/// Gives the book a cover found by `search_covers`; the earlier cover is kept in the history.
pub fn set_cover_from(library: &Path, data: &Path, id: i64, cover: &Cover, now: i64, fetch: Fetch) -> AppResult<Book> {
    set_cover_from_noted(library, data, id, cover, now, fetch, &mut Vec::new())
}

/// `set_cover_from`, noting how it is taken back (see `update_noted`).
pub fn set_cover_from_noted(library: &Path, data: &Path, id: i64, cover: &Cover, now: i64, fetch: Fetch, noted: &mut Vec<Way>) -> AppResult<Book> {
    located(data, id)?;
    // what can fail is done before the first write, and the download before the book is held
    let jpeg = fetch(cover)?;
    new_cover(library, data, id, &jpeg, Message::new("coverOnline").with("kind", cover.kind.as_str()).with("url", cover.full.as_str()), now, noted)
}

/// A cover kept in reserve for a book.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Spare {
    /// Its file, relative to the book's folder, with `/`.
    pub name: String,
    /// A small picture of it, in the thumbnails folder.
    pub thumb: String,
    pub w: u32,
    pub h: u32,
    /// Changes when the picture does (for the window's cache).
    pub version: i64,
}

/// The cover a book has in use: its size and, when Armarius enlarged it, the size it had.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OwnCover {
    pub w: u32,
    pub h: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enhanced_from: Option<CoverSize>,
}

/// The covers a book has of its own: the one in use, and those kept in reserve.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OwnCovers {
    pub cover: Option<OwnCover>,
    pub spares: Vec<Spare>,
}

/// The book's own covers, as they are on disk now.
pub fn own_covers(library: &Path, data: &Path, id: i64) -> AppResult<OwnCovers> {
    let location = located(data, id)?;
    let dir = library.join(&location.folder);
    let cover = image::image_dimensions(dir.join(COVER_FILE)).ok().map(|(w, h)| {
        let size = |m: &Message, key: &str| m.params.get(key).and_then(|v| v.as_u64()).and_then(|n| u32::try_from(n).ok());
        let enhanced_from = Card::read(&dir)
            .ok()
            .and_then(|card| card.sources.get("cover").and_then(|said| said.iter().find(|m| m.code == "coverEnhanced").cloned()))
            .and_then(|m| Some(CoverSize { w: size(&m, "w")?, h: size(&m, "h")?, bytes: None }));
        OwnCover { w, h, enhanced_from }
    });
    Ok(OwnCovers { cover, spares: spares(library, data, id)? })
}

/// The file of a cover of the reserve: only ever one of the reserve, never a path from outside.
fn spare_file(dir: &Path, name: &str) -> AppResult<std::path::PathBuf> {
    spare_covers(dir).into_iter().find(|path| path.strip_prefix(dir).is_ok_and(|p| p.to_string_lossy().replace('\\', "/") == name)).ok_or_else(|| AppError::new("notFound", name))
}

/// A cover of the reserve at full size, as the bytes of the image file.
pub fn spare_cover(library: &Path, data: &Path, id: i64, name: &str) -> AppResult<Vec<u8>> {
    let location = located(data, id)?;
    Ok(fs::read(spare_file(&library.join(&location.folder), name)?)?)
}

/// The covers kept in reserve for the book, with a small picture of each.
pub fn spares(library: &Path, data: &Path, id: i64) -> AppResult<Vec<Spare>> {
    let location = located(data, id)?;
    let dir = library.join(&location.folder);
    let thumbs = crate::library::thumbs_dir(data);
    fs::create_dir_all(&thumbs)?;
    let in_use = fs::read(dir.join(COVER_FILE)).ok();
    let mut out = Vec::new();
    for (n, path) in spare_covers(&dir).iter().enumerate() {
        // (the cover in use, found in the reserve as well after an undo, is not shown twice)
        if in_use.as_ref().is_some_and(|cover| fs::metadata(path).is_ok_and(|m| m.len() == cover.len() as u64) && fs::read(path).is_ok_and(|bytes| &bytes == cover)) {
            continue;
        }
        let Ok((w, h)) = image::image_dimensions(path) else { continue };
        let thumb = thumbs.join(format!("spare-{id}-{n}.jpg"));
        // (always made again: the file behind a name changes when covers are swapped)
        if crate::library::make_thumb(path, &thumb).is_err() {
            continue;
        }
        let version = fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
        let name = path.strip_prefix(&dir).unwrap_or(path).to_string_lossy().replace('\\', "/");
        out.push(Spare { name, thumb: thumb.to_string_lossy().into_owned(), w, h, version });
    }
    Ok(out)
}

/// Keeps a cover found online in reserve, next to the book.
pub fn reserve_cover(library: &Path, data: &Path, id: i64, cover: &Cover, fetch: Fetch) -> AppResult<()> {
    let location = located(data, id)?;
    save_spare(&library.join(&location.folder), &fetch(cover)?)
}

/// Puts a cover of the reserve in use: it becomes the book's cover, and the cover it replaces
/// takes its place in the reserve. The earlier state is kept in the history as well.
pub fn use_spare(library: &Path, data: &Path, id: i64, name: &str, now: i64) -> AppResult<Book> {
    use_spare_noted(library, data, id, name, now, &mut Vec::new())
}

/// `use_spare`, noting how it is taken back (see `update_noted`).
pub fn use_spare_noted(library: &Path, data: &Path, id: i64, name: &str, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let (location, mut open) = Open::book(library, data, id)?;
    let dir = open.dir.clone();
    let spare = spare_file(&dir, name)?;
    // (a picture Armarius put there is already what a cover must be: taken as it is)
    let bytes = fs::read(&spare)?;
    let jpeg = if bytes.starts_with(&[0xFF, 0xD8]) { bytes } else { bookfile::to_jpeg(&bytes).ok_or_else(|| AppError::new("coverUnavailable", name))? };
    let earlier = fs::read(dir.join(COVER_FILE)).ok();
    let kept = open.keep(now, true)?;
    write_cover(&dir, &jpeg)?;
    fs::remove_file(&spare)?;
    if let Some(earlier) = earlier {
        save_spare(&dir, &earlier)?;
    }
    open.write(|card| {
        card.cover = Some(COVER_FILE.to_string());
        card.changed.insert("cover".into(), card::iso(now));
        card.sources.remove("cover");
    })?;
    noted.push(Way::card(id, &open.card, kept, waiting::called(library, data, &open.card, &location.folder)));
    index::refresh(library, data, id, &location.folder)
}

/// Deletes one of the book's covers: the one in use (`spare` None) or one kept in reserve (its
/// name, as `spares` gives it). The picture goes to the system's recycle bin (`system`, the real
/// one or a test's), or to the library's own where the disk has none, as a book does. A book whose
/// own cover goes is left without one: a cover of its reserve is put in use only when asked.
///
/// How it is taken back is noted: the cover in use with its card, kept in `history/` (a card put
/// back, as for a cover changed); one of the reserve as a file out of the bin (`Way::Spare`).
/// The book as it is now, and where the picture went.
pub fn delete_cover_noted(library: &Path, data: &Path, id: i64, spare: Option<&str>, now: i64, system: &dyn Fn(&Path) -> Result<(), String>, noted: &mut Vec<Way>) -> AppResult<(Book, Gone)> {
    let (location, mut open) = Open::book(library, data, id)?;
    let dir = open.dir.clone();
    let title = open.card.title.clone();
    let gone = match spare {
        Some(name) => {
            let path = spare_file(&dir, name)?;
            let picture = fs::read(&path).ok();
            let (gone, entry) = bin::away_noted(library, &path, None, bin::Kind::File, &title, system).map_err(|e| AppError::new("coverTrashFailed", e))?;
            noted.push(Way::spare(id, &open.card, name, entry, picture.as_deref()));
            gone
        }
        None => {
            let path = dir.join(COVER_FILE);
            if !path.is_file() {
                return Err(AppError::new("notFound", COVER_FILE));
            }
            // the card and its cover kept first: Ctrl+Z puts them back from there
            let kept = open.keep(now, true)?;
            // (said of the cover, not of the book: session 75g of the audit)
            let (gone, _) = bin::away_noted(library, &path, None, bin::Kind::File, &title, system).map_err(|e| {
                // (nothing was done: an entry left would be an "Undo the last change" that undoes nothing)
                card::forget_entry(&dir, &kept);
                AppError::new("coverTrashFailed", e)
            })?;
            open.write(|card| {
                card.cover = None;
                card.changed.insert("cover".into(), card::iso(now));
                card.sources.remove("cover");
            })?;
            noted.push(Way::card(id, &open.card, kept, waiting::called(library, data, &open.card, &location.folder)));
            gone
        }
    };
    drop(open);
    Ok((index::refresh(library, data, id, &location.folder)?, gone))
}

/// Marks the book as read, or as not read, on the user's word.
pub fn set_read(library: &Path, data: &Path, id: i64, read: bool, now: i64) -> AppResult<Book> {
    set_read_noted(library, data, id, read, now, &mut Vec::new())
}

/// `set_read`, noting how it is taken back: the mark the card had before (no entry of
/// `history/` is kept for a mark of reading, as before). No day is said: `marks::set_read` takes one.
pub fn set_read_noted(library: &Path, data: &Path, id: i64, read: bool, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    marks::set_read(library, data, id, read, None, now, noted)
}

/// The name under which Armarius's own reader signs what it notes on a card.
pub const OWN_READER: &str = "Armarius";

/// Notes how far the book was read in Armarius's own reader: "reading" with the part read, and
/// "read" once the end is reached, today among the days it was finished. A book already read stays
/// read (reading it again undoes nothing), one set aside is taken up again, and a card that would
/// not change is not rewritten.
pub fn mark_reading(library: &Path, data: &Path, id: i64, percent: u8, now: i64) -> AppResult<Book> {
    let percent = percent.min(100);
    let today = days::day_of(now);
    marks::marked(library, data, id, now, &mut Vec::new(), |card| {
        let same_place = marks::state(card) == Some("reading") && card.reading.as_ref().is_some_and(|r| r.percent == Some(percent));
        if marks::is_read(card) || same_place {
            return;
        }
        let reading = |status: &str, percent| Reading { status: status.into(), percent, date: Some(card::iso(now)), source: Some(OWN_READER.into()) };
        if percent >= 99 {
            marks::finish(card, reading("read", None), Some(today.clone()), now);
        } else {
            card.reading = Some(reading("reading", Some(percent)));
            card.changed.insert("reading".into(), card::iso(now));
            marks::no_longer_aside(card, now);
        }
    })
}

/// Undoes the last change made to the book (by hand or from "To sort").
pub fn undo(library: &Path, data: &Path, id: i64) -> AppResult<Book> {
    super::apply::revert_at(library, data, &located(data, id)?)
}

/// Removes a book from the library: its folder goes to the system's recycle bin, or to the
/// library's own where the disk has none. Where it went.
pub fn remove(library: &Path, data: &Path, id: i64) -> AppResult<Gone> {
    remove_with(library, data, id, &bin::system)
}

/// Removes a book, its folder being offered first to `system` (the system's recycle bin, or a
/// test's), then to the library's bin when `system` refuses it.
pub(crate) fn remove_with(library: &Path, data: &Path, id: i64, system: &dyn Fn(&Path) -> Result<(), String>) -> AppResult<Gone> {
    remove_noted(library, data, id, system, &mut Vec::new())
}

/// `remove_with`, noting how the book comes back: out of the library's bin, or the system's.
pub(crate) fn remove_noted(library: &Path, data: &Path, id: i64, system: &dyn Fn(&Path) -> Result<(), String>, noted: &mut Vec<Way>) -> AppResult<Gone> {
    let location = located(data, id)?;
    let dir = library.join(&location.folder);
    // (no writer of the book is at work while its folder goes)
    let card = Card::read(&dir).ok();
    let _held = card.as_ref().map(|card| super::lock::hold([super::lock::book(&card.id)]));
    // only ever a book folder: two levels under the library, with a card
    if location.folder.split('/').count() != 2 || !dir.join(card::CARD_FILE).is_file() {
        return Err(AppError::new("badCard", dir.display()));
    }
    let (uuid, title) = card.map(|card| (card.id, card.title)).unwrap_or_default();
    // the row marked to be read again before the folder goes, taken away after it: killed between
    // the two, the next opening reads the folder again and drops the row (`cut_while_writing`)
    let times = index::moving(data, &[id])?;
    let (gone, entry) = match bin::away_noted(library, &dir, None, bin::Kind::Book, &title, system) {
        Ok(away) => away,
        Err(e) => {
            index::moved(data, &[], &times)?;
            return Err(AppError::new("trashFailed", e));
        }
    };
    super::cut_point();
    if let Some(author) = dir.parent() {
        let _ = fs::remove_dir(author);
    }
    index::forget(data, id)?;
    noted.push(Way::Bin { id, book: uuid, title, folder: location.folder, entry });
    Ok(gone)
}

/// What one command does to each of the books chosen.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ToEach {
    Read,
    Unread,
    Remove,
}

/// A book chosen in the window: its number, and its card's id, which says that the number still
/// names that book (the index may have been made again since it was shown).
#[derive(Deserialize, Debug, Clone)]
pub struct Chosen {
    pub id: i64,
    pub uuid: String,
}

/// What a command for several books did.
#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct EachDone {
    /// The books marked, as they are now.
    pub changed: Vec<Book>,
    /// The books that left the library.
    pub removed: Vec<i64>,
    /// Those of them that went to the library's bin, not the system's (the disk has none).
    pub library_bin: Vec<i64>,
    /// The books that could not be changed, and why.
    pub failed: Vec<EachFailed>,
    /// True when it was stopped before the last book: the books after were not touched.
    pub stopped: bool,
    /// How each book changed is taken back, for the journal of gestures (not sent to the window).
    #[serde(skip)]
    pub ways: Vec<Way>,
}

#[derive(Serialize, Debug)]
pub struct EachFailed {
    pub id: i64,
    #[serde(serialize_with = "crate::error::as_said")]
    pub error: AppError,
}

/// What was done to one book of several.
enum Did {
    Changed(Box<Book>),
    Removed(Gone),
    /// Left as it was: the change was there already.
    Left,
}

/// Does the same thing to each book chosen, in one command: each book is looked up again by its
/// number and its card's id just before it changes, takes its own lock as a single change does,
/// and a failure stops nothing but that book. `cancel` stops it between two books; `progress` is
/// told after each (books done, books in all).
#[allow(clippy::too_many_arguments)]
pub fn to_each(
    library: &Path,
    data: &Path,
    books: &[Chosen],
    what: ToEach,
    now: i64,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &dyn Fn(usize, usize),
    system: &dyn Fn(&Path) -> Result<(), String>,
) -> EachDone {
    each(library, data, books, cancel, progress, |_, book, ways| match what {
        ToEach::Read | ToEach::Unread => set_read_noted(library, data, book.id, what == ToEach::Read, now, ways).map(|book| Did::Changed(Box::new(book))),
        ToEach::Remove => remove_noted(library, data, book.id, system, ways).map(Did::Removed),
    })
}

/// Writes the same change into each book chosen (a series numbered in their order), one write a
/// book by the path of an edit by hand, as `to_each` does: each looked up again just before, a
/// failure stopping that book alone, `cancel` stopping it between two books. A book the change
/// leaves as it was is not rewritten, and not counted as changed.
pub fn edit_each(library: &Path, data: &Path, books: &[Chosen], change: &Change, now: i64, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(usize, usize)) -> EachDone {
    each(library, data, books, cancel, progress, |at, book, ways| {
        let before = ways.len();
        change_noted(library, data, book.id, change, at, now, ways).map(|now| if ways.len() > before { Did::Changed(Box::new(now)) } else { Did::Left })
    })
}

/// The values calibre's columns give one book (`columns.rs`): each field's identity, the column's
/// label ("#bought") and the value.
pub struct FromColumns {
    pub values: Vec<(String, String, serde_json::Value)>,
}

/// Puts on the card the values it has room for: a field with a value, or that was ever changed by
/// hand (emptied, then), is left alone; so is a book that came from another calibre library than
/// `calibre_id`, whose numbers are not these. Says whether some were put.
fn from_columns(card: &mut Card, from: &FromColumns, calibre_id: Option<&str>, now: i64) -> bool {
    let its = card.origin.as_ref().and_then(|o| o.calibre.as_ref()).and_then(|c| c.library.as_deref());
    if its.is_some() && calibre_id.is_some() && its != calibre_id {
        return false;
    }
    let mut put = false;
    for (field, label, value) in &from.values {
        let name = fields::on_card(field);
        if card.fields.contains_key(field) || card.changed.contains_key(&name) {
            continue;
        }
        card.fields.insert(field.clone(), value.clone());
        card.changed.insert(name.clone(), card::iso(now));
        card.sources.insert(name, vec![Message::new("calibreColumn").with("column", label.as_str())]);
        put = true;
    }
    put
}

/// Writes into each book the values calibre's columns give it, one write a book, stopped and noted
/// as `edit_each` is. The card before has its entry in `history/`, as an edit by hand; no folder nor
/// file is renamed (a library calibre still opens keeps the names calibre knows).
pub fn give_each(
    library: &Path,
    data: &Path,
    books: &[(Chosen, FromColumns)],
    calibre_id: Option<&str>,
    now: i64,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &dyn Fn(usize, usize),
) -> EachDone {
    let chosen: Vec<Chosen> = books.iter().map(|(book, _)| book.clone()).collect();
    each(library, data, &chosen, cancel, progress, |at, book, ways| {
        let from = &books[at].1;
        let (location, mut open) = Open::book(library, data, book.id)?;
        if !from_columns(&mut open.card.clone(), from, calibre_id, now) {
            return Ok(Did::Left);
        }
        let kept = open.keep(now, false)?;
        // (`write` makes the change again on the card another program left: the last is the one written over)
        let earlier = std::cell::RefCell::new(open.card.clone());
        let wrote = open.write(|card| {
            earlier.replace(card.clone());
            from_columns(card, from, calibre_id, now);
        })?;
        if !wrote {
            card::forget_entry(&open.dir, &kept);
            return Ok(Did::Left);
        }
        ways.push(Way::values(book.id, &earlier.into_inner(), &open.card, kept, from.values.iter().map(|(field, _, _)| field.as_str())));
        drop(open);
        Ok(Did::Changed(Box::new(index::refresh(library, data, book.id, &location.folder)?)))
    })
}

/// What another service says of one book's reading (`readings/`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    /// "reading" or "read".
    pub status: Option<&'static str>,
    /// Stars, for a book that has none.
    pub rating: Option<f64>,
    /// The days it was finished, for a book that is read, or that `status` says is, or that is being
    /// read again.
    pub finished: Vec<String>,
    /// To be put on the shelf "To read", when it is not begun (`bring_each`; the card says nothing).
    pub to_read: bool,
    pub aside: bool,
}

/// Puts into the card what is new in `brought`: a book read stays read, one rated keeps its stars.
/// Read, it was last read the last day the service says it was finished; it may say none.
fn brought_into(card: &mut Card, brought: &Brought, source: &str, now: i64) -> Vec<&'static str> {
    let mut changed = Vec::new();
    let known = marks::state(card);
    let days = marks::more_days(&marks::days(card), &brought.finished, now);
    if let Some(status) = brought.status.filter(|status| if *status == "read" { known != Some("read") } else { known.is_none() }) {
        let last = days.last().filter(|_| status == "read").map(|day| format!("{day}T12:00:00Z"));
        card.reading = Some(Reading { status: status.into(), percent: None, date: last, source: Some(source.into()) });
        changed.push("reading");
        marks::no_longer_aside(card, now);
    } else if brought.aside {
        marks::put_aside(card, now);
    }
    if matches!(marks::state(card), Some("read" | "reading")) {
        marks::add_days(card, days, now);
    }
    if let Some(rating) = stars(brought.rating).filter(|_| card.rating.is_none()) {
        card.rating = Some(rating);
        changed.push("rating");
    }
    for field in &changed {
        card.changed.insert((*field).into(), card::iso(now));
    }
    changed
}

/// Writes into each book chosen what `source` (a service's name) says of its reading, as
/// `edit_each` does; the card is looked at again as it is written. A mark alone is written as
/// `set_read_noted` writes one; a rating has its entry in `history/`, as an edit by hand, and
/// changes no name. The books to read are put on their shelf once the cards are written, in the
/// order given: one begun since is not, and one that is there already stays where it is. All of it is
/// the reading of who is at the window.
pub fn bring_each(library: &Path, data: &Path, books: &[(Chosen, Brought)], source: &str, now: i64, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(usize, usize)) -> EachDone {
    let chosen: Vec<Chosen> = books.iter().map(|(book, _)| book.clone()).collect();
    let mut wanted: Vec<(i64, String)> = Vec::new();
    let mut done = each(library, data, &chosen, cancel, progress, |at, book, ways| {
        let person = people::at_window(library, data)?;
        let (location, open) = Open::book(library, data, book.id)?;
        let mut open = Held::of(open, library, person.as_deref())?;
        let was = open.card().clone();
        let mut way = bring(&mut open, book.id, &books[at].1, source, now)?;
        // (a book read already keeps its place on "To read": the day given is of a reading of before,
        // and it is there to be read again)
        if let Some(way) = way.as_mut().filter(|_| marks::is_read(open.card()) && !marks::is_read(&was)) {
            way.left_to_read(shelves::leave_to_read(library, person.as_deref(), &open.card().id, now));
        }
        let wrote = way.is_some();
        ways.extend(way);
        let now = index::refresh(library, data, book.id, &location.folder)?;
        if books[at].1.to_read && marks::state(open.card()).is_none() {
            wanted.push((book.id, open.card().id.clone()));
        }
        Ok(if wrote { Did::Changed(Box::new(now)) } else { Did::Left })
    });
    if !wanted.is_empty()
        && let Err(error) = to_read(library, data, &wanted, now, &mut done)
    {
        done.failed.extend(wanted.iter().map(|(id, _)| EachFailed { id: *id, error: AppError::new(error.code, &error.detail) }));
    }
    done
}

/// Puts these books (their numbers, their cards' ids) on the shelf "To read", and says which were
/// not there, and how they are taken off again.
fn to_read(library: &Path, data: &Path, wanted: &[(i64, String)], now: i64, done: &mut EachDone) -> AppResult<()> {
    let person = people::at_window(library, data)?;
    let id = shelves::to_read_of(person.as_deref());
    let there = shelves::hand_books(library, &id)?;
    let whose = people::Whose::of(person);
    // (looked at again: the import can be long, and the book begun meanwhile)
    let begun = |id: i64| {
        index::by_id(data, id).ok().flatten().and_then(|at| people::said_by(library, &whose, Card::read(&library.join(at.folder)).ok()?).ok()).is_none_or(|card| marks::state(&card).is_some())
    };
    let new: Vec<&(i64, String)> = wanted.iter().filter(|(id, uuid)| !there.contains(uuid) && !begun(*id)).collect();
    if new.is_empty() {
        return Ok(());
    }
    let shelf = shelves::put(library, data, &id, &new.iter().map(|(id, _)| *id).collect::<Vec<_>>(), true, now)?;
    done.ways.push(Way::Shelf { shelf: id, name: shelf.name, books: new.iter().map(|(_, uuid)| uuid.clone()).collect(), on: true });
    // (a book whose card had nothing new changed by this alone)
    let only: Vec<i64> = new.iter().map(|(id, _)| *id).filter(|id| !done.changed.iter().any(|book| book.id == *id)).collect();
    done.changed.extend(index::books(data, &only)?);
    Ok(())
}

/// Writes what is new in `brought` into the card held, and says how it is taken back; None when
/// nothing was written. Taken back, the card is as it was just before this was written, what
/// another computer wrote since it was read included.
pub(crate) fn bring(open: &mut impl Holds, id: i64, brought: &Brought, source: &str, now: i64) -> AppResult<Option<Way>> {
    // (`write` makes the change again on the card another program left: the last is the one written over)
    let kept = brought_into(&mut open.card().clone(), brought, source, now).contains(&"rating").then(|| open.keep(now)).transpose()?;
    let earlier = std::cell::RefCell::new(open.card().clone());
    let wrote = open.write(now, &|card| {
        earlier.replace(card.clone());
        brought_into(card, brought, source, now);
    })?;
    let earlier = earlier.into_inner();
    Ok(match kept {
        Some(kept) if wrote && earlier.rating != open.card().rating => Some(open.sign(Way::rated(id, &earlier, open.card(), kept))),
        kept => {
            // (another computer rated it meanwhile: a mark alone has no entry)
            if let Some(kept) = kept {
                open.forget(&kept);
            }
            wrote.then(|| open.sign(Way::reading(id, &earlier, open.card())))
        }
    })
}

/// What renaming a tag would do, said before it is written.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TagRenaming {
    /// The books that have the tag: each is written, losing it.
    pub books: i64,
    /// How many books have the new name already (0 for a name no book has); more than 0, the
    /// two tags are made one.
    pub joins: i64,
}

/// The two names of a renaming, tidied as a card keeps them, or why they cannot be one.
fn tag_names(from: &str, to: &str) -> AppResult<(String, String)> {
    let (from, to) = (tidy_text(from), tidy_text(to));
    if from.is_empty() || to.is_empty() {
        return Err(AppError::new("tagEmpty", ""));
    }
    if from == to {
        return Err(AppError::new("tagSame", to));
    }
    Ok((from, to))
}

/// What renaming the tag `from` to `to` would do; `to` may be the name of another tag, and the two
/// are then made one.
pub fn tag_renaming(data: &Path, from: &str, to: &str) -> AppResult<TagRenaming> {
    let (from, to) = tag_names(from, to)?;
    Ok(TagRenaming { books: find::tag_count(data, &from)?, joins: find::tag_count(data, &to)? })
}

/// Renames a tag on every book that has it, or makes it one with the tag of that name: the write
/// of the books chosen (`edit_each`), on the books the index says have it, each losing `from` and
/// given `to` in its place (a book that has both only loses `from`). Stopped and noted as
/// `edit_each` is: the caller notes the ways as one gesture.
pub fn rename_tag(library: &Path, data: &Path, from: &str, to: &str, now: i64, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(usize, usize)) -> AppResult<EachDone> {
    let (from, to) = tag_names(from, to)?;
    let books: Vec<Chosen> = find::tag_books(data, &from)?.into_iter().map(|(id, uuid)| Chosen { id, uuid }).collect();
    let change = Change { tags_removed: vec![from], tags_added: vec![to], ..Default::default() };
    Ok(edit_each(library, data, &books, &change, now, cancel, progress))
}

/// The books one after the other: `one` does the `at`-th, noting how it is taken back.
fn each(
    library: &Path,
    data: &Path,
    books: &[Chosen],
    cancel: &std::sync::atomic::AtomicBool,
    progress: &dyn Fn(usize, usize),
    mut one: impl FnMut(usize, &Chosen, &mut Vec<Way>) -> AppResult<Did>,
) -> EachDone {
    let mut done = EachDone::default();
    for (at, book) in books.iter().enumerate() {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            done.stopped = true;
            break;
        }
        let result = still_named(library, data, book).and_then(|()| one(at, book, &mut done.ways));
        match result {
            Ok(Did::Changed(now)) => done.changed.push(*now),
            Ok(Did::Left) => {}
            Ok(Did::Removed(gone)) => {
                done.removed.push(book.id);
                if gone == Gone::LibraryBin {
                    done.library_bin.push(book.id);
                }
            }
            Err(error) => done.failed.push(EachFailed { id: book.id, error }),
        }
        progress(at + 1, books.len());
    }
    done
}

/// Whether the book's number still names the book that was chosen.
fn still_named(library: &Path, data: &Path, book: &Chosen) -> AppResult<()> {
    let location = located(data, book.id)?;
    match Card::read(&library.join(&location.folder)) {
        Ok(card) if card.id == book.uuid => Ok(()),
        _ => Err(AppError::new("bookNotInLibrary", book.id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder::bin::tests::folder_bytes;
    use crate::folder::{self, add};
    use std::path::PathBuf;

    fn library(name: &str) -> (PathBuf, PathBuf, PathBuf, i64) {
        let tmp = std::env::temp_dir().join(format!("armarius-edit-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, Some(("images/the cover.png", &png(80, 120))));
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        (tmp, library, data, added.added[0])
    }

    fn form(d: &Details) -> Edit {
        Edit {
            title: d.book.title.clone(),
            authors: d.book.authors.clone(),
            series: d.book.series.clone().map(|name| SeriesRef { name, index: d.book.series_index }),
            cycle: None,
            tags: d.book.tags.clone(),
            languages: d.book.languages.clone(),
            published: d.book.pubdate.clone(),
            publisher: d.publisher.clone(),
            description: None,
            rating: None,
            fields: Default::default(),
        }
    }

    #[test]
    fn takes_a_cover_found_online_and_undoes() {
        let (tmp, library, data, id) = library("cover-online");
        let before = cover(&library, &data, id).unwrap();
        let found = Cover { key: "apple:us:1".into(), w: 60, h: 90, kind: "apple".into(), full: "https://is1-ssl.mzstatic.com/x.jpg".into(), ..Default::default() };
        let jpeg = bookfile::to_jpeg(&png(60, 90)).unwrap();

        // a cover that cannot be downloaded changes nothing
        let failed = set_cover_from(&library, &data, id, &found, 10, &|_| Err(AppError::new("coverUnavailable", "down")));
        assert_eq!(failed.unwrap_err().code, "coverUnavailable");
        assert_eq!(details(&library, &data, id).unwrap().history, 0);

        set_cover_from(&library, &data, id, &found, 1_795_429_800, &|_| Ok(jpeg.clone())).unwrap();
        let after = details(&library, &data, id).unwrap();
        assert_eq!(cover(&library, &data, id).unwrap(), jpeg);
        assert_eq!(after.history, 1);
        assert_eq!(after.sources["cover"], vec![Message::new("coverOnline").with("kind", "apple").with("url", "https://is1-ssl.mzstatic.com/x.jpg")]);

        undo(&library, &data, id).unwrap();
        assert_eq!(cover(&library, &data, id).unwrap(), before);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn a_cover_from_this_computer_keeps_the_earlier_one_in_reserve() {
        let (tmp, library, data, id) = library("cover-file");
        let before = cover(&library, &data, id).unwrap();
        let picked = tmp.join("picked.png");
        fs::write(&picked, png(60, 90)).unwrap();

        set_cover(&library, &data, id, &picked, 1_795_429_800).unwrap();
        assert_ne!(cover(&library, &data, id).unwrap(), before);
        // both are there: the new one in use, the earlier one in reserve, to be put back at will
        let kept = spares(&library, &data, id).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(spare_cover(&library, &data, id, &kept[0].name).unwrap(), before);

        // a cover found online after it: the one from this computer goes into the reserve too
        let jpeg = bookfile::to_jpeg(&png(50, 75)).unwrap();
        let found = Cover { key: "apple:us:1".into(), w: 50, h: 75, kind: "apple".into(), full: "https://is1-ssl.mzstatic.com/x.jpg".into(), ..Default::default() };
        let from_file = cover(&library, &data, id).unwrap();
        set_cover_from(&library, &data, id, &found, 1_795_429_900, &|_| Ok(jpeg.clone())).unwrap();
        let kept: Vec<Vec<u8>> = spares(&library, &data, id).unwrap().iter().map(|s| spare_cover(&library, &data, id, &s.name).unwrap()).collect();
        assert_eq!(kept.len(), 2);
        assert!(kept.contains(&before) && kept.contains(&from_file));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn edits_by_hand_and_undoes() {
        let (tmp, library, data, id) = library("edit");
        let before = details(&library, &data, id).unwrap();
        assert_eq!((before.book.title.as_str(), before.publisher.as_deref(), before.history), ("Mort", Some("Gollancz"), 0));
        assert_eq!(before.identifiers["isbn"], "9780552131063");
        assert_eq!(before.files.len(), 1);
        assert!(cover(&library, &data, id).unwrap().len() > 100);

        // the form sent back unchanged writes nothing
        let same = update(&library, &data, id, &form(&before), 10).unwrap();
        assert_eq!(same.title, "Mort");
        assert_eq!(details(&library, &data, id).unwrap().history, 0);

        let mut edit = form(&before);
        edit.title = "  The   Reaper's Apprentice ".into();
        edit.authors = vec!["Terry Pratchett".into(), " ".into(), "Neil Gaiman".into(), "Terry Pratchett".into()];
        edit.series = Some(SeriesRef { name: "Discworld".into(), index: Some(4.5) });
        edit.cycle = Some(SeriesRef { name: "Death".into(), index: Some(1.0) });
        edit.tags = vec!["Fantasy".into(), "Favourites".into()];
        edit.published = Some("1987-11".into());
        edit.publisher = Some(String::new());
        edit.description = Some("<p>New summary.</p>".into());
        edit.rating = Some(4.3);
        let book = update(&library, &data, id, &edit, 1_795_429_800).unwrap();
        assert_eq!(book.title, "The Reaper's Apprentice");
        assert_eq!(book.sort, "Reaper's Apprentice, The");
        assert_eq!(book.authors, vec!["Terry Pratchett", "Neil Gaiman"]);
        assert_eq!((book.series_index, book.rating, book.pubdate.as_deref()), (Some(4.5), Some(9), Some("1987-11-01")));
        assert_eq!(book.custom_series[0].value, "Death");
        // the folder and the file follow the title
        assert_eq!(book.path, "Terry Pratchett/The Reaper's Apprentice");
        assert!(library.join(&book.path).join("The Reaper's Apprentice - Terry Pratchett.epub").is_file());
        let after = details(&library, &data, id).unwrap();
        assert_eq!((after.publisher.clone(), after.description.as_deref(), after.history), (None, Some("<p>New summary.</p>"), 1));
        assert_eq!(after.sources["title"][0].code, "manual");
        assert!(!after.sources.contains_key("languages"));

        // what cannot be right is refused, and nothing is written
        let mut bad = form(&after);
        bad.title = "   ".into();
        assert_eq!(update(&library, &data, id, &bad, 20).unwrap_err().code, "emptyTitle");
        let mut bad = form(&after);
        bad.published = Some("November 1987".into());
        assert_eq!(update(&library, &data, id, &bad, 20).unwrap_err().code, "badDate");
        assert_eq!(details(&library, &data, id).unwrap().history, 1);

        // a new cover, then two undos: the cover, then the edit
        let image = tmp.join("new.png");
        fs::write(&image, png(300, 450)).unwrap();
        let old_cover = cover(&library, &data, id).unwrap();
        set_cover(&library, &data, id, &image, 1_795_429_900).unwrap();
        assert_ne!(cover(&library, &data, id).unwrap(), old_cover);
        fs::write(tmp.join("notes.txt"), b"not an image").unwrap();
        assert_eq!(set_cover(&library, &data, id, &tmp.join("notes.txt"), 30).unwrap_err().code, "badImage");
        assert_eq!(undo(&library, &data, id).unwrap().title, "The Reaper's Apprentice");
        assert_eq!(cover(&library, &data, id).unwrap(), old_cover);

        // an AVIF image, whatever its file is called, is decoded by the window
        crate::avif::tests::window_stand_in();
        fs::write(tmp.join("amazon.jpg"), crate::avif::tests::avif(320, 480)).unwrap();
        set_cover(&library, &data, id, &tmp.join("amazon.jpg"), 1_795_429_950).unwrap();
        let decoded = cover(&library, &data, id).unwrap();
        assert_eq!(image::load_from_memory(&decoded).unwrap().height(), 480);
        assert_eq!(details(&library, &data, id).unwrap().sources["cover"][0].code, "manual");
        // (one the window cannot decode, and one too small for a cover)
        fs::write(tmp.join("damaged.avif"), crate::avif::tests::avif(77, 480)).unwrap();
        assert_eq!(set_cover(&library, &data, id, &tmp.join("damaged.avif"), 40).unwrap_err().code, "badImage");
        fs::write(tmp.join("tiny.avif"), crate::avif::tests::avif(30, 40)).unwrap();
        assert_eq!(set_cover(&library, &data, id, &tmp.join("tiny.avif"), 40).unwrap_err().code, "badImage");
        assert_eq!(cover(&library, &data, id).unwrap(), decoded);
        undo(&library, &data, id).unwrap();
        assert_eq!(cover(&library, &data, id).unwrap(), old_cover);
        let book = undo(&library, &data, id).unwrap();
        assert_eq!((book.title.as_str(), book.path.as_str()), ("Mort", "Terry Pratchett/Mort"));
        assert_eq!(details(&library, &data, id).unwrap().publisher.as_deref(), Some("Gollancz"));
        assert_eq!(undo(&library, &data, id).unwrap_err().code, "nothingToUndo");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_new_title_gives_each_file_a_name_of_its_own() {
        let (tmp, library, data, id) = library("two-files");
        // the book has a KEPUB beside its EPUB, as after a conversion for a Kobo, and a second
        // EPUB, as one made from another format is named
        let (location, mut open) = Open::book(&library, &data, id).unwrap();
        let epub = open.card.files[0].name.clone();
        assert_eq!(epub, "Mort - Terry Pratchett.epub");
        let extra = [("Mort - Terry Pratchett.kepub.epub", "KEPUB", "a kepub"), ("Mort - Terry Pratchett (2).epub", "EPUB", "another epub")];
        for (name, _, bytes) in extra {
            fs::write(open.dir.join(name), bytes).unwrap();
        }
        open.write(|card| {
            for (name, format, bytes) in extra {
                card.files.push(BookFile { name: name.into(), format: format.into(), size: bytes.len() as u64, sha256: None, converted: None });
            }
        })
        .unwrap();
        let first = fs::read(open.dir.join(&epub)).unwrap();
        drop(open);

        let mut edit = form(&details(&library, &data, id).unwrap());
        edit.title = "Death's Apprentice".into();
        let book = update(&library, &data, id, &edit, 1_795_429_800).unwrap();
        assert_ne!(book.path, location.folder);
        let dir = library.join(&book.path);
        let card = Card::read(&dir).unwrap();
        let names: Vec<&str> = card.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Death's Apprentice - Terry Pratchett.epub", "Death's Apprentice - Terry Pratchett.kepub.epub", "Death's Apprentice - Terry Pratchett (2).epub"]);
        assert!(card.renaming.is_empty());
        // each name is the file it was: none took another's place, none kept its old name
        assert_eq!(fs::read(dir.join(names[0])).unwrap(), first);
        assert_eq!(fs::read(dir.join(names[1])).unwrap(), b"a kepub");
        assert_eq!(fs::read(dir.join(names[2])).unwrap(), b"another epub");
        let books = fs::read_dir(&dir).unwrap().filter(|e| bookfile::format_of(&e.as_ref().unwrap().path()).is_some()).count();
        assert_eq!(books, 3);

        // undone, each goes back to the name it had
        undo(&library, &data, id).unwrap();
        let dir = library.join(&location.folder);
        let card = Card::read(&dir).unwrap();
        let names: Vec<&str> = card.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Mort - Terry Pratchett.epub", "Mort - Terry Pratchett.kepub.epub", "Mort - Terry Pratchett (2).epub"]);
        assert_eq!(fs::read(dir.join(names[0])).unwrap(), first);
        assert_eq!(fs::read(dir.join(names[1])).unwrap(), b"a kepub");
        assert_eq!(fs::read(dir.join(names[2])).unwrap(), b"another epub");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn two_writers_of_one_card_lose_neither_change() {
        use std::sync::{Arc, Barrier};
        let (tmp, library, data, id) = library("two-writers");
        let started = Arc::new(Barrier::new(2));
        // a slow writer: it holds the book, and writes its change a while later
        let slow = {
            let (library, data, started) = (library.clone(), data.clone(), started.clone());
            std::thread::spawn(move || {
                let (_, mut open) = Open::book(&library, &data, id).unwrap();
                started.wait();
                std::thread::sleep(std::time::Duration::from_millis(300));
                open.write(|card| card.tags.push("Kept by the first".into())).unwrap();
            })
        };
        // the second writer comes while the first holds the card: it waits, then reads what the
        // first wrote, and adds its own change to it
        started.wait();
        let book = set_read(&library, &data, id, true, 1_795_429_800).unwrap();
        slow.join().unwrap();
        let card = Card::read(&PathBuf::from(details(&library, &data, id).unwrap().folder)).unwrap();
        assert!(card.tags.contains(&"Kept by the first".to_string()));
        assert_eq!(card.reading.map(|r| r.status).as_deref(), Some("read"));
        assert!(book.tags.contains(&"Kept by the first".to_string()));

        // many writers at once, each of another field: every change is there at the end
        fs::write(tmp.join("new.png"), png(300, 450)).unwrap();
        let writers: Vec<_> = (0..4)
            .map(|n| {
                let (library, data) = (library.clone(), data.clone());
                std::thread::spawn(move || {
                    for round in 0..5 {
                        match n {
                            0 => drop(mark_reading(&library, &data, id, 10 + round, 1_795_430_000 + i64::from(round)).unwrap()),
                            1 => drop(set_cover(&library, &data, id, &library.with_file_name("new.png"), 1_795_430_000).unwrap()),
                            _ => {
                                let (_, mut open) = Open::book(&library, &data, id).unwrap();
                                open.write(|card| {
                                    card.identifiers.insert(format!("writer-{n}-{round}"), "x".into());
                                })
                                .unwrap();
                            }
                        }
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let card = Card::read(&PathBuf::from(details(&library, &data, id).unwrap().folder)).unwrap();
        for n in 2..4 {
            for round in 0..5 {
                assert!(card.identifiers.contains_key(&format!("writer-{n}-{round}")), "writer {n}, round {round}");
            }
        }
        assert_eq!(card.sources["cover"][0].code, "manual");
        assert!(card.tags.contains(&"Kept by the first".to_string()));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_cover_no_bin_takes_is_said_of_the_cover() {
        // (until session 75g of the audit: "The book could not be moved to the recycle bin")
        let (tmp, library, data, id) = library("cover-bin");
        let dir = PathBuf::from(details(&library, &data, id).unwrap().folder);
        assert!(dir.join(COVER_FILE).is_file());
        // neither bin takes it (the library's cannot be made)
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        fs::create_dir_all(library.join(".armarius")).unwrap();
        fs::write(bin::dir(&library), b"in the way").unwrap();
        let error = delete_cover_noted(&library, &data, id, None, 1, &refuses, &mut Vec::new()).unwrap_err();
        // (and no entry is left in `history/`, which would undo nothing)
        assert_eq!(details(&library, &data, id).unwrap().history, 0);
        assert_eq!(error.code, "coverTrashFailed");
        assert!(dir.join(COVER_FILE).is_file());
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Windows moves no folder while a file in it is read. A cover read for its thumbnail, or a file
    /// looked at by an antivirus, is let go of in a moment: the book goes then. One held for longer
    /// is refused, and stays whole.
    #[test]
    fn a_book_whose_cover_is_read_for_a_moment_is_removed() {
        let (tmp, library, data, id) = library("remove-read");
        let dir = PathBuf::from(details(&library, &data, id).unwrap().folder);
        fs::write(dir.join(COVER_FILE), b"a cover").unwrap();
        let before = folder_bytes(&dir);
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        #[cfg(windows)]
        {
            let held = fs::File::open(dir.join(COVER_FILE)).unwrap();
            assert_eq!(remove_with(&library, &data, id, &refuses).unwrap_err().code, "trashFailed");
            assert_eq!((folder_bytes(&dir), index::load(&data).unwrap().len()), (before.clone(), 1));
            assert!(bin::list(&library).unwrap().is_empty());
            drop(held);
        }
        let held = fs::File::open(dir.join(COVER_FILE)).unwrap();
        let reading = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(held);
        });
        assert_eq!(remove_with(&library, &data, id, &refuses).unwrap(), Gone::LibraryBin);
        reading.join().unwrap();
        assert!(!dir.exists() && index::load(&data).unwrap().is_empty());
        let binned = bin::list(&library).unwrap();
        assert_eq!(binned.len(), 1);
        bin::put_back(&library, &data, &binned[0].entry).unwrap();
        assert_eq!(folder_bytes(&dir), before);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn removes_a_book() {
        let (tmp, library, data, id) = library("remove");
        let dir = PathBuf::from(details(&library, &data, id).unwrap().folder);
        let before = folder_bytes(&dir);
        assert!(before.contains_key(card::CARD_FILE) && before.len() >= 3, "{:?}", before.keys());

        // neither bin takes it (the library's cannot be made): the book stays, in the folder and the index
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        fs::create_dir_all(library.join(".armarius")).unwrap();
        fs::write(bin::dir(&library), b"in the way").unwrap();
        assert_eq!(remove_with(&library, &data, id, &refuses).unwrap_err().code, "trashFailed");
        assert_eq!(index::load(&data).unwrap().len(), 1);
        assert_eq!(folder_bytes(&dir), before);
        fs::remove_file(bin::dir(&library)).unwrap();

        // the system's bin refuses (a disk without one): the book goes to the library's, whole
        assert_eq!(remove_with(&library, &data, id, &refuses).unwrap(), Gone::LibraryBin);
        assert!(index::load(&data).unwrap().is_empty());
        assert!(!library.join("Terry Pratchett").exists());
        assert_eq!(details(&library, &data, id).unwrap_err().code, "bookNotInLibrary");
        let binned = bin::list(&library).unwrap();
        assert_eq!(binned.iter().map(|b| (b.kind, b.name.as_str(), b.from.as_str())).collect::<Vec<_>>(), [(bin::Kind::Book, "Mort", "Terry Pratchett/Mort")]);
        assert_eq!(folder_bytes(&bin::dir(&library).join(&binned[0].entry).join("Mort")), before);
        // the folder read again, and the watcher, do not take it for a book of the library
        index::scan(&library, &data, |_, _| {}).unwrap();
        assert!(index::load(&data).unwrap().is_empty());
        assert_eq!(folder::watch::place(&library, &data, &bin::dir(&library).join(&binned[0].entry).join("Mort").join(card::CARD_FILE)), None);
        // the library itself is still a library
        assert!(folder::read_marker(&library).is_some());

        // put back: in its place, with its card, and in the index
        let back = bin::put_back(&library, &data, &binned[0].entry).unwrap();
        assert_eq!((back.kind, back.place.as_str()), (bin::Kind::Book, "Terry Pratchett/Mort"));
        assert_eq!(back.changed.books.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Mort"]);
        assert_eq!(folder_bytes(&dir), before);
        assert!(bin::list(&library).unwrap().is_empty());
        let id = index::load(&data).unwrap()[0].id;
        assert_eq!(details(&library, &data, id).unwrap().book.title, "Mort");

        // the system's bin takes it: nothing in the library's
        // (the test deletes for good, to leave nothing in the real recycle bin)
        let deletes = |dir: &Path| fs::remove_dir_all(dir).map_err(|e| e.to_string());
        assert_eq!(remove_with(&library, &data, id, &deletes).unwrap(), Gone::SystemBin);
        assert!(index::load(&data).unwrap().is_empty());
        assert!(bin::list(&library).unwrap().is_empty());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn does_one_thing_to_each_book_chosen() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (tmp, library, data, id) = library("each");
        let uuid = details(&library, &data, id).unwrap().book.uuid.unwrap();
        let mort = Chosen { id, uuid: uuid.clone() };
        let never = AtomicBool::new(false);
        let deletes = |dir: &Path| fs::remove_dir_all(dir).map_err(|e| e.to_string());
        // a number that names another book now is refused; the others are done all the same
        let other = Chosen { id, uuid: "another book".into() };
        let done = to_each(&library, &data, &[other, mort.clone()], ToEach::Read, 0, &never, &|_, _| {}, &deletes);
        assert_eq!(done.changed.iter().map(|b| b.read.as_deref()).collect::<Vec<_>>(), [Some("read")]);
        assert_eq!(done.failed.iter().map(|f| f.error.code).collect::<Vec<_>>(), ["bookNotInLibrary"]);
        assert!(!done.stopped);
        // stopped after the first book: the second is not touched
        let stop = AtomicBool::new(false);
        let told = std::cell::Cell::new(0);
        let done = to_each(
            &library,
            &data,
            &[mort.clone(), mort.clone()],
            ToEach::Unread,
            0,
            &stop,
            &|n, total| {
                told.set(n);
                assert_eq!(total, 2);
                stop.store(true, Ordering::SeqCst);
            },
            &deletes,
        );
        assert_eq!((done.changed.len(), done.stopped, told.get()), (1, true, 1));
        assert_eq!(done.changed[0].read, None);
        // removed on a disk without a recycle bin: the book leaves the folder and the index, for
        // the library's bin, and the window is told
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        let done = to_each(&library, &data, &[mort], ToEach::Remove, 0, &never, &|_, _| {}, &refuses);
        assert_eq!((done.removed.as_slice(), done.library_bin.as_slice()), ([id].as_slice(), [id].as_slice()));
        assert_eq!(bin::list(&library).unwrap().len(), 1);
        assert!(index::load(&data).unwrap().is_empty());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn notes_how_far_a_book_was_read_here() {
        let (tmp, library, data, id) = library("reading");
        let dir = PathBuf::from(details(&library, &data, id).unwrap().folder);
        // the file the reading engine is given is the book's own
        let files = details(&library, &data, id).unwrap().files;
        assert!(crate::reading::file(&dir, &files, "EPUB").unwrap().starts_with(b"PK"));

        let book = mark_reading(&library, &data, id, 12, 1_795_000_000).unwrap();
        assert_eq!(book.read.as_deref(), Some("reading"));
        let reading = Card::read(&dir).unwrap().reading.unwrap();
        assert_eq!((reading.status.as_str(), reading.percent, reading.source.as_deref()), ("reading", Some(12), Some(OWN_READER)));

        // the same place again: the card is left as it is
        let written = fs::metadata(dir.join(card::CARD_FILE)).unwrap().modified().unwrap();
        mark_reading(&library, &data, id, 12, 1_795_000_500).unwrap();
        assert_eq!(fs::metadata(dir.join(card::CARD_FILE)).unwrap().modified().unwrap(), written);

        // the end reached: the book is read, and reading it again undoes nothing
        let book = mark_reading(&library, &data, id, 100, 1_795_001_000).unwrap();
        assert_eq!(book.read.as_deref(), Some("read"));
        assert_eq!(Card::read(&dir).unwrap().reading.unwrap().percent, None);
        let book = mark_reading(&library, &data, id, 5, 1_795_002_000).unwrap();
        assert_eq!(book.read.as_deref(), Some("read"));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_dates_typed_by_hand() {
        assert_eq!(tidy_date(&Some("1987".into())).unwrap().as_deref(), Some("1987-01-01"));
        assert_eq!(tidy_date(&Some(" 1987-11 ".into())).unwrap().as_deref(), Some("1987-11-01"));
        assert_eq!(tidy_date(&Some("1987-11-12".into())).unwrap().as_deref(), Some("1987-11-12"));
        assert_eq!(tidy_date(&Some("".into())).unwrap(), None);
        assert_eq!(tidy_date(&None).unwrap(), None);
        for bad in ["87", "1987-13", "1987-11-32", "1987-1-1", "1987-11-12-01", "soon"] {
            assert_eq!(tidy_date(&Some(bad.into())).unwrap_err().code, "badDate", "{bad}");
        }
    }

    #[test]
    fn a_number_emptied_by_hand_is_no_number() {
        let (tmp, library, data, id) = library("unnumbered");
        let mut edit = form(&details(&library, &data, id).unwrap());
        // the number left empty: in the series, and not its first
        edit.series = Some(SeriesRef { name: "Discworld".into(), index: None });
        let book = update(&library, &data, id, &edit, 1_795_429_800).unwrap();
        assert_eq!((book.series.as_deref(), book.series_index), (Some("Discworld"), None));
        assert_eq!(Card::read(&library.join(&book.path)).unwrap().series, Some(SeriesRef { name: "Discworld".into(), index: None }));
        // the form of such a book sent back as it is writes nothing
        let shown = details(&library, &data, id).unwrap();
        assert_eq!(form(&shown).series, Some(SeriesRef { name: "Discworld".into(), index: None }));
        update(&library, &data, id, &form(&shown), 1_795_429_900).unwrap();
        assert_eq!(details(&library, &data, id).unwrap().history, shown.history);
        // nought typed is nought, and a number typed again comes back
        for number in [0.0, 1.0] {
            edit.series = Some(SeriesRef { name: "Discworld".into(), index: Some(number) });
            assert_eq!(update(&library, &data, id, &edit, 1_795_430_000).unwrap().series_index, Some(number));
        }
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }
}
