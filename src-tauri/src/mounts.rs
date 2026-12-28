//! The disks a Linux computer has mounted, read from the system's own list
//! (`/proc/self/mountinfo`): where each is, what kind of file system it has, and whether the disk
//! can be unplugged (`/sys`). Two things need it: the e-readers seen as a disk (`device`), which a
//! list of folders under `/media` and `/mnt` would mix with fixed disks and empty folders, and the
//! system's bin (`folder::bin`), which is on the same disk as the book or is not used.
//!
//! The reading is of text and of folders given to it, so its tests run on every system.

use std::fs;
use std::path::{Path, PathBuf};

/// One disk, or a part of one, mounted somewhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    /// Where it is mounted.
    pub at: PathBuf,
    /// The disk's number (`8:17`), by which `/sys/dev/block` knows it.
    pub number: String,
    /// The kind of file system (`ext4`, `vfat`, `cifs`…).
    pub kind: String,
    /// What is mounted (`/dev/sdb1`, `//server/share`).
    pub source: String,
}

/// The mounts this program sees; none when the system does not say.
pub fn all() -> Vec<Mount> {
    fs::read_to_string("/proc/self/mountinfo").map(|text| parse(&text)).unwrap_or_default()
}

/// The lines of `/proc/self/mountinfo` (see proc_pid_mountinfo(5)): number, parent, `major:minor`,
/// the folder of the disk mounted, where, options, fields that may be many, then ` - `, the kind
/// of file system and what is mounted.
pub fn parse(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (place, disk) = line.split_once(" - ")?;
            let place: Vec<&str> = place.split(' ').collect();
            let mut disk = disk.split(' ');
            Some(Mount { at: PathBuf::from(plain(place.get(4)?)), number: place.get(2)?.to_string(), kind: disk.next()?.to_string(), source: plain(disk.next()?) })
        })
        .collect()
}

/// A space, a tab, a line's end and a backslash are written `\040`, `\011`, `\012`, `\134`.
fn plain(field: &str) -> String {
    let mut out = field.to_string();
    for (written, meant) in [("\\040", " "), ("\\011", "\t"), ("\\012", "\n"), ("\\134", "\\")] {
        out = out.replace(written, meant);
    }
    out
}

/// The mount `path` is on: the deepest that holds it, and of two at one place the later, which
/// covers the earlier.
pub fn holding<'a>(mounts: &'a [Mount], path: &Path) -> Option<&'a Mount> {
    mounts.iter().filter(|m| path.starts_with(&m.at)).max_by_key(|m| m.at.components().count())
}

/// The disks that may be an e-reader, each where it can be seen: one is hidden by what is mounted
/// later (the list is in that order) at its place, or over a folder it is in, as a home opened when
/// its owner signs in. Not by `/`, which may be listed after what the starting system mounted.
pub fn may_be_readers(mounts: &[Mount]) -> Vec<&Mount> {
    let hidden = |at: usize| mounts[at + 1..].iter().any(|later| later.at != Path::new("/") && mounts[at].at.starts_with(&later.at));
    let may_be = |m: &Mount| m.source.starts_with("/dev/") && (!m.is_the_systems() || m.is_put_there_by_hand());
    mounts.iter().enumerate().filter(|(at, m)| may_be(m) && !hidden(*at)).map(|(_, m)| m).collect()
}

impl Mount {
    /// A folder of another computer, whatever it is reached with.
    pub fn is_network(&self) -> bool {
        const KINDS: [&str; 12] = ["cifs", "smb3", "smbfs", "nfs", "nfs4", "9p", "afs", "ceph", "davfs", "fuse.sshfs", "fuse.rclone", "fuse.gvfsd-fuse"];
        KINDS.contains(&self.kind.as_str())
    }

    /// Where the system itself keeps its files and the users' own: not an e-reader, even when the
    /// system runs from a disk that can be unplugged, but for `is_put_there_by_hand`.
    pub fn is_the_systems(&self) -> bool {
        const PLACES: [&str; 17] = ["/boot", "/dev", "/efi", "/etc", "/home", "/nix", "/opt", "/proc", "/root", "/run", "/snap", "/srv", "/sys", "/sysroot", "/tmp", "/usr", "/var"];
        self.at == Path::new("/") || (PLACES.iter().any(|place| self.at.starts_with(place)) && !self.at.starts_with("/run/media"))
    }

    /// A disk somebody mounted among the users' files or the services', `/home/ana/reader`: told
    /// from the system's own disks there by its format. E-readers seen as a disk are FAT (or exFAT),
    /// which knows no owner of a file, so that no home nor system can be kept on it. The FAT disk a
    /// computer starts from is not mounted in these places by any system known here; somebody who
    /// does it by hand sees it as any FAT disk. (Under `/var`: where the systems
    /// that cannot be written to, Fedora Silverblue's kind, really have `/home`, `/mnt`, `/srv`…)
    fn is_put_there_by_hand(&self) -> bool {
        const PLACES: [&str; 10] = ["/home", "/opt", "/root", "/srv", "/tmp", "/var/home", "/var/mnt", "/var/opt", "/var/roothome", "/var/srv"];
        ["vfat", "msdos", "exfat"].contains(&self.kind.as_str()) && PLACES.iter().any(|place| self.at.starts_with(place))
    }

