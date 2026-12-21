//! Temporary (session 70): what Linux does with the watching, the bin, the disks and the names.
use armarius_lib::device;
use armarius_lib::folder::{bin, undo, watch};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static TURNS: AtomicUsize = AtomicUsize::new(0);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "watch" => {
            let (library, data) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
            std::fs::create_dir_all(&data).unwrap();
            let timing = watch::Timing {
                quiet: Duration::from_millis(300),
                longest: Duration::from_secs(3),
                held: || {
                    TURNS.fetch_add(1, Ordering::SeqCst);
                    false
                },
                ..Default::default()
            };
            let started = Instant::now();
            let watching = watch::watch(&library, &data, timing, |told| println!("  told {}", format!("{told:?}").chars().take(300).collect::<String>()));
            println!("watch: {:?}, in {:.3} s", watching.as_ref().map(|_| ()).map_err(|e| e.to_string()), started.elapsed().as_secs_f64());
            if watching.is_err() {
                return;
            }
            let turns = |what: &str| {
                let before = TURNS.load(Ordering::SeqCst);
                std::thread::sleep(Duration::from_secs(6));
                println!("{what}: {} turns of the watcher in 6 s", TURNS.load(Ordering::SeqCst) - before);
            };
            turns("nothing done, just after the start");
            turns("nothing done");
            let cover = find(&library, "cover.jpg").or_else(|| find(&library, "book.json")).unwrap();
            println!("reading {}", cover.display());
            std::fs::read(&cover).unwrap();
            turns("one file read, just after");
            turns("one file read, later");
        }
        "bin" => {
            for base in &args[1..] {
                let dir = Path::new(base).join("Author").join("A book");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("a.epub"), b"x").unwrap();
                println!("{base}: taken {:?}, still there: {}", bin::system(&dir), dir.exists());
                println!("{base}: put back {:?}, file there: {}, folder there: {}", undo::from_system_bin(&dir), dir.join("a.epub").exists(), dir.exists());
            }
        }
        "readers" => {
            let data = std::env::temp_dir().join("s70-readers");
            std::fs::create_dir_all(&data).unwrap();
            println!("readers:");
            for d in device::detect(&data) {
                println!("  {} « {} » {} {} {} free {:?}", d.transport, d.name, d.root, d.profile, d.recognised, d.free_bytes);
            }
            println!("others: {:?}", device::others(&data).iter().map(|d| (&d.name, &d.root)).collect::<Vec<_>>());
            println!("stuck: {:?}", device::stuck());
            println!("refused: {:?}", device::mtp::refused());
        }
        "eject" => println!("eject {}: {:?}", args[1], device::eject::eject(Path::new(&args[1]))),
        other => panic!("{other}?"),
    }
}

fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n == name) && path.components().count() > 4 {
            return Some(path);
        }
    }
    None
}
