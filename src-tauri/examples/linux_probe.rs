//! Temporary: what the system's bin does here with a book's folder, taken and put back.
use armarius_lib::folder::{bin, undo};
fn main() {
    for base in std::env::args().skip(1) {
        let dir = std::path::PathBuf::from(&base).join("armarius-probe").join("A book");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.epub"), b"x").unwrap();
        println!("{base}: has_system_bin {}", bin::has_system_bin(&dir));
        println!("{base}: taken {:?}, still there: {}", bin::system(&dir), dir.exists());
        println!("{base}: put back {:?}, there: {}", undo::from_system_bin(&dir), dir.join("a.epub").exists());
    }
}
