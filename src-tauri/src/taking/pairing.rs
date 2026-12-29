//! Which file here is which of the computer's, and what is to be done with each.
//!
//! A name does not tell: changing a title renames a book's files, here as there, and a file may take
//! the name another had. A file is known by its bytes first, those the computer gave the last time or
//! gives now; by its name only when its bytes are nobody's (it was changed here), or are not there.

use super::{CardGiven, FileGiven, Record};
use crate::bookfile;
use crate::error::AppResult;
use crate::folder::card::{BookFile, COVER_FILE, Card, one_file, own_file, plain_name};
use crate::folder::{create, names};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// What becomes of a file the computer gives. `mine` is the place, in the card here, of the file it is.
#[derive(Debug, PartialEq)]
pub(super) enum Does {
    /// What is here under that name stays: it is the one given before, or this device's own.
    Stays { mine: usize },
    /// What the computer gives now is here already, under this name.
    IsHere { name: String, print: String },
    /// It is to come, under this name, in place of the file here it is.
    Comes { name: String, mine: Option<usize> },
    /// It was given, and removed here.
    Removed,
}

#[derive(Debug, Default)]
pub(super) struct Plan {
    /// One for each file given, in their order, with the print it was last given with.
    pub does: Vec<(Does, Option<String>)>,
    /// The files here, by their place in the card, that are none of those given: this device's own…
    pub stays: Vec<usize>,
    /// … and those that were given, and that the computer has removed since.
    pub leaves: Vec<usize>,
}

fn same_name(one: &str, other: &str) -> bool {
    // (as a folder of Windows or of the Mac knows it: "A.epub" is "a.epub")
    names::key(one) == names::key(other)
}

/// The print of what the disk has under a name, read whole, since a size says little; None when there
/// is no such file. One that cannot be read is an error: it is not one that is not there.
fn on_disk(dir: &Path, name: &str) -> AppResult<Option<String>> {
    if !plain_name(name) {
        return Ok(None);
    }
    match fs::symlink_metadata(dir.join(name)) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    Ok(own_file(dir, name).map(|path| create::hash_file(&path)).transpose()?.map(|(print, _)| print))
}

/// Puts in `mine`, the card of the book here, what a program ended in the middle had put in the folder
/// and not on the card: a file no card names yet, or the bytes of one that was replaced. Nothing is
/// written, and nothing looked at unless there was such a cut.
pub(super) fn name_what_a_cut_left(dir: &Path, mine: &mut Card, record: &Record) -> AppResult<()> {
    let placed = |print: &str| record.placing.get(print).is_some_and(|name| name != COVER_FILE);
    if !record.placing.values().any(|name| name != COVER_FILE) {
        return Ok(());
    }
    let size = |name: &str| fs::metadata(dir.join(name)).map(|about| about.len());
    for file in &mut mine.files {
        if let Some(print) = on_disk(dir, &file.name)?.filter(|print| placed(print) && file.sha256.as_ref() != Some(print)) {
            (file.size, file.sha256) = (size(&file.name)?, Some(print));
        }
    }
    let mut there: Vec<String> = fs::read_dir(dir)?.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned())).collect::<std::io::Result<_>>()?;
    there.sort();
    for name in there {
        if !plain_name(&name) || mine.files.iter().any(|file| one_file(dir, &file.name, &name)) {
            continue;
        }
        if let Some(print) = on_disk(dir, &name)?.filter(|print| placed(print)) {
            let format = bookfile::format_of(Path::new(&name)).map(|(format, _)| format.to_string()).unwrap_or_default();
            mine.files.push(BookFile { size: size(&name)?, sha256: Some(print), format, name, converted: None });
        }
    }
    Ok(())
}

/// Whether the computer names this file and has it not on its disk, under this name or another.
pub(super) fn missing_there(given: &CardGiven, file: &BookFile) -> bool {
    given.missing.iter().any(|missing| same_name(&missing.name, &file.name) || (missing.sha256.is_some() && missing.sha256 == file.sha256))
}

