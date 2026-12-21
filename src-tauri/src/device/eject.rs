//! Ejecting a reader, as the system's own "eject" does: what was written is flushed to the disk,
//! and the reader can be unplugged (most readers then go back to their home screen).

use crate::error::{AppError, AppResult};
use std::path::Path;

/// Whether there is no disk to eject at `root`: a run, a test or a trial gave a folder as the
/// reader (`ARMARIUS_DEVICE_DIR`, see `device::pretended`). Ejecting it would ask the system to eject
/// the disk the folder is on (on Windows, its drive's letter), which is the computer's own.
fn a_folder(root: &Path) -> bool {
    super::pretended().is_some_and(|folder| folder == root)
}

/// Ejects the disk mounted at `root`. Fails with `readerBusy` when a program still uses it.
#[cfg(windows)]
pub fn eject(root: &Path) -> AppResult<()> {
    if a_folder(root) {
        return Ok(());
    }
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_MEDIA_REMOVAL, PREVENT_MEDIA_REMOVAL};

    // `H:\` → `\\.\H:`, the volume itself
    let letter = root.to_string_lossy().chars().next().filter(|c| c.is_ascii_alphabetic()).ok_or_else(|| AppError::new("readerGone", root.display()))?;
    let volume: Vec<u16> = std::ffi::OsStr::new(&format!(r"\\.\{letter}:")).encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: plain Win32 calls on a handle opened and closed here; the name is a NUL-terminated
    // UTF-16 string, and the only buffer passed outlives its call with its size given.
    unsafe {
        let handle = CreateFileW(volume.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if handle == INVALID_HANDLE_VALUE {
            return Err(AppError::new("readerGone", root.display()));
        }
        let mut returned = 0u32;
        let control =
            |code: u32, input: *const core::ffi::c_void, size: u32, returned: &mut u32| DeviceIoControl(handle, code, input, size, std::ptr::null_mut(), 0, returned, std::ptr::null_mut()) != 0;
        // the lock is refused while a file of the disk is open somewhere: try for about two seconds
        let mut locked = false;
        for _ in 0..10 {
            if control(FSCTL_LOCK_VOLUME, std::ptr::null(), 0, &mut returned) {
                locked = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        if !locked {
            CloseHandle(handle);
            return Err(AppError::new("readerBusy", root.display()));
        }
        let allow = PREVENT_MEDIA_REMOVAL { PreventMediaRemoval: 0 };
        let done = control(FSCTL_DISMOUNT_VOLUME, std::ptr::null(), 0, &mut returned)
            && control(IOCTL_STORAGE_MEDIA_REMOVAL, (&raw const allow).cast(), std::mem::size_of::<PREVENT_MEDIA_REMOVAL>() as u32, &mut returned)
            && control(IOCTL_STORAGE_EJECT_MEDIA, std::ptr::null(), 0, &mut returned);
        CloseHandle(handle);
        if done { Ok(()) } else { Err(AppError::new("readerBusy", root.display())) }
    }
}

/// The disk mounted at `root` let go by the service that mounts what is plugged in (udisks), on a
/// desktop that has no `gio` (KDE's may not): it is written out and unmounted, then switched off,
/// so that the reader knows it. Switched off or not, it can be unplugged once unmounted.
#[cfg(not(any(windows, target_os = "macos")))]
fn unmounted_by_the_desktop(root: &Path) -> bool {
    use crate::mounts;
    let ran = |what: &str, disk: &str| std::process::Command::new("udisksctl").args([what, "--no-user-interaction", "-b", disk]).output().is_ok_and(|out| out.status.success());
    let all = mounts::all();
    let Some(disk) = mounts::holding(&all, root).filter(|m| m.at == root && m.source.starts_with("/dev/")).map(|m| m.source.clone()) else {
        return false;
    };
    let done = ran("unmount", &disk);
    if done {
        ran("power-off", &disk);
    }
    done
}
#[cfg(target_os = "macos")]
fn unmounted_by_the_desktop(_root: &Path) -> bool {
    false
}

/// Ejects the disk mounted at `root`, with the system's own tool.
#[cfg(not(windows))]
pub fn eject(root: &Path) -> AppResult<()> {
    use std::process::Command;
    if a_folder(root) {
        return Ok(());
    }
    let ran = |program: &str, args: &[&str]| Command::new(program).args(args).arg(root).output().is_ok_and(|out| out.status.success());
    let done = if cfg!(target_os = "macos") { ran("diskutil", &["eject"]) } else { ran("gio", &["mount", "--eject"]) || unmounted_by_the_desktop(root) || ran("umount", &[]) };
    if done { Ok(()) } else { Err(AppError::new("readerBusy", root.display())) }
}
