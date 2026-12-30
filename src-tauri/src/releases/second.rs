//! A second source's opinion on a series: its list compared with the first one's, work by work.
//!
//! The sources do not number a series alike, so a number is never compared before the titles have
//! said that two lists name the same works. What the second source may do:
//! - add what the first lacks: a book holding several volumes, or a volume, at the first list's
//!   own numbers;
//! - say that a volume told missing is owned: under another title of the work, or in a book it
//!   knows to hold it.
//!
//! A volume it adds is told missing only when nothing owned may hold it (`leave_out`).
//!
//! It never removes a volume the first source lists, nor changes its title, its date or its
//! number. What the two say otherwise and nothing here can settle is kept with the result
//! (`Dispute`), and changes nothing.

use super::{Bundle, Catalog, FLOOD_MISSING, OwnedBook, RawVolume, UnitResult, Volume, VolumeStatus, WatchUnit};
use crate::titles::{BookTitle, same_book, same_work, whole};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The second source asked about a series, kept with its result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Second {
    pub source: String,
    pub name: String,
    pub url: String,
    /// When it answered (seconds since 1970): earlier than the check when it could not be asked
    /// since, and what it said then was kept.
    pub answered_at: u64,
    #[serde(default)]
    pub disputes: Vec<Dispute>,
}

/// What the two sources say otherwise, and the check left as the first says.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Dispute {
    pub about: Disagreement,
    pub title: String,
    /// The number the first source gives it, or those of the volumes it holds.
    #[serde(default)]
    pub first: Vec<f64>,
    /// Those the second gives: a work's in the second's own numbering, a book's in the first's.
    #[serde(default)]
    pub second: Vec<f64>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Disagreement {
    /// The same work at two numbers, in lists that differ otherwise than by a constant.
    Number,
    /// A book of the second list the first has not, whose number in the first cannot be told.
    NotPlaced,
    /// A volume told missing that the second does not list.
    NotListed,
    /// A work of the second list that may be one of the first's: the titles alone do not say.
    Unsure,
    /// A book holding several volumes, not the same ones in both.
    Holds,
    /// A volume the first list lacks, that may be in a book owned: an omnibus of the series
    /// neither source says the contents of.
    MayBeHeld,
}

/// A second source's list.
pub(super) struct List {
    pub source: &'static str,
    pub name: String,
    pub url: String,
    pub works: Vec<Work>,
    pub omnibuses: Vec<Holding>,
    /// The omnibus volumes it says nothing of the contents of, each by its titles.
    pub unsaid: Vec<Vec<String>>,
}

pub(super) struct Work {
    pub volume: RawVolume,
    /// Every title it is known by, in every language.
    pub titles: Vec<String>,
    /// The source numbers it (else its position was made from the dates).
    pub numbered: bool,
    /// A short story or a novella.
    pub short: bool,
}

/// A book holding several volumes of a second list.
pub(super) struct Holding {
    pub titles: Vec<String>,
    /// The works it holds, by their place in the list.
    pub holds: Vec<usize>,
    pub authors: Vec<String>,
}

/// The books holding several volumes without those whose title is that of two of them, which do
/// not hold the same volumes; and each title once.
pub(super) fn said_once(bundles: Vec<Bundle>) -> Vec<Bundle> {
    let mut by_title: HashMap<String, Option<Vec<f64>>> = HashMap::new();
    for bundle in &bundles {
        by_title.entry(whole(&bundle.title)).and_modify(|known| *known = known.take().filter(|p| *p == bundle.positions)).or_insert_with(|| Some(bundle.positions.clone()));
    }
    let mut seen = HashSet::new();
    bundles.into_iter().filter(|b| by_title.get(&whole(&b.title)).is_some_and(Option::is_some) && seen.insert(whole(&b.title))).collect()
}

fn whole_number(position: f64) -> bool {
    position.fract().abs() < 1e-6
}

