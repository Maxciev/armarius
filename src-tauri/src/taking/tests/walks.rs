//! Gestures at random, on both sides of a book and in any order, for what nobody thought to try.

use super::*;
use crate::folder::bin;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// One walk: gestures at random on both sides of one book, and the book taken now and then, the
/// program ended at one of its steps one time in three. The takings made to the end, and the cuts.
fn one_seed(seed: u64) -> Result<(usize, usize), String> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let two = two(&format!("walk-{seed}"));
    fs::remove_dir_all(two.library.join("Author 0")).unwrap();
    two.read_again(&two.computer);
    two.take_from(&two.address, None).unwrap();
    let library = two.phone.join(LIBRARY_DIR);
    let mut unique = 1000usize + (seed as usize % 7) * 20;
    let mut said: Vec<String> = Vec::new();
    let mut own: Vec<Vec<u8>> = Vec::new(); // named by the card, this device's
    let mut saved: Vec<Vec<u8>> = Vec::new(); // to be somewhere here, bin included
    let mut own_cover: Option<Vec<u8>> = None;
    let mut no_cover: Option<Vec<u8>> = None; // deleted here while the computer had this one
    let mut title: Option<String> = None;
    let mut titles = 0usize;
    let mut lost: Vec<(String, PathBuf)> = Vec::new();
    let mut earlier: Vec<Vec<u8>> = Vec::new(); // what the computer gave
    let (mut phone_touched, mut cuts, mut takes) = (false, 0, 0);
    let cover = |data: &Path| fs::read(two.at(data, 1).join(COVER_FILE)).ok();
    for _ in 0..22 {
        unique += 1;
        let quiet = seed.is_multiple_of(5); // one in five: the phone is never touched
        let phone = !quiet && rng.below(2) == 0;
        let data = if phone { &two.phone } else { &two.computer };
        let dir = two.at(data, 1);
        let card = Card::read(&dir).unwrap();
        let there: Vec<BookFile> = card.files.iter().filter(|f| dir.join(&f.name).is_file()).cloned().collect();
        let new = bytes(unique % 251, 1000 + unique);
        let side = if phone { "phone" } else { "computer" };
        let book = index::ids_by_uuid(data).unwrap()[&id(1)];
        let record = record_of(&two.phone, &id(1)).unwrap().unwrap();
        let theirs_now: Vec<String> = record.card.files.iter().filter_map(|f| f.sha256.clone()).chain(record.placing.keys().cloned()).collect();
        let theirs_cover: Vec<String> = record.cover.iter().cloned().chain(record.placing.keys().cloned()).collect();
        phone_touched |= phone;
        let drop_old = |name: &str, own: &mut Vec<Vec<u8>>, saved: &mut Vec<Vec<u8>>| {
            let old = fs::read(dir.join(name)).unwrap();
            own.retain(|b| *b != old);
            // (unless it is there under another name too)
            if names_in(&dir).iter().filter(|other| fs::read(dir.join(other)).is_ok_and(|b| b == old)).count() < 2 {
                saved.retain(|b| *b != old);
            }
        };
        match (phone, rng.below(11)) {
            (_, 0) => {
                titles += 1;
                let t = if rng.below(3) == 0 { "Same".to_string() } else { format!("T{titles}") };
                if card.title != t {
                    said.push(format!("{side} retitle {t}"));
                    if t == "Same" {
                        title = None
                    } else if phone {
                        title = Some(t.clone())
                    }
                    retitle(&two, data, 1, &t);
                }
            }
            (_, 1) if !there.is_empty() => {
                let f = there[rng.below(there.len())].clone();
                said.push(format!("{side} change {}", f.name));
                if phone {
                    drop_old(&f.name, &mut own, &mut saved);
                    own.push(new.clone());
                }
                let n = file(&dir, &f.name, &f.format, &new);
                two.change(data, 1, |card| card.files.iter_mut().filter(|x| x.name == n.name).for_each(|x| *x = n.clone()));
            }
            (_, 2) => {
                let stem = card.title.clone();
                let name = (1..)
                    .map(|n| if n == 1 { format!("{stem} - Author 1.epub") } else { format!("{stem} - Author 1 ({n}).epub") })
                    .find(|n| !dir.join(n).exists() && card.files.iter().all(|f| f.name != *n))
                    .unwrap();
                said.push(format!("{side} add {name}"));
                if phone {
                    own.push(new.clone());
                }
                let n = file(&dir, &name, "EPUB", &new);
                two.change(data, 1, |card| card.files.push(n.clone()));
            }
            (_, 3) if !there.is_empty() => {
                let f = there[rng.below(there.len())].clone();
                said.push(format!("{side} remove {}", f.name));
                if phone {
                    drop_old(&f.name, &mut own, &mut saved);
                }
                remove_file_of(&two, data, 1, &f.name);
            }
            (_, 4) => {
                said.push(format!("{side} rating"));
                two.change(data, 1, |card| card.rating = Some(unique as f64 / 1000.0));
            }
            (_, 5) => {
                said.push(format!("{side} cover {unique}"));
                let own_file = two.root.join("pick.jpg");
                fs::write(&own_file, picture((unique % 251) as u8)).unwrap();
                std::thread::sleep(Duration::from_millis(5));
                let lib = if phone { &library } else { &two.library };
                edit::set_cover(lib, data, book, &own_file, 1_795_000_100).unwrap();
                if phone {
                    // (two pictures of one plain colour, or nearly, are the same bytes)
                    (own_cover, no_cover) = (cover(data).filter(|now| !theirs_cover.contains(&print_of_bytes(now))), None);
                }
            }
            (true, 6) => {
                let spares = edit::spares(&library, data, book).unwrap();
                if !spares.is_empty() {
                    let spare = spares[rng.below(spares.len())].name.clone();
                    edit::use_spare(&library, data, book, &spare, 1_795_000_200).unwrap();
                    let now = cover(data).unwrap();
                    let theirs = theirs_cover.contains(&print_of_bytes(&now));
                    said.push(format!("phone cover from the reserve {spare} (the computer's: {theirs})"));
                    (own_cover, no_cover) = ((!theirs).then_some(now), None);
                }
            }
            (true, 7) if dir.join(COVER_FILE).is_file() => {
                said.push("phone delete cover".into());
                let had = cover(data).unwrap();
                let refused = |_: &Path| Err("no bin here".to_string());
                edit::delete_cover_noted(&library, data, book, None, 1_795_000_100, &refused, &mut Vec::new()).unwrap();
                own_cover = None;
                no_cover = cover(&two.computer).filter(|_| record.cover.is_some() && record.placing.is_empty()).filter(|c| record.cover.as_ref() == Some(&print_of_bytes(c)));
                let _ = had;
            }
            (true, 8) => {
                let here = format!("{}/", index::by_card_id(data, &id(1)).unwrap().unwrap().folder);
                let binned: Vec<_> = bin::list(&library).unwrap().into_iter().filter(|b| b.from.starts_with(&here) && !b.from.ends_with(".jpg") && !library.join(&b.from).exists()).collect();
                if !binned.is_empty() {
                    let b = &binned[rng.below(binned.len())];
                    said.push(format!("phone puts back {}", b.from));
                    bin::put_back(&library, data, &b.entry).unwrap();
                    saved.push(fs::read(library.join(&b.from)).unwrap());
                }
            }
            (true, 9) if !there.is_empty() && !earlier.is_empty() => {
                let old = earlier[rng.below(earlier.len())].clone();
                let print = print_of_bytes(&old);
                if !theirs_now.contains(&print) && lost.iter().all(|(_, p)| fs::read(p).unwrap() != old) && card.files.iter().all(|f| f.sha256.as_ref() != Some(&print)) && !own.contains(&old) {
                    let f = there[rng.below(there.len())].clone();
                    said.push(format!("phone puts an earlier one as {}", f.name));
                    drop_old(&f.name, &mut own, &mut saved);
                    saved.push(old.clone());
                    let n = file(&dir, &f.name, &f.format, &old);
                    two.change(data, 1, |card| card.files.iter_mut().filter(|x| x.name == n.name).for_each(|x| *x = n.clone()));
                }
            }
            (true, 10) => {
                if edit::undo(&library, data, book).is_ok() {
                    said.push("phone undo".into());
                    (title, own_cover, no_cover) = (None, None, None);
                }
            }
            (false, 6) if !there.is_empty() => {
                let f = there[rng.below(there.len())].clone();
                said.push(format!("computer loses {}", f.name));
                let to = two.root.join(format!("lost{unique}"));
                fs::rename(dir.join(&f.name), &to).unwrap();
                lost.push((f.name.clone(), to));
            }
            (false, 7) if !lost.is_empty() => {
                let (name, from) = lost.remove(rng.below(lost.len()));
                if !dir.join(&name).exists() && card.files.iter().any(|f| f.name == name) {
                    said.push(format!("computer finds {name}"));
                    fs::rename(from, dir.join(&name)).unwrap();
                }
            }
            (false, 8) if dir.join(COVER_FILE).is_file() => {
                said.push("computer has no cover any more".into());
                std::thread::sleep(Duration::from_millis(5));
                fs::remove_file(dir.join(COVER_FILE)).unwrap();
                if card.cover.is_some() {
                    two.change(data, 1, |card| card.cover = None);
                }
                two.read_again(data);
            }
            (false, 9) if !there.is_empty() && !earlier.is_empty() => {
                let old = earlier[rng.below(earlier.len())].clone();
                let print = print_of_bytes(&old);
                if card.files.iter().all(|f| f.sha256.as_ref() != Some(&print)) && !saved.contains(&old) && !own.contains(&old) {
                    let f = there[rng.below(there.len())].clone();
                    said.push(format!("computer puts an earlier one as {}", f.name));
                    let n = file(&dir, &f.name, &f.format, &old);
                    two.change(data, 1, |card| card.files.iter_mut().filter(|x| x.name == n.name).for_each(|x| *x = n.clone()));
                }
            }
            // (as "replace" does for a file whose bytes are lost: the same name, and no bin has the old one)
            (false, 10) => {
                if let Some(f) = card.files.iter().find(|f| !dir.join(&f.name).is_file()) {
                    said.push(format!("computer replaces {}, which it lost", f.name));
                    let n = file(&dir, &f.name, &f.format, &new);
                    two.change(data, 1, |card| card.files.iter_mut().filter(|x| x.name == n.name).for_each(|x| *x = n.clone()));
                }
            }
            _ => {}
        }
        if rng.below(2) != 0 {
            continue;
        }
        let at = if rng.below(3) == 0 { 1 + rng.below(8) } else { 0 };
        let there = two.at(&two.computer, 1);
        let theirs: Vec<Vec<u8>> = Card::read(&there).unwrap().files.iter().filter_map(|f| fs::read(there.join(&f.name)).ok()).collect();
        earlier.extend(theirs.iter().cloned());
        // every file of the book that is here, whoever it came from
        let dir = two.here(1);
        let were_here: Vec<Vec<u8>> = names_in(&dir).iter().filter(|n| n.contains('.') && *n != "book.json" && *n != COVER_FILE).map(|n| fs::read(dir.join(n)).unwrap()).collect();
        // (once the computer has the very same picture, it is the computer's)
        let same_there = own_cover.is_some() && cover(&two.computer) == own_cover;
        CUT.with(|cut| cut.set(at));
        let report = two.take_from(&two.address, None).unwrap();
        CUT.with(|cut| cut.set(0));
        let was_cut = report.stopped.as_ref().is_some_and(|s| s.detail == "CUT");
        said.push(if was_cut { format!("TAKE cut at {at}") } else { "TAKE".into() });
        two.read_again(&two.phone);
        let here = two.here(1);
        let card = Card::read(&here).unwrap();
        let mut wrong: Vec<String> = Vec::new();
        if !report.failed.is_empty() || (report.stopped.is_some() && !was_cut) {
            wrong.push(format!("report {report:?}"));
        }
        let on_disk: Vec<Vec<u8>> = folder_bytes(&library).into_values().collect();
        let named: Vec<Vec<u8>> = card.files.iter().filter_map(|f| fs::read(here.join(&f.name)).ok()).collect();
        if own.iter().any(|b| !named.contains(b)) {
            wrong.push("a file of this device is gone from the card or the disk".into());
        }
        if saved.iter().any(|b| !on_disk.contains(b)) {
            wrong.push("a file saved here is nowhere".into());
        }
        if were_here.iter().any(|b| !on_disk.contains(b)) {
            wrong.push("a file that was here is nowhere, bin included".into());
        }
        if own_cover.as_ref().is_some_and(|own| fs::read(here.join(COVER_FILE)).ok().as_ref() != Some(own)) {
            wrong.push("the cover chosen here is another".into());
        }
        if same_there {
            own_cover = None;
        }
        if title.as_ref().is_some_and(|t| *t != card.title) {
            wrong.push(format!("title {title:?} is {}", card.title));
        }
        if let Some(c) = &no_cover {
            if cover(&two.computer).as_ref() == Some(c) {
                if here.join(COVER_FILE).exists() {
                    wrong.push("the cover deleted here is back".into());
                }
            } else {
                no_cover = None;
            }
        }
        if was_cut {
            cuts += 1;
        } else {
            takes += 1;
            let absent: Vec<_> = card.files.iter().filter(|f| !here.join(&f.name).is_file()).map(|f| f.name.clone()).collect();
            if !absent.is_empty() {
                wrong.push(format!("named and absent {absent:?}"));
            }
            if card.files.iter().any(|f| fs::read(here.join(&f.name)).is_ok_and(|b| f.sha256.as_ref() != Some(&print_of_bytes(&b)))) {
                wrong.push("a print that is not the file's".into());
            }
            let unnamed: Vec<_> = names_in(&here)
                .into_iter()
                .filter(|n| n.contains('.') && n != "book.json" && n != COVER_FILE && card.files.iter().all(|f| f.name != *n) && !saved.contains(&fs::read(here.join(n)).unwrap()))
                .collect();
            if !unnamed.is_empty() {
                wrong.push(format!("left and unnamed {unnamed:?}"));
            }
            if record_of(&two.phone, &id(1)).unwrap().is_some_and(|r| !r.placing.is_empty() || r.next.is_some()) {
                wrong.push("placing left".into());
            }
            if !phone_touched {
                if theirs.iter().any(|b| !named.contains(b)) {
                    wrong.push("not brought".into());
                }
                let missing = Card::read(&there).unwrap().files.len() - theirs.len();
                // (one lost there may keep two here: the one of its name, and the one of its bytes)
                if named.len() > theirs.len() + 2 * missing {
                    wrong.push(format!("{} files here, {} there and {missing} missing", named.len(), theirs.len()));
                }
                let computer = Card::read(&there).unwrap();
                if (&card.title, card.rating) != (&computer.title, computer.rating) {
                    wrong.push(format!("untouched, and its card differs: {} {:?} for {} {:?}", card.title, card.rating, computer.title, computer.rating));
                }
                if cover(&two.computer) != cover(&two.phone) {
                    wrong.push("untouched, and its cover differs".into());
                }
            }
        }
        if !wrong.is_empty() {
            return Err(format!("seed {seed}: {wrong:?}\n  {said:?}\n  here {:?}\n  there {:?}", names_in(&here), names_in(&there)));
        }
    }
    Ok((takes, cuts))
}

