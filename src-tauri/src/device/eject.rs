//! Ejecting a reader, as the system's own "eject" does: what was written is flushed to the disk,
//! and the reader can be unplugged (most readers then go back to their home screen).

use crate::error::{AppError, AppResult};
use std::path::Path;

/// Ejects the disk mounted at `root`. Fails with `readerBusy` when a program still uses it.
#[cfg(windows)]
pub fn eject(root: &Path) -> AppResult<()> {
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

/// Ejects the disk mounted at `root`, with the system's own tool.
#[cfg(not(windows))]
pub fn eject(root: &Path) -> AppResult<()> {
    use std::process::Command;
    let ran = |program: &str, args: &[&str]| Command::new(program).args(args).arg(root).output().is_ok_and(|out| out.status.success());
    let done = if cfg!(target_os = "macos") { ran("diskutil", &["eject"]) } else { ran("gio", &["mount", "--eject"]) || ran("umount", &[]) };
    if done { Ok(()) } else { Err(AppError::new("readerBusy", root.display())) }
}