    /// Whether the disk can be unplugged: on a USB port, said removable by its driver, or a memory
    /// card. `sys` is `/sys`.
    pub fn unplugs(&self, sys: &Path) -> bool {
        fs::canonicalize(sys.join("dev").join("block").join(&self.number)).is_ok_and(|disk| unplugs(&disk, 0))
    }
}

fn unplugs(disk: &Path, depth: usize) -> bool {
    // `…/usb2/2-1/…/block/sdb/sdb1`
    if disk.components().any(|c| c.as_os_str().to_str().and_then(|name| name.strip_prefix("usb")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))) {
        return true;
    }
    let says = |file: PathBuf, word: &str| fs::read_to_string(file).is_ok_and(|text| text.trim() == word);
    // a part of a disk is a folder of the disk's
    let whole = if disk.join("partition").is_file() { disk.parent().unwrap_or(disk) } else { disk };
    if says(whole.join("removable"), "1") || says(whole.join("device").join("type"), "SD") {
        return true;
    }
    // a disk made of others (one that is encrypted): what it is made of
    depth < 4 && fs::read_dir(disk.join("slaves")).into_iter().flatten().flatten().any(|part| fs::canonicalize(part.path()).is_ok_and(|part| unplugs(&part, depth + 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
24 22 0:22 / /proc rw,nosuid shared:12 - proc proc rw
30 22 259:1 / /boot/efi rw shared:30 - vfat /dev/nvme0n1p1 rw
41 22 259:3 / /home rw shared:33 - ext4 /dev/nvme0n1p3 rw
90 22 8:1 / /mnt/data rw,relatime shared:60 - ext4 /dev/sda1 rw
91 22 8:17 / /media/ana/KOBOeReader rw,nosuid shared:61 - vfat /dev/sdb1 rw,utf8
92 22 8:33 / /run/media/ana/MY\\040READER rw - vfat /dev/sdc1 rw
93 22 0:60 / /mnt/nas rw - cifs //nas/books rw
94 41 0:61 / /home/ana/remote rw - fuse.sshfs ana@host:/ rw
a line that is not one
";

    #[test]
    fn reads_the_systems_list() {
        let mounts = parse(LIST);
        assert_eq!(mounts.len(), 9);
        assert_eq!(mounts[5], Mount { at: "/media/ana/KOBOeReader".into(), number: "8:17".into(), kind: "vfat".into(), source: "/dev/sdb1".into() });
        assert_eq!(mounts[6].at, Path::new("/run/media/ana/MY READER"));
        let on = |path: &str| holding(&mounts, Path::new(path)).map(|m| m.at.to_string_lossy().into_owned());
        assert_eq!(on("/home/ana/Books/Le Guin").as_deref(), Some("/home"));
        assert_eq!(on("/mnt/data/Books").as_deref(), Some("/mnt/data"));
        assert_eq!(on("/mnt/database").as_deref(), Some("/"));
        assert_eq!(mounts.iter().filter(|m| m.is_network()).map(|m| m.source.as_str()).collect::<Vec<_>>(), ["//nas/books", "ana@host:/"]);
        // what may be a reader: neither the system's own places nor another computer's folder
        assert_eq!(readers(LIST), ["/mnt/data", "/media/ana/KOBOeReader", "/run/media/ana/MY READER"]);
        // two mounts at one place: the later covers the earlier
        let twice = parse("1 0 8:1 / /mnt/a rw - ext4 /dev/sda1 rw\n2 0 8:2 / /mnt/a rw - ext4 /dev/sda2 rw\n");
        assert_eq!(holding(&twice, Path::new("/mnt/a/x")).unwrap().number, "8:2");
    }

    fn readers(list: &str) -> Vec<String> {
        may_be_readers(&parse(list)).iter().map(|m| m.at.to_string_lossy().into_owned()).collect()
    }

    /// An e-reader mounted by hand where the users' own files are may be one all the same: it is
    /// formatted as no system's disk is. Neither a disk of the system's there, nor the FAT disk a
    /// computer starts from, whichever place it is mounted at.
    #[test]
    fn a_reader_mounted_by_hand_among_the_users_files_may_be_one() {
        let line = |at: &str, kind: &str, source: &str| format!("90 22 8:17 / {at} rw - {kind} {source} rw\n");
        let by_hand = ["/home/ana/reader", "/home/reader", "/srv/reader", "/opt/reader", "/root/reader", "/tmp/reader", "/var/home/ana/reader", "/var/mnt/reader"];
        let list: String = by_hand.iter().map(|at| line(at, "vfat", "/dev/sdb1")).collect();
        assert_eq!(readers(&list), by_hand);
        assert_eq!(readers(&line("/home/ana/reader", "exfat", "/dev/sdb1")), ["/home/ana/reader"]);
        let system: String = [
            ("/home", "ext4", "/dev/sdb3"),
            ("/home/ana", "ext4", "/dev/mapper/home-ana"),
            ("/home/ana/.cache", "btrfs", "/dev/sdb3"),
            ("/srv", "xfs", "/dev/sdb4"),
            ("/boot", "vfat", "/dev/sdb1"),
            ("/boot/efi", "vfat", "/dev/sdb1"),
            ("/efi", "vfat", "/dev/sdb1"),
            ("/run/archiso/bootmnt", "vfat", "/dev/sdb1"),
            ("/var/lib/snapd/seed", "vfat", "/dev/sdb1"),
            ("/homes", "vfat", "//nas/homes"),
        ]
        .iter()
        .map(|(at, kind, source)| line(at, kind, source))
        .collect();
        assert_eq!(readers(&system), Vec::<String>::new());
        // hidden by a home mounted later over the folder it is in; seen when the home came first
        let (reader, home) = (line("/home/ana/reader", "vfat", "/dev/sdb1"), line("/home/ana", "ext4", "/dev/mapper/home-ana"));
        assert_eq!(readers(&format!("{reader}{home}")), Vec::<String>::new());
        assert_eq!(readers(&format!("{home}{reader}")), ["/home/ana/reader"]);
        // (the system's own root may come after what was mounted before it, and hides nothing)
        assert_eq!(readers(&(line("/mnt/reader", "vfat", "/dev/sdb1") + &line("/", "ext4", "/dev/sda2"))), ["/mnt/reader"]);
        // covered by another disk mounted over it
        assert_eq!(readers(&(line("/srv/reader", "vfat", "/dev/sdb1") + &line("/srv/reader", "ext4", "/dev/sdc1"))), Vec::<String>::new());
    }

    /// The system's description of its disks, made as Linux lays it out.
    #[cfg(unix)]
    #[test]
    fn tells_the_disks_that_can_be_unplugged() {
        use std::os::unix::fs::symlink;
        let sys = std::env::temp_dir().join(format!("armarius-sys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&sys);
        fs::create_dir_all(sys.join("dev/block")).unwrap();
        let disk = |number: &str, at: &str, files: &[(&str, &str)]| {
            let at = sys.join("devices").join(at);
            fs::create_dir_all(&at).unwrap();
            for (name, text) in files {
                fs::create_dir_all(at.join(name).parent().unwrap()).unwrap();
                fs::write(at.join(name), text).unwrap();
            }
            symlink(&at, sys.join("dev/block").join(number)).unwrap();
            at
        };
        disk("8:0", "pci0/ata1/block/sda", &[("removable", "0\n")]);
        disk("8:1", "pci0/ata1/block/sda/sda1", &[("partition", "1\n")]);
        disk("8:17", "pci0/usb2/2-1/block/sdb/sdb1", &[("partition", "1\n")]);
        disk("11:0", "pci0/ata2/block/sr0", &[("removable", "1\n")]);
        disk("179:0", "pci0/mmc0/block/mmcblk0", &[("removable", "0\n"), ("device/type", "SD\n")]);
        disk("179:1", "pci0/mmc0/block/mmcblk0/mmcblk0p1", &[("partition", "1\n")]);
        disk("179:8", "pci0/mmc1/block/mmcblk1", &[("removable", "0\n"), ("device/type", "MMC\n")]);
        // an encrypted disk over the USB one, and one over the fixed one
        for (number, name, under) in [("253:0", "dm-0", "8:17"), ("253:1", "dm-1", "8:1")] {
            let at = disk(number, &format!("virtual/block/{name}"), &[("removable", "0\n")]);
            fs::create_dir_all(at.join("slaves")).unwrap();
            symlink(fs::canonicalize(sys.join("dev/block").join(under)).unwrap(), at.join("slaves/under")).unwrap();
        }
        let unplugs = |number: &str| Mount { at: "/mnt/x".into(), number: number.into(), kind: "vfat".into(), source: "/dev/x".into() }.unplugs(&sys);
        let seen: Vec<(&str, bool)> = ["8:0", "8:1", "8:17", "11:0", "179:1", "179:8", "253:0", "253:1", "9:9"].map(|n| (n, unplugs(n))).to_vec();
        assert_eq!(seen, [("8:0", false), ("8:1", false), ("8:17", true), ("11:0", true), ("179:1", true), ("179:8", false), ("253:0", true), ("253:1", false), ("9:9", false)]);
        let _ = fs::remove_dir_all(&sys);
    }
}
