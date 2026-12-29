//! The people of a library, as the window asks for them (docs/EVERYWHERE.md, "The contract"): who
//! they are, who is at the window of this computer, and whose an e-reader is (`folder/people.rs`).

use crate::device::shelf;
use crate::error::AppResult;
use crate::folder::index::Changed;
use crate::folder::people::{self, Change, FIRST, Person};
use crate::settings::{self, PublicSettings};
use crate::{data_dir, in_turn, library_folder, now_secs};
use std::path::Path;
use tauri::{AppHandle, Emitter};

/// Every line the window shows may be another's now: it asks for the library again.
fn all_changed(app: &AppHandle) {
    let _ = app.emit("library-changed", Changed { whole: true, ..Default::default() });
}

/// The people of the library, its first before the others.
#[tauri::command]
pub async fn people(app: AppHandle) -> AppResult<Vec<Person>> {
    in_turn(data_dir(&app), |data| people::list(&library_folder(data)?)).await
}

/// Adds a person; one removed who had this name comes back.
#[tauri::command]
pub async fn person_add(app: AppHandle, name: String) -> AppResult<Vec<Person>> {
    in_turn(data_dir(&app), move |data| people::add(&library_folder(data)?, &name, now_secs())).await
}

/// Gives a person another name, or a colour. Their e-readers stay theirs, and have the new name.
#[tauri::command]
pub async fn person_change(app: AppHandle, id: String, change: Change) -> AppResult<Vec<Person>> {
    in_turn(data_dir(&app), move |data| changed(&library_folder(data)?, &id, &change, now_secs())).await
}

fn changed(library: &Path, id: &str, change: &Change, now: i64) -> AppResult<Vec<Person>> {
    let readers = if change.name.is_some() { shelf::of_person(library, id)? } else { Vec::new() };
    let theirs = || readers.iter().try_for_each(|key| shelf::set_person(library, key, Some(id)));
    // (before: one that was theirs by the name alone would be the first person's after)
    theirs()?;
    let people = people::change(library, id, change, now)?;
    theirs()?;
    Ok(people)
}

/// Removes a person: their marks stay in their folder. At the window, the library's first takes
/// their place.
#[tauri::command]
pub async fn person_remove(app: AppHandle, id: String) -> AppResult<Vec<Person>> {
    let (left, was_there) = in_turn(data_dir(&app), move |data| removed(&library_folder(data)?, data, &id, now_secs())).await?;
    if was_there {
        all_changed(&app);
    }
    Ok(left)
}

/// The people left, and whether the one removed was at the window.
fn removed(library: &Path, data: &Path, id: &str, now: i64) -> AppResult<(Vec<Person>, bool)> {
    let left = people::remove(library, id, now)?;
    let was_there = settings::person(data)?.as_deref() == Some(id);
    if was_there {
        choose(library, data, None)?;
    }
    Ok((left, was_there))
}

/// Says who is at the window of this computer (null: the library's first): every question is then
/// answered for them.
#[tauri::command]
pub async fn set_person(app: AppHandle, id: Option<String>) -> AppResult<PublicSettings> {
    let settings = in_turn(data_dir(&app), move |data| choose(&library_folder(data)?, data, id.as_deref())).await?;
    all_changed(&app);
    Ok(settings)
}

/// Saves who is at the window, and shows their marks. When those cannot be shown, who was there
/// stays.
fn choose(library: &Path, data: &Path, id: Option<&str>) -> AppResult<PublicSettings> {
    let person = id.filter(|id| *id != FIRST);
    people::name_of(library, person)?;
    let mut current = settings::load(data);
    let before = std::mem::replace(&mut current.person, person.map(str::to_string));
    settings::save(data, &current)?;
    if let Err(error) = people::follow(library, data) {
        current.person = before;
        settings::save(data, &current)?;
        return Err(error);
    }
    Ok(settings::public(&current))
}

/// Says whose an e-reader is, among the people of the library; null leaves it to the first name it
/// was given (`reader_set_owner`).
#[tauri::command]
pub async fn reader_set_person(app: AppHandle, key: String, person: Option<String>) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| shelf::set_person(&library_folder(data)?, &key, person.as_deref())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::{ensure_marker, index};
    use std::fs;

    #[test]
    fn who_is_at_the_window_is_kept_or_stays_who_it_was() {
        let tmp = std::env::temp_dir().join(format!("armarius-choose-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let zoe = people::add(&library, "Zoé", 0).unwrap()[1].id.clone();
        let lea = people::add(&library, "Léa", 0).unwrap()[2].id.clone();
        let there = || people::at_window(&library, &data).unwrap();
        assert_eq!(choose(&library, &data, Some(&zoe)).unwrap().person.as_deref(), Some(zoe.as_str()));
        assert_eq!(there().as_deref(), Some(zoe.as_str()));
        assert_eq!(choose(&library, &data, Some("nobody")).unwrap_err().code, "personMissing");
        // an e-reader hers by the first name alone stays hers, and has her new name
        let readers = library.join(".armarius/readers");
        fs::create_dir_all(&readers).unwrap();
        for (key, owner) in [("kobo-1", "zoe"), ("kobo-2", "Léa"), ("kobo-3", "")] {
            fs::write(readers.join(format!("{key}.json")), format!(r#"{{"key":"{key}","name":"Kobo","owner":"{owner}"}}"#)).unwrap();
        }
        let whose = || ["kobo-1", "kobo-2", "kobo-3"].map(|key| shelf::owner(&library, key));
        let (hers, leas) = (people::Whose::Other(zoe.clone()), people::Whose::Other(lea.clone()));
        assert_eq!(whose(), [hers.clone(), leas.clone(), people::Whose::First]);
        changed(&library, &zoe, &Change { name: Some("Zélie".into()), ..Default::default() }, 0).unwrap();
        assert_eq!(whose(), [hers.clone(), leas, people::Whose::First]);
        assert_eq!(shelf::remembered(&library, "kobo-1").unwrap().owner.as_deref(), Some("Zélie"));
        // (an earlier Armarius, which does not know `person`, writes the record again)
        fs::write(readers.join("kobo-1.json"), r#"{"key":"kobo-1","name":"Kobo","owner":"Zélie"}"#).unwrap();
        assert_eq!(shelf::owner(&library, "kobo-1"), hers);
        // marks that cannot be read: who was there stays
        let marks = library.join(".armarius/people").join(&lea);
        fs::create_dir_all(&marks).unwrap();
        fs::write(marks.join("marks.json"), "{").unwrap();
        assert_eq!(choose(&library, &data, Some(&lea)).unwrap_err().code, "peopleUnreadable");
        assert_eq!(there().as_deref(), Some(zoe.as_str()));
        // the first is nobody's name to give
        assert_eq!(choose(&library, &data, Some(FIRST)).unwrap().person, None);
        assert_eq!(there(), None);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