/// Whatever is done on either side, and wherever the program ends: no file, cover or title of this
/// device is lost or written over, no file that was here is out of the bin too, no file is left without
/// a name, and a book not touched here is what the computer has. (`MANY=300 FROM=1` for more of them; they are the same each time.)
#[test]
fn gestures_at_random_and_cuts_lose_nothing() {
    let from: u64 = std::env::var("FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let many: u64 = std::env::var("MANY").ok().and_then(|s| s.parse().ok()).unwrap_or(16);
    let next = std::sync::atomic::AtomicU64::new(from);
    let (done, faults) = (Mutex::new((0usize, 0usize, 0usize)), Mutex::new(0usize));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::SeqCst);
                    if seed >= from + many {
                        return;
                    }
                    match std::panic::catch_unwind(|| one_seed(seed)) {
                        Ok(Ok((takes, cuts))) => {
                            let mut done = done.lock().unwrap();
                            *done = (done.0 + 1, done.1 + takes, done.2 + cuts);
                        }
                        Ok(Err(why)) => {
                            eprintln!("FAULT {why}");
                            *faults.lock().unwrap() += 1;
                        }
                        Err(_) => {
                            eprintln!("PANIC seed {seed}");
                            *faults.lock().unwrap() += 1;
                        }
                    }
                }
            });
        }
    });
    let (done, faults) = (done.into_inner().unwrap(), faults.into_inner().unwrap());
    eprintln!("{done:?}: walks without a fault, takings, cuts");
    assert!(faults == 0 && done.1 > done.0 && done.2 > 0, "{faults} walks went wrong");
}