fn same_number(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The list names this book: a volume, or a book holding several.
fn names(catalog: &Catalog, book: &OwnedBook) -> bool {
    catalog.volumes.iter().any(|v| same_work(&v.title, &book.title)) || catalog.bundles.iter().any(|b| same_book(&b.title, &book.title))
}

/// Whether a second source can change the answer: it is asked only then.
/// - A volume is told missing.
/// - A book of the series is one the list does not name.
/// - Another book of its authors bears the name of the series, and the list does not name it:
///   "The Chronicles of Malus Darkblade: Volume Two", filed in "Warhammer Chronicles", when the
///   list of "Darkblade" stops with volume one.
/// - It added something the last time: not asked, its volumes would go.
pub(super) fn may_help(catalog: &Catalog, volumes: &[Volume], unit: &WatchUnit, previous: Option<&UnitResult>) -> bool {
    if volumes.iter().any(|v| v.status == VolumeStatus::Missing && !v.extra) || previous.is_some_and(added) {
        return true;
    }
    let owned: HashSet<i64> = volumes.iter().filter_map(|v| v.owned_book_id).collect();
    if unit.owned.iter().any(|book| !owned.contains(&book.id) && !names(catalog, book)) {
        return true;
    }
    let series: Vec<String> =
        [catalog.name.as_str(), unit.cycle.as_deref().unwrap_or(&unit.series)].iter().map(|name| whole(name)).filter(|name| name.chars().count() >= 6).map(|name| format!(" {name} ")).collect();
    unit.elsewhere.iter().any(|book| {
        let title = format!(" {} ", whole(&book.title));
        series.iter().any(|name| title.contains(name.as_str()) && title != *name) && !owned.contains(&book.id) && !names(catalog, book)
    })
}

/// The second source gave this result something the first does not have.
fn added(result: &UnitResult) -> bool {
    result.second.is_some() && (result.volumes.iter().any(|v| v.added_by.is_some() || v.other_title.is_some()) || result.bundles.iter().any(|b| b.added_by.is_some()))
}

/// Which volume of the first list each work of the second is.
enum Is {
    /// This one, by its place in the first list.
    Volume(usize),
    /// Perhaps one of the list's: the titles say too much, or too little.
    Unsure,
    /// None of them.
    Other,
}

/// The works of the second list among the volumes of the first, and what is added to a number of
/// the second to have the first's, when every work found says the same (at least two).
fn compare(first: &Catalog, list: &List) -> (Vec<Is>, Option<f64>) {
    let volumes: Vec<BookTitle> = first.volumes.iter().map(|v| BookTitle::of(&v.title)).collect();
    let works: Vec<Vec<BookTitle>> = list.works.iter().map(|w| w.titles.iter().map(|t| BookTitle::of(t)).collect()).collect();
    // by the whole title first
    let by_title: Vec<Vec<usize>> = works.iter().map(|titles| (0..volumes.len()).filter(|&v| titles.iter().any(|t| volumes[v].same(t))).collect()).collect();
    let mut found: Vec<Is> = Vec::new();
    for candidates in &by_title {
        found.push(match candidates.as_slice() {
            [] => Is::Other,
            // two works of the second under this one title: which is it?
            [v] if by_title.iter().filter(|other| other.contains(v)).count() == 1 => Is::Volume(*v),
            _ => Is::Unsure,
        });
    }
    let steps: Vec<f64> = found
        .iter()
        .zip(&list.works)
        .filter_map(|(is, work)| match is {
            Is::Volume(v) if work.numbered => Some((first.volumes[*v].position, work.volume.position)),
            _ => None,
        })
        .filter(|(a, b)| whole_number(*a) && whole_number(*b))
        .map(|(a, b)| a - b)
        .collect();
    let step = steps.first().copied().filter(|step| steps.len() >= 2 && steps.iter().all(|s| same_number(*s, *step)));
    let taken: HashSet<usize> = found.iter().filter_map(|is| if let Is::Volume(v) = is { Some(*v) } else { None }).collect();
    for (i, work) in list.works.iter().enumerate() {
        let candidates: Vec<usize> = match &found[i] {
            Is::Volume(_) => continue,
            Is::Unsure => by_title[i].clone(),
            // `same_work` takes "Gaunt's Ghosts: Necropolis" for "Gaunt's Ghosts: Honour Guard":
            // it says "perhaps", and the number says which
            Is::Other => (0..volumes.len()).filter(|v| !taken.contains(v) && work.titles.iter().any(|t| same_work(t, &first.volumes[*v].title))).collect(),
        };
        if candidates.is_empty() {
            continue;
        }
        let at = step.map(|step| work.volume.position + step);
        found[i] = match candidates.iter().find(|v| !taken.contains(v) && at.is_some_and(|at| work.numbered && same_number(first.volumes[**v].position, at))) {
            Some(v) => Is::Volume(*v),
            None => Is::Unsure,
        };
    }
    (found, step)
}

/// Adds to the first list what the second knows and it does not. Nothing when the second is not
/// a list of the same series: fewer than two works in common, or fewer than half of the shorter.
pub(super) fn cross(first: &mut Catalog, list: &List, now: u64) -> Option<Second> {
    let (found, step) = compare(first, list);
    let common = found.iter().filter(|is| matches!(is, Is::Volume(_))).count();
    let shorter = first.volumes.iter().filter(|v| whole_number(v.position)).count().min(list.works.iter().filter(|w| w.numbered && !w.short).count());
    if common < 2 || common * 2 < shorter {
        return None;
    }
    let mut disputes = Vec::new();
    let mut say = |about, title: &str, first: &[f64], second: &[f64]| disputes.push(Dispute { about, title: title.to_string(), first: first.to_vec(), second: second.to_vec() });
    let theirs = |work: &Work| if work.numbered { vec![work.volume.position] } else { Vec::new() };

    // the numbers of the first list each work of the second is at, added ones included
    let mut places: Vec<Option<f64>> = Vec::new();
    let mut added: Vec<RawVolume> = Vec::new();
    for (is, work) in found.iter().zip(&list.works) {
        places.push(match is {
            Is::Volume(v) => {
                let volume = &mut first.volumes[*v];
                volume.other_titles = work.titles.iter().filter(|t| whole(t) != whole(&volume.title)).cloned().collect();
                if step.is_none() && work.numbered && whole_number(volume.position) && !same_number(volume.position, work.volume.position) {
                    say(Disagreement::Number, &volume.title, &[volume.position], &theirs(work));
                }
                Some(volume.position)
            }
            Is::Unsure => {
                say(Disagreement::Unsure, &work.volume.title, &[], &theirs(work));
                None
            }
            // a side story or a short piece is not a volume the first list lacks
            Is::Other if work.short || !whole_number(work.volume.position) => None,
            Is::Other => {
                let known = first.bundles.iter().any(|b| work.titles.iter().any(|t| same_book(t, &b.title)));
                let place = step.map(|step| work.volume.position + step).filter(|p| work.numbered && !known && *p >= 1.0 && !first.volumes.iter().chain(&added).any(|v| same_number(v.position, *p)));
                match place {
                    Some(position) => added.push(RawVolume { position, added_by: Some(list.source.to_string()), ..work.volume.clone() }),
                    None => say(Disagreement::NotPlaced, &work.volume.title, &[], &theirs(work)),
                }
                place
            }
        });
    }
    // as many volumes as make a saga followed by cycle: the second list is a wider one
    if added.len() >= FLOOD_MISSING {
        for volume in added.drain(..) {
            say(Disagreement::NotPlaced, &volume.title, &[], &[volume.position - step.unwrap_or_default()]);
        }
        places.iter_mut().zip(&found).filter(|(_, is)| matches!(is, Is::Other)).for_each(|(place, _)| *place = None);
    }

    let mut bundles: Vec<Bundle> = Vec::new();
    for holding in &list.omnibuses {
        let mut positions: Vec<f64> = holding.holds.iter().filter_map(|i| places[*i]).collect();
        positions.sort_by(f64::total_cmp);
        if positions.is_empty() {
            continue;
        }
        let mut told = false;
        for title in &holding.titles {
            // the title of a work is that work, never a book holding several
            if list.works.iter().any(|w| w.titles.iter().any(|t| same_book(t, title))) {
                continue;
            }
            match first.bundles.iter().find(|b| same_book(&b.title, title)) {
                Some(known) => {
                    let same = known.positions.len() == positions.len() && known.positions.iter().all(|p| positions.iter().any(|q| same_number(*p, *q)));
                    // (a book the first only calls "omnibus" holds the series: no number to compare)
                    if !told && !known.positions.is_empty() && !same {
                        told = true;
                        say(Disagreement::Holds, title, &known.positions, &positions);
                    }
                }
                None => bundles.push(Bundle { title: title.clone(), positions: positions.clone(), authors: holding.authors.clone(), added_by: Some(list.source.to_string()) }),
            }
        }
    }
    let known: HashSet<usize> = found.iter().filter_map(|is| if let Is::Volume(v) = is { Some(*v) } else { None }).collect();
    for (i, volume) in first.volumes.iter().enumerate().filter(|(i, v)| !known.contains(i) && whole_number(v.position)) {
        // (one the second may list is said unsure already)
        if !list.works.iter().zip(&found).any(|(w, is)| matches!(is, Is::Unsure) && w.titles.iter().any(|t| same_work(t, &first.volumes[i].title))) {
            say(Disagreement::NotListed, &volume.title, &[volume.position], &[]);
        }
    }
    first.bundles.extend(said_once(bundles));
    first.volumes.extend(added);
    first.volumes.sort_by(|a, b| a.position.total_cmp(&b.position));
    Some(Second { source: list.source.to_string(), name: list.name.clone(), url: list.url.clone(), answered_at: now, disputes })
}

/// The second source could not be asked: what it added the last time stays, when the first list is
/// still the same one and does not have it since. A volume it added would else be there one week,
/// away the next, and told new the third.
pub(super) fn carry(first: &mut Catalog, previous: Option<&UnitResult>) -> Option<Second> {
    let previous = previous.filter(|p| p.source_url.as_deref() == Some(first.url.as_str()))?;
    let second = previous.second.as_deref().cloned()?;
    for volume in &previous.volumes {
        if let Some(title) = &volume.other_title
            && let Some(same) = first.volumes.iter_mut().find(|v| same_number(v.position, volume.position) && v.title == volume.title)
        {
            same.other_titles.push(title.clone());
        }
        if volume.added_by.is_some() && !first.volumes.iter().any(|v| same_number(v.position, volume.position) || same_book(&v.title, &volume.title)) {
            first.volumes.push(volume.listed());
        }
    }
    for bundle in previous.bundles.iter().filter(|b| b.added_by.is_some()) {
        if !first.bundles.iter().any(|b| same_book(&b.title, &bundle.title)) {
            first.bundles.push(bundle.clone());
        }
    }
    first.volumes.sort_by(|a, b| a.position.total_cmp(&b.position));
    Some(second)
}

impl Second {
    /// Takes back what it added and the check tells missing, when a book owned is an omnibus of the
    /// series nobody says the contents of: the volume may be in it. True when something was.
    pub(super) fn leave_out(&mut self, first: &mut Catalog, volumes: &[Volume], unsaid: &[Vec<String>], unit: &WatchUnit) -> bool {
        let said = |title: &str| first.bundles.iter().any(|b| !b.positions.is_empty() && same_book(&b.title, title));
        if !unit.owned.iter().chain(&unit.elsewhere).any(|book| unsaid.iter().flatten().any(|title| same_book(title, &book.title)) && !said(&book.title)) {
            return false;
        }
        let doubtful: Vec<&Volume> = volumes.iter().filter(|v| v.added_by.is_some() && v.status == VolumeStatus::Missing).collect();
        let held = |position: f64| doubtful.iter().any(|v| same_number(v.position, position));
        first.volumes.retain(|v| v.added_by.is_none() || !held(v.position));
        for bundle in first.bundles.iter_mut().filter(|b| b.added_by.is_some()) {
            bundle.positions.retain(|p| !held(*p));
        }
        first.bundles.retain(|b| b.added_by.is_none() || !b.positions.is_empty());
        self.disputes.extend(doubtful.iter().map(|v| Dispute { about: Disagreement::MayBeHeld, title: v.title.clone(), first: Vec::new(), second: vec![v.position] }));
        !doubtful.is_empty()
    }

    /// Of the volumes it does not list, those told missing alone are worth a word: a volume owned
    /// exists.
    pub(super) fn settled(mut self, volumes: &[Volume]) -> Second {
        self.disputes.retain(|d| d.about != Disagreement::NotListed || volumes.iter().any(|v| v.status == VolumeStatus::Missing && v.title == d.title));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Shelf, UnitStatus, WatchedBook, classify, isfdb::Isfdb, refresh, second_opinion, units};
    use super::*;

    const NOW: u64 = 1_798_500_000; // 2026-12-28

    fn book(id: i64, title: &str, author: &str, series: &str, index: f64) -> WatchedBook {
        WatchedBook { id, title: title.into(), authors: vec![author.into()], series: Some(series.into()), series_index: Some(index), ..Default::default() }
    }

    fn raw(position: f64, title: &str, year: i32) -> RawVolume {
        RawVolume {
            position,
            title: title.into(),
            date: Some(format!("{year}-06-01")),
            year: Some(year),
            readers: Some(100),
            url: None,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            other_titles: Vec::new(),
            added_by: None,
        }
    }

    fn hardcover(name: &str, volumes: Vec<RawVolume>, bundles: &[(&str, &[f64])]) -> Catalog {
        Catalog {
            source: "hardcover",
            name: name.into(),
            url: format!("https://hardcover.app/series/{}", name.to_lowercase().replace(' ', "-")),
            volumes,
            min_readers: Some(20),
            bundles: bundles.iter().map(|(title, positions)| Bundle { title: title.to_string(), positions: positions.to_vec(), authors: Vec::new(), added_by: None }).collect(),
        }
    }

    /// Two series of ISFDB's backup of 2026-12-26, row for row.
    const TWO_SERIES: &str = include_str!("isfdb_pages/two_series.sql");

    fn work(position: f64, title: &str, year: i32) -> Work {
        Work { volume: RawVolume { readers: None, ..raw(position, title, year) }, titles: vec![title.into()], numbered: true, short: false }
    }

    fn list(works: Vec<Work>, omnibuses: &[(&str, &[usize])]) -> List {
        List {
            source: "isfdb",
            name: "The series".into(),
            url: "https://www.isfdb.org/cgi-bin/pe.cgi?1".into(),
            works,
            omnibuses: omnibuses.iter().map(|(title, holds)| Holding { titles: vec![title.to_string()], holds: holds.to_vec(), authors: Vec::new() }).collect(),
            unsaid: Vec::new(),
        }
    }

    /// A check of one series of these books, with this file of ISFDB's.
    fn checked(isfdb: &Isfdb, books: &[WatchedBook], series: &str, mut catalog: Catalog, previous: Option<&UnitResult>) -> UnitResult {
        let (all, _) = units(books);
        let unit = all.iter().find(|u| u.series == series).unwrap();
        let shelf = Shelf::new(books);
        let mut volumes = classify(&catalog, &unit.owned, &unit.elsewhere, &shelf, previous, "2026-12-28", NOW);
        let second = second_opinion(Some(isfdb), vec![series.to_string()], &mut catalog, &mut volumes, unit, &shelf, previous, NOW);
        result(series, catalog, volumes, second)
    }

    fn result(series: &str, catalog: Catalog, volumes: Vec<Volume>, second: Option<Second>) -> UnitResult {
        UnitResult {
            key: format!("s:{series}"),
            series: series.into(),
            cycle: None,
            status: UnitStatus::Ok,
            source: Some("hardcover".into()),
            source_name: Some(catalog.name),
            source_url: Some(catalog.url),
            error: None,
            checked_at: NOW,
            first_checked_at: NOW,
            by_cycle: false,
            volumes,
            bundles: catalog.bundles,
            second: second.map(Box::new),
        }
    }

    fn standing(result: &UnitResult) -> Vec<(f64, VolumeStatus, Option<i64>)> {
        result.volumes.iter().map(|v| (v.position, v.status, v.owned_book_id)).collect()
    }

    fn disputes(second: &Second) -> Vec<(Disagreement, &str)> {
        second.disputes.iter().map(|d| (d.about, d.title.as_str())).collect()
    }

    /// Hardcover's list as it answered on 2026-12-28.
    fn long_price() -> (Isfdb, Vec<WatchedBook>, Catalog) {
        let isfdb = Isfdb::of_dump(TWO_SERIES);
        let books = vec![book(1, "Shadow and Betrayal", "Daniel Abraham", "The Long Price Quartet", 1.0), book(2, "Seasons of War", "Daniel Abraham", "The Long Price Quartet", 2.0)];
        let volumes = vec![raw(1.0, "A Shadow in Summer", 2006), raw(2.0, "A Betrayal in Winter", 2007), raw(3.0, "An Autumn War", 2008), raw(4.0, "The Price of Spring", 2009)];
        (isfdb, books, hardcover("Long Price Quartet", volumes, &[("Shadow and Betrayal", &[1.0, 2.0]), ("The Price of War", &[3.0, 4.0])]))
    }

    #[test]
    fn an_omnibus_the_first_source_knows_under_another_title() {
        let (isfdb, books, catalog) = long_price();
        let found = checked(&isfdb, &books, "The Long Price Quartet", catalog, None);
        use VolumeStatus::Owned;
        assert_eq!(standing(&found), vec![(1.0, Owned, Some(1)), (2.0, Owned, Some(1)), (3.0, Owned, Some(2)), (4.0, Owned, Some(2))]);
        assert!(found.volumes.iter().all(|v| v.added_by.is_none()));
        assert_eq!(
            found.bundles.iter().filter(|b| b.added_by.is_some()).map(|b| b.title.as_str()).collect::<Vec<_>>(),
            ["The Long Price: Shadow & Betrayal", "Seasons of War", "The Long Price Quartet"]
        );
        assert_eq!(found.second.unwrap().disputes, vec![]);
    }

    /// Hardcover's list of "Darkblade" stops with the third volume.
    fn darkblade() -> Catalog {
        hardcover(
            "Darkblade",
            vec![raw(0.1, "The Blood Price", 2008), raw(1.0, "The Daemon's Curse", 2005), raw(2.0, "Bloodstorm", 2005), raw(3.0, "Reaper of Souls", 2006)],
            &[("The Chronicles of Malus Darkblade Volume One", &[1.0, 2.0, 3.0])],
        )
    }

    fn darkblade_owned() -> Vec<WatchedBook> {
        vec![
            book(1, "The Blood Price", "Dan Abnett", "Darkblade", 0.1),
            book(2, "The Chronicles of Malus Darkblade: Volume One", "Dan Abnett", "Warhammer Chronicles", 1.0),
            book(3, "The Chronicles of Malus Darkblade: Volume Two", "Dan Abnett", "Warhammer Chronicles", 2.0),
        ]
    }

    const FIRST_VOLUMES: [(f64, VolumeStatus, Option<i64>); 4] =
        [(0.1, VolumeStatus::Owned, Some(1)), (1.0, VolumeStatus::Owned, Some(2)), (2.0, VolumeStatus::Owned, Some(2)), (3.0, VolumeStatus::Owned, Some(2))];

    #[test]
    fn the_volumes_a_list_stops_before() {
        let isfdb = Isfdb::of_dump(TWO_SERIES);
        let mut books = darkblade_owned();
        use VolumeStatus::{Missing, Owned};
        // nothing is told missing: the second omnibus, which the list does not name, is what makes ISFDB asked
        let found = checked(&isfdb, &books, "Darkblade", darkblade(), None);
        let first = FIRST_VOLUMES;
        // (ISFDB has a sixth, by another writer: a sequel by somebody else is left out)
        assert_eq!(standing(&found), [&first[..], &[(4.0, Owned, Some(3)), (5.0, Owned, Some(3))]].concat());
        assert_eq!(found.volumes.iter().filter(|v| v.added_by.as_deref() == Some("isfdb")).map(|v| v.title.as_str()).collect::<Vec<_>>(), ["Warpsword", "Lord of Ruin"]);

        // without it the volumes are missing, once something has ISFDB asked
        books.pop();
        let previous = found;
        let found = checked(&isfdb, &books, "Darkblade", darkblade(), Some(&previous));
        let missing = [(4.0, Missing, None), (5.0, Missing, None)];
        assert_eq!(standing(&found), [&first[..], &missing].concat());

        // and the results matched again, without a source, say as much
        let mut store = super::super::Store::default();
        store.units.insert(found.key.clone(), found);
        refresh(&mut store, &books, NOW);
        assert_eq!(standing(&store.units["s:Darkblade"])[4..], missing);
        books = darkblade_owned();
        refresh(&mut store, &books, NOW);
        assert_eq!(standing(&store.units["s:Darkblade"])[4..], missing.map(|(at, ..)| (at, Owned, Some(3))));
    }

    /// ISFDB has no edition's contents and no number for the second omnibus: the volumes it adds may
    /// be in it, and are not told missing.
    #[test]
    fn an_omnibus_owned_nobody_says_the_contents_of() {
        let unsaid: String = TWO_SERIES.lines().filter(|line| !line.starts_with("INSERT INTO `pub_content`")).collect::<Vec<_>>().join("\n");
        let isfdb = Isfdb::of_dump(&unsaid);
        let books = darkblade_owned();
        let found = checked(&isfdb, &books, "Darkblade", darkblade(), None);
        assert_eq!(standing(&found), FIRST_VOLUMES);
        let said = |found: &UnitResult| found.second.as_ref().unwrap().disputes.iter().map(|d| (d.about, d.title.clone(), d.second[0])).collect::<Vec<_>>();
        use Disagreement::MayBeHeld;
        assert_eq!(said(&found), [(MayBeHeld, "Warpsword".to_string(), 4.0), (MayBeHeld, "Lord of Ruin".to_string(), 5.0)]);
        // the first omnibus alone, whose contents Hardcover says: they are missing
        let found = checked(&isfdb, &books[..2], "Darkblade", darkblade(), Some(&found));
        assert!(found.volumes.len() == 4 && found.second.is_none(), "nothing makes ISFDB asked");
        let mut list = darkblade();
        list.volumes.push(raw(4.0, "Warpsword", 2007));
        let found = checked(&isfdb, &books[..2], "Darkblade", list, None);
        assert_eq!(standing(&found)[4..], [(4.0, VolumeStatus::Missing, None), (5.0, VolumeStatus::Missing, None)]);
    }

    /// Ben Counter's own page, as ISFDB answered it.
    #[test]
    fn two_sources_that_agree_change_nothing() {
        let isfdb = Isfdb::of_pages(&[("Ben Counter", include_bytes!("isfdb_pages/author_counter.html"))]);
        let titles = ["Soul Drinker", "The Bleeding Chalice", "Crimson Tears", "Chapter War", "Hellforged", "Phalanx"];
        let volumes: Vec<RawVolume> = titles.iter().enumerate().map(|(i, t)| raw((i + 1) as f64, t, 2002 + i as i32)).collect();
        // the last one is missing, so ISFDB is asked
        let books: Vec<WatchedBook> = titles[..5].iter().enumerate().map(|(i, t)| book(i as i64 + 1, t, "Ben Counter", "Soul Drinkers", (i + 1) as f64)).collect();
        let (all, _) = units(&books);
        let alone = classify(&hardcover("Soul Drinkers", volumes.clone(), &[]), &all[0].owned, &all[0].elsewhere, &Shelf::new(&books), None, "2026-12-28", NOW);
        let found = checked(&isfdb, &books, "Soul Drinkers", hardcover("Soul Drinkers", volumes, &[]), None);
        assert_eq!(serde_json::to_value(&found.volumes).unwrap(), serde_json::to_value(&alone).unwrap());
        assert_eq!(standing(&found)[5], (6.0, VolumeStatus::Missing, None));
        let second = found.second.unwrap();
        assert_eq!((second.name.as_str(), second.disputes.as_slice()), ("Soul Drinkers", &[][..]));
    }

    #[test]
    fn asked_only_when_it_can_change_the_answer() {
        let volumes = vec![raw(1.0, "Soul Drinker", 2002), raw(2.0, "The Bleeding Chalice", 2003)];
        let catalog = hardcover("Soul Drinkers", volumes, &[("The Soul Drinkers Omnibus", &[1.0, 2.0])]);
        let asked = |books: &[WatchedBook], previous: Option<&UnitResult>| {
            let (all, _) = units(books);
            let unit = all.iter().find(|u| u.series == "Soul Drinkers").unwrap();
            let volumes = classify(&catalog, &unit.owned, &unit.elsewhere, &Shelf::new(books), None, "2026-12-28", NOW);
            may_help(&catalog, &volumes, unit, previous)
        };
        let mut books = vec![book(1, "Soul Drinker", "Ben Counter", "Soul Drinkers", 1.0), book(2, "The Bleeding Chalice", "Ben Counter", "Soul Drinkers", 2.0)];
        assert!(!asked(&books, None));
        assert!(asked(&books[..1], None), "a volume is missing");
        // two editions of a volume, the omnibus of the list, another series of the author's: nothing to ask
        books.push(book(3, "Soul Drinker", "Ben Counter", "Soul Drinkers", 1.0));
        books.push(book(4, "The Soul Drinkers Omnibus", "Ben Counter", "Omnibus volumes", 1.0));
        books.push(book(5, "Grey Knights", "Ben Counter", "Grey Knights", 1.0));
        assert!(!asked(&books, None));
        books.push(book(6, "Phalanx", "Ben Counter", "Soul Drinkers", 6.0));
        assert!(asked(&books, None), "a book of the series the list does not name");
        books.pop();
        books.push(book(6, "Soul Drinkers: Annihilation", "Ben Counter", "Omnibus volumes", 2.0));
        assert!(asked(&books, None), "a book that bears its name");
        // what it added the last time would go if it were not asked
        books.pop();
        let mut earlier = result("Soul Drinkers", hardcover("Soul Drinkers", vec![], &[]), vec![], cross(&mut agreed(), &list(three(), &[]), NOW));
        assert!(earlier.second.is_some() && !asked(&books, Some(&earlier)));
        earlier.bundles.push(Bundle { title: "Annihilation".into(), positions: vec![4.0], authors: vec![], added_by: Some("isfdb".into()) });
        assert!(asked(&books, Some(&earlier)));
    }

    fn agreed() -> Catalog {
        hardcover("The series", vec![raw(1.0, "First Light", 2001), raw(2.0, "Second Wind", 2002)], &[])
    }

    fn three() -> Vec<Work> {
        vec![work(1.0, "First Light", 2001), work(2.0, "Second Wind", 2002), work(3.0, "Third Rail", 2003)]
    }

    fn numbers(catalog: &Catalog) -> Vec<(f64, &str)> {
        catalog.volumes.iter().map(|v| (v.position, v.title.as_str())).collect()
    }

    #[test]
    fn a_volume_is_added_at_the_first_lists_number() {
        let mut first = agreed();
        cross(&mut first, &list(three(), &[]), NOW).unwrap();
        assert_eq!(numbers(&first), [(1.0, "First Light"), (2.0, "Second Wind"), (3.0, "Third Rail")]);
        // the second counts a prequel the first does not: every number is one more
        let mut works = vec![work(1.0, "Before Dawn", 2000)];
        works.extend(three().into_iter().map(|w| Work { volume: RawVolume { position: w.volume.position + 1.0, ..w.volume }, ..w }));
        let mut first = agreed();
        let second = cross(&mut first, &list(works, &[("The Series: Last Books", &[2, 3])]), NOW).unwrap();
        assert_eq!(numbers(&first), [(1.0, "First Light"), (2.0, "Second Wind"), (3.0, "Third Rail")]);
        assert_eq!(first.bundles[0].positions, [2.0, 3.0]);
        // the prequel has no number there
        assert_eq!(disputes(&second), [(Disagreement::NotPlaced, "Before Dawn")]);
        // neither a short piece nor a side story is a volume the first lacks
        let mut works = three();
        works[2].short = true;
        works.push(work(2.5, "Between Two", 2002));
        let mut first = agreed();
        assert_eq!(cross(&mut first, &list(works, &[]), NOW).unwrap().disputes, vec![]);
        assert_eq!(first.volumes.len(), 2);
    }

    #[test]
    fn a_number_that_cannot_be_told_is_said_and_adds_nothing() {
        // another order: the story's against the publication's
        let mut first = agreed();
        first.volumes.push(raw(4.0, "Fifth Column", 2005));
        let works = vec![work(1.0, "Second Wind", 2002), work(2.0, "First Light", 2001), work(3.0, "Third Rail", 2003)];
        let second = cross(&mut first, &list(works, &[("Two and Three", &[0, 2])]), NOW).unwrap();
        assert_eq!(numbers(&first), [(1.0, "First Light"), (2.0, "Second Wind"), (4.0, "Fifth Column")]);
        assert_eq!(
            disputes(&second),
            [(Disagreement::Number, "Second Wind"), (Disagreement::Number, "First Light"), (Disagreement::NotPlaced, "Third Rail"), (Disagreement::NotListed, "Fifth Column")]
        );
        // work by work, the omnibus still holds the volume both know, at the first's number
        assert_eq!(first.bundles[0].positions, [2.0]);
        // a number the first list gives to another work
        let mut first = agreed();
        first.volumes.push(raw(3.0, "Something Else", 2003));
        let second = cross(&mut first, &list(three(), &[]), NOW).unwrap();
        assert_eq!(first.volumes.len(), 3);
        assert_eq!(disputes(&second), [(Disagreement::NotPlaced, "Third Rail"), (Disagreement::NotListed, "Something Else")]);
    }

    #[test]
    fn a_volume_of_the_first_list_is_never_removed() {
        // of the same year, and under a title that looks the same as an added one's
        let mut first = agreed();
        first.volumes[1].title = "The Series: Second Wind".into();
        first.volumes[1].readers = Some(15);
        let works = vec![work(1.0, "First Light", 2001), work(2.0, "The Series: Second Wind", 2002), work(3.0, "The Series: Third Rail", 2002)];
        cross(&mut first, &list(works, &[]), NOW).unwrap();
        assert_eq!(first.volumes.len(), 3);
        first.volumes.reverse();
        let volumes = classify(&first, &[], &[], &Shelf::default(), None, "2026-12-28", NOW);
        assert!(volumes.iter().any(|v| v.title == "The Series: Second Wind"), "{volumes:?}");
        // told missing, and unknown to the second source: said, and left
        let mut first = agreed();
        first.volumes.push(raw(3.0, "Only Here", 2004));
        let second = cross(&mut first, &list(three()[..2].iter().map(|w| work(w.volume.position, &w.volume.title, 2001)).collect(), &[]), NOW).unwrap();
        let volumes = classify(&first, &[], &[], &Shelf::default(), None, "2026-12-28", NOW);
        assert_eq!(volumes.len(), 3);
        assert_eq!(disputes(&second.clone().settled(&volumes)), [(Disagreement::NotListed, "Only Here")]);
        assert_eq!(second.settled(&volumes[..2]).disputes, vec![]);
    }

    /// `same_work` takes two titles that begin alike before a colon for one work.
    #[test]
    fn titles_that_begin_alike_are_not_one_work() {
        let mut first = agreed();
        first.volumes.push(raw(3.0, "The Ghosts: Necropolis", 2003));
        let mut works = three();
        works.pop();
        works.push(work(4.0, "The Ghosts: Honour Guard", 2004));
        let second = cross(&mut first, &list(works, &[("Two Ghosts", &[1, 2])]), NOW).unwrap();
        assert_eq!(first.volumes.len(), 3);
        assert_eq!(first.bundles[0].positions, [2.0]);
        assert_eq!(disputes(&second), [(Disagreement::Unsure, "The Ghosts: Honour Guard")]);
    }

    #[test]
    fn another_series_says_nothing() {
        let mut first = agreed();
        let works = vec![work(1.0, "First Light", 2001), work(2.0, "Elsewhere", 2002), work(3.0, "Nowhere", 2003)];
        assert!(cross(&mut first, &list(works, &[("All", &[0, 1, 2])]), NOW).is_none());
        assert!(first.bundles.is_empty() && first.volumes.len() == 2);
        // a world wider than the series: none of its books is added
        let mut works = three();
        works.extend((4..40).map(|n| work(n as f64, &format!("Another Tale Numbered {n}"), 2010)));
        let second = cross(&mut first, &list(works, &[]), NOW).unwrap();
        assert_eq!((first.volumes.len(), second.disputes.len()), (2, 37));
    }

    #[test]
    fn an_omnibus_both_know_is_the_first_sources() {
        let mut first = hardcover("The series", vec![raw(1.0, "First Light", 2001), raw(2.0, "Second Wind", 2002), raw(3.0, "Third Rail", 2003)], &[("Collected", &[1.0, 2.0]), ("All of It", &[])]);
        let second = cross(&mut first, &list(three(), &[("Collected", &[0, 1, 2]), ("All of It", &[0, 1]), ("Second Wind", &[1, 2]), ("Twice", &[0, 1]), ("Twice", &[1, 2])]), NOW).unwrap();
        // nothing is added: not under the title of a volume, nor under one title for two books
        assert_eq!(first.bundles.iter().map(|b| (b.title.as_str(), b.positions.len())).collect::<Vec<_>>(), [("Collected", 2), ("All of It", 0)]);
        assert_eq!(second.disputes, [Dispute { about: Disagreement::Holds, title: "Collected".into(), first: vec![1.0, 2.0], second: vec![1.0, 2.0, 3.0] }]);
    }

    #[test]
    fn a_volume_owned_under_a_title_only_the_second_source_knows() {
        let books = [book(1, "First Light", "A. Writer", "The Series", 1.0), book(7, "Le Second Souffle", "A. Writer", "Romans", 3.0), book(8, "La Première Lueur", "A. Writer", "Romans", 4.0)];
        let (all, _) = units(&books);
        let unit = all.iter().find(|u| u.series == "The Series").unwrap();
        let shelf = Shelf::new(&books);
        let mut first = agreed();
        let mut works = three();
        works[0].titles.push("La Première Lueur".into());
        works[1].titles.push("Le Second Souffle".into());
        works.pop();
        let second = cross(&mut first, &list(works, &[]), NOW);
        let volumes = classify(&first, &unit.owned, &unit.elsewhere, &shelf, None, "2026-12-28", NOW);
        let found = result("The Series", first, volumes, second);
        use VolumeStatus::{Missing, Owned};
        // the first is owned under its own title: the other edition changes nothing
        assert_eq!(standing(&found), [(1.0, Owned, Some(1)), (2.0, Owned, Some(7))]);
        assert_eq!(found.volumes.iter().map(|v| v.other_title.as_deref()).collect::<Vec<_>>(), [None, Some("Le Second Souffle")]);
        // kept, and matched again; then the book goes
        let mut store = super::super::Store::default();
        store.units.insert(found.key.clone(), serde_json::from_str(&serde_json::to_string(&found).unwrap()).unwrap());
        refresh(&mut store, &books, NOW);
        assert_eq!(standing(&store.units["s:The Series"]), [(1.0, Owned, Some(1)), (2.0, Owned, Some(7))]);
        refresh(&mut store, &books[..1], NOW);
        assert_eq!(standing(&store.units["s:The Series"]), [(1.0, Owned, Some(1)), (2.0, Missing, None)]);
    }

    #[test]
    fn what_it_said_stays_while_it_cannot_be_asked() {
        let mut first = agreed();
        let second = cross(&mut first, &list(three(), &[("Two in One", &[1, 2])]), NOW);
        let volumes = classify(&first, &[], &[], &Shelf::default(), None, "2026-12-28", NOW);
        let earlier = result("The Series", first, volumes, second);
        let mut again = agreed();
        let kept = carry(&mut again, Some(&earlier)).unwrap();
        assert_eq!(kept.answered_at, NOW);
        assert_eq!(numbers(&again), [(1.0, "First Light"), (2.0, "Second Wind"), (3.0, "Third Rail")]);
        assert_eq!((again.volumes[2].added_by.as_deref(), again.bundles.len()), (Some("isfdb"), 1));
        // the first list has the volume by now: once
        let mut grown = agreed();
        grown.volumes.push(raw(3.0, "Third Rail", 2003));
        carry(&mut grown, Some(&earlier)).unwrap();
        assert_eq!(grown.volumes.len(), 3);
        assert!(grown.volumes[2].added_by.is_none());
        // another list, or nothing before: nothing to keep
        let mut other = hardcover("Another list", agreed().volumes, &[]);
        assert!(carry(&mut other, Some(&earlier)).is_none() && carry(&mut agreed(), None).is_none());
        assert_eq!(other.volumes.len(), 2);
    }

    #[test]
    fn an_added_volume_without_a_date_is_not_announced() {
        // Hardcover dates every released book, ISFDB does not
        let mut works = three();
        works[2].volume.date = None;
        works[2].volume.year = None;
        let mut first = agreed();
        cross(&mut first, &list(works, &[]), NOW).unwrap();
        let volumes = classify(&first, &[], &[], &Shelf::default(), None, "2026-12-28", NOW);
        assert_eq!(volumes[2].status, VolumeStatus::Missing);
        // one ISFDB calls forthcoming is coming, and still is when the results are matched again
        let mut works = three();
        works[2].volume.date = Some(super::super::FORTHCOMING.into());
        works[2].volume.year = None;
        let mut first = agreed();
        let second = cross(&mut first, &list(works, &[]), NOW);
        let books = [book(1, "First Light", "A. Writer", "The Series", 1.0)];
        let volumes = classify(&first, &[], &[], &Shelf::default(), None, "2026-12-28", NOW);
        let mut store = super::super::Store::default();
        store.units.insert("s:The Series".into(), result("The Series", first, volumes, second));
        refresh(&mut store, &books, NOW);
        let last = &store.units["s:The Series"].volumes[2];
        assert_eq!((last.status, last.date.as_deref()), (VolumeStatus::Upcoming, None));
    }
}