/// The file of the last time that a file given now is: by its name, else (renamed there) by its bytes.
fn before<'a>(record: &'a Record, file: &FileGiven) -> Option<&'a BookFile> {
    let named = || record.card.files.iter().find(|other| same_name(&other.name, &file.name));
    if record.given.contains(file) {
        return named();
    }
    let same_bytes = || record.card.files.iter().find(|other| file.sha256.is_some() && other.sha256 == file.sha256);
    named().filter(|other| other.sha256 == file.sha256).or_else(same_bytes).or_else(named)
}

/// "A.epub" as "A (3).epub": the first such name that no file here has, nor the computer's.
fn free_name(dir: &Path, name: &str, taken: impl Fn(&str) -> bool) -> String {
    let at = name.to_lowercase().strip_suffix(".kepub.epub").map(str::len).filter(|at| name.is_char_boundary(*at)).or_else(|| name.rfind('.')).unwrap_or(name.len());
    let (stem, extension) = name.split_at(at);
    (2..).map(|n| format!("{stem} ({n}){extension}")).find(|name| !taken(name) && fs::symlink_metadata(dir.join(name)).is_err()).expect("a name not taken")
}

/// Nothing is written by it. `mine` is the card of the book here, `record` what it was given as.
pub(super) fn plan(dir: &Path, mine: &Card, given: &CardGiven, record: &Record) -> AppResult<Plan> {
    let last: Vec<Option<&BookFile>> = given.files.iter().map(|file| before(record, file)).collect();
    let last_print = |n: usize| last[n].and_then(|last| last.sha256.clone());
    let unchanged = |n: usize| {
        let file = &given.files[n];
        record.given.contains(file) || (file.sha256.is_some() && file.sha256 == last_print(n))
    };
    // (a file that is only missing there was not removed)
    let mut gone: Vec<BookFile> = record.card.files.iter().filter(|file| !missing_there(given, file) && last.iter().flatten().all(|last| last.name != file.name)).cloned().collect();
    // (nor was it given to the end, what a cut left; it was all the same)
    let left = record.placing.iter().filter(|(_, name)| *name != COVER_FILE).map(|(print, name)| BookFile { name: name.clone(), sha256: Some(print.clone()), ..Default::default() });
    gone.extend(left.filter(|file| !missing_there(given, file) && given.files.iter().all(|other| !same_name(&other.name, &file.name) && other.sha256 != file.sha256)));
    let by_name = |name: &str| mine.files.iter().position(|file| same_name(&file.name, name));

    // The card alone changed there, and every file has its name here: none is read.
    let as_it_was = |file: &FileGiven| by_name(&file.name).filter(|at| record.given.contains(file) && own_file(dir, &mine.files[*at].name).is_some());
    if gone.is_empty()
        && mine.files.len() == given.files.len()
        && let Some(all) = given.files.iter().map(as_it_was).collect::<Option<Vec<usize>>>()
    {
        return Ok(Plan { does: all.into_iter().enumerate().map(|(n, mine)| (Does::Stays { mine }, last_print(n))).collect(), ..Default::default() });
    }

    // What the disk has of each file here; the print its card remembers, for one the disk has not.
    let disk: Vec<Option<String>> = mine.files.iter().map(|file| on_disk(dir, &file.name)).collect::<AppResult<_>>()?;
    let print = |at: usize| disk[at].as_ref().or(mine.files[at].sha256.as_ref());
    let mut free: Vec<bool> = mine.files.iter().map(|file| plain_name(&file.name)).collect();
    // (a file given the last time under another name than this one's)
    let another =
        |at: usize, this: Option<&BookFile>| record.card.files.iter().any(|file| file.sha256.is_some() && file.sha256.as_ref() == print(at) && this.is_none_or(|this| this.name != file.name));

    // Each file given finds the one here it is: what it is now, then what it was, then what has its name.
    let mut pairs: Vec<Option<usize>> = vec![None; given.files.len()];
    for round in 0..5 {
        for (n, file) in given.files.iter().enumerate().filter(|(n, _)| pairs[*n].is_none()).collect::<Vec<_>>() {
            let was = last_print(n);
            let fits = |at: usize| {
                let has = |said: &Option<String>| said.is_some() && said.as_ref() == print(at);
                let named = same_name(&mine.files[at].name, &file.name);
                let named_then = named || last[n].is_some_and(|last| same_name(&mine.files[at].name, &last.name));
                let placed = print(at).and_then(|print| record.placing.get(print)).is_some_and(|name| same_name(name, &file.name) || last[n].is_some_and(|last| same_name(name, &last.name)));
                match round {
                    0 => named && has(&file.sha256),
                    1 => has(&file.sha256),
                    2 => named_then && (has(&was) || placed),
                    3 => has(&was) || placed,
                    _ => named_then && !another(at, last[n]),
                }
            };
            pairs[n] = (0..mine.files.len()).find(|at| free[*at] && fits(*at));
            if let Some(at) = pairs[n] {
                free[at] = false;
            }
        }
    }

    // (what a cut left: put in its place, and the card not written)
    let known = |print: &String| record.placing.contains_key(print);
    let mut plan = Plan::default();
    let mut coming: Vec<String> = Vec::new();
    for (n, file) in given.files.iter().enumerate() {
        let does = if let Some(at) = pairs[n] {
            let name = &mine.files[at].name;
            match &disk[at] {
                Some(print) if file.sha256.as_ref() == Some(print) => Does::IsHere { name: name.clone(), print: print.clone() },
                Some(print) if unchanged(n) || !(known(print) || last_print(n).as_ref() == Some(print)) => Does::Stays { mine: at },
                _ => {
                    // (the computer's capitals, unless they are those of another file)
                    let theirs = same_name(name, &file.name) && (one_file(dir, name, &file.name) || fs::symlink_metadata(dir.join(&file.name)).is_err());
                    Does::Comes { name: if theirs { file.name.clone() } else { name.clone() }, mine: Some(at) }
                }
            }
        } else if unchanged(n) {
            Does::Removed
        } else {
            // (what is there, and that no card names, was put there by the user, out of the bin perhaps: it
            // is left, and the one that comes has another name)
            let taken = |name: &str| by_name(name).is_some() || coming.iter().any(|other| same_name(other, name));
            let there = if taken(&file.name) { None } else { Some(on_disk(dir, &file.name)?) };
            match there {
                Some(Some(print)) if file.sha256.as_ref() == Some(&print) => Does::IsHere { name: file.name.clone(), print },
                Some(None) => Does::Comes { name: file.name.clone(), mine: None },
                _ => Does::Comes { name: free_name(dir, &file.name, |name| taken(name) || given.files.iter().any(|other| same_name(&other.name, name))), mine: None },
            }
        };
        if let Does::Comes { name, .. } | Does::IsHere { name, .. } = &does {
            coming.push(name.clone());
        }
        plan.does.push((does, last_print(n)));
    }

    // What the computer removed is taken away here by what it was, whatever it is called; by its name
    // alone when it is what a cut left.
    let mut found_gone = vec![false; gone.len()];
    for round in 0..3 {
        for (n, file) in gone.iter().enumerate() {
            let has = |at: usize| file.sha256.is_some() && file.sha256.as_ref() == print(at);
            let named = |at: usize| same_name(&mine.files[at].name, &file.name);
            let left = |at: usize| found_gone[n] || !free[at];
            let found = (0..mine.files.len()).filter(|at| !left(*at)).find(|at| match round {
                0 => named(*at) && has(*at),
                1 => has(*at),
                _ => named(*at) && print(*at).is_some_and(known) && !another(*at, Some(file)),
            });
            if let Some(at) = found {
                (free[at], found_gone[n]) = (false, true);
                plan.leaves.push(at);
            }
        }
    }
    plan.stays = (0..mine.files.len()).filter(|at| pairs.iter().all(|pair| pair != &Some(*at)) && !plan.leaves.contains(at)).collect();
    Ok(plan)
}
