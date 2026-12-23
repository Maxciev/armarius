//! The door between the relay (`Armarius --mcp`) and the Armarius that is open: a named pipe on
//! Windows, a socket file in the data folder on the Mac and on Linux. No port, so that no page of
//! the Web can knock at it, and nobody but the user who opened it:
//!
//! - on Windows the pipe is made with one right, the user's own (the system refuses anybody else
//!   before a byte is read), and closed to the user's own programs at a low level of trust (what a
//!   browser gives the programs of its pages), which could otherwise hold an end of it; it refuses other computers, and refuses to be made when one of its name
//!   is there already; the relay looks at whose pipe it is before it speaks (another program could
//!   have taken the name first);
//! - elsewhere the socket is the user's alone (0600), and the system is asked who is at the other
//!   end, on both sides.
//!
//! The door's name comes from the data folder, as the secure store's does (`vault::names`): an
//! Armarius started on another data folder (a trial, a portable copy) has a door of its own.

use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
pub(super) use system::own_folder;
#[cfg(target_os = "linux")]
pub(super) use system::runtime_folder;
pub use system::{Knocked, Listener, Name, Visitor, is_there, knock};

/// The data folder as every program is to name it: whole; elsewhere than on Windows, through its
/// links. On Windows the disk is not asked: a program started by a packaged one (Claude Desktop)
/// may be shown its own copy of the application folders. So a short name (`ARMARI~1`), a link and
/// a letter made by `subst` are other folders there; the prefix of long paths is not.
pub(crate) fn whole(data: &Path) -> PathBuf {
    let plain = without_the_prefix(data);
    let whole = std::path::absolute(&plain).unwrap_or(plain);
    let whole: PathBuf = whole.components().collect();
    if cfg!(windows) { whole } else { whole.canonicalize().unwrap_or(whole) }
}

/// `\\?\D:\data` is `D:\data`, and `\\?\UNC\server\share` is `\\server\share`.
fn without_the_prefix(data: &Path) -> PathBuf {
    let text = data.to_string_lossy();
    match text.strip_prefix(r"\\?\").filter(|_| cfg!(windows)) {
        None => data.to_path_buf(),
        Some(rest) => rest.strip_prefix(r"UNC\").map_or_else(|| rest.into(), |share| format!(r"\\{share}").into()),
    }
}

/// What tells one data folder's door from another's: the folder's whole name, in lower case where
/// the system makes no difference.
pub(super) fn mark(data: &Path) -> String {
    let whole = whole(data);
    let text = whole.to_string_lossy();
    let text = if cfg!(windows) { text.to_lowercase() } else { text.into_owned() };
    Sha256::digest(text.as_bytes()).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

fn not_the_users() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "the door is not this user's")
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_BUSY, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT};
    use windows_sys::Win32::Security::{GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub type Visitor = NamedPipeServer;
    pub type Knocked = NamedPipeClient;

    #[derive(Clone, Debug)]
    pub struct Name(String);

    impl Name {
        pub fn of(data: &Path) -> Name {
            Name(format!(r"\\.\pipe\armarius-connector-{}", mark(data)))
        }
    }

    /// Memory the system gave, given back when dropped.
    struct Given(*mut c_void);

    impl Drop for Given {
        fn drop(&mut self) {
            // SAFETY: only made of what a function of Windows says to free this way
            unsafe { LocalFree(self.0) };
        }
    }

    /// A user's identity as text ("S-1-5-21-…").
    ///
    /// SAFETY: `sid` must point to an identity, for as long as this runs.
    unsafe fn identity(sid: PSID) -> io::Result<String> {
        let mut text: *mut u16 = std::ptr::null_mut();
        // SAFETY: `sid` is one, as for this function; `text` receives a string to free
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _given = Given(text.cast());
        let length = (0..).take_while(|n| {
            // SAFETY: the string ends with a zero, and nothing is read past it
            unsafe { *text.add(*n) != 0 }
        });
        // SAFETY: as many characters as were just counted
        Ok(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length.count()) }))
    }

    /// Who this program runs as.
    pub(super) fn myself() -> io::Result<String> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: the process's own handle, and a place for the token, closed below
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // (a TOKEN_USER and the identity it points to, behind it: 88 bytes at most; in words of 8
        // bytes so that it is aligned)
        let mut user = [0u64; 32];
        let mut written = 0;
        // SAFETY: the buffer is as long as is said
        let told = unsafe { GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut written) };
        let failed = io::Error::last_os_error();
        // SAFETY: opened above, and not used after
        unsafe { CloseHandle(token) };
        if told == 0 {
            return Err(failed);
        }
        // SAFETY: filled by GetTokenInformation, which puts the identity in the same buffer
        unsafe { identity((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid) }
    }

    /// The rights a pipe is made with: its owner is the user, and the user's is the only right. The
    /// label is the ordinary level of trust: a program below it reads and writes nothing.
    struct Rights(Given);

    impl Rights {
        fn only_mine() -> io::Result<Rights> {
            let me = myself()?;
            let said: Vec<u16> = format!("O:{me}D:P(A;;GA;;;{me})S:(ML;;NRNWNX;;;ME)").encode_utf16().chain([0]).collect();
            let mut rights: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: a string ended by a zero, and a place for the rights, to free
            if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(said.as_ptr(), SDDL_REVISION_1, &mut rights, std::ptr::null_mut()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Rights(Given(rights)))
        }

        /// One more end of the pipe, for the next to knock; the `first` one is refused when a pipe
        /// of this name is there already.
        fn pipe(&self, name: &Name, first: bool) -> io::Result<NamedPipeServer> {
            let mut attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.0.0, bInheritHandle: 0 };
            // SAFETY: the attributes and the rights they point to live until the pipe is made
            unsafe { ServerOptions::new().first_pipe_instance(first).reject_remote_clients(true).create_with_security_attributes_raw(&name.0, (&raw mut attributes).cast()) }
        }
    }

    // SAFETY: memory of the process that nothing changes once made
    unsafe impl Send for Rights {}
    // SAFETY: as above
    unsafe impl Sync for Rights {}

    pub struct Listener {
        name: Name,
        rights: Rights,
        /// The end the next to knock will have.
        next: Option<NamedPipeServer>,
    }

    impl Listener {
        /// Opens the door. To be called within a runtime.
        pub fn open(name: &Name) -> io::Result<Listener> {
            let rights = Rights::only_mine()?;
            let next = Some(rights.pipe(name, true)?);
            Ok(Listener { name: name.clone(), rights, next })
        }

        /// Waits for somebody to knock. (Left off half way, nobody is lost.)
        pub async fn accept(&mut self) -> io::Result<Visitor> {
            if self.next.is_none() {
                self.next = Some(self.rights.pipe(&self.name, false)?);
            }
            if let Some(waiting) = &self.next {
                waiting.connect().await?;
            }
            // (the next end is there before this one is served: there is always one to knock at)
            let next = self.rights.pipe(&self.name, false).ok();
            std::mem::replace(&mut self.next, next).ok_or_else(|| io::Error::other("no end of the pipe"))
        }
    }

    /// Whether any end of the pipe is left, one in use included. (An end that was waiting for
    /// somebody is only closed once the system has said that the wait is called off.)
    pub fn is_there(name: &Name) -> bool {
        !matches!(ClientOptions::new().open(&name.0), Err(e) if e.kind() == io::ErrorKind::NotFound)
    }

    /// Knocks at the door: `NotFound` when none is open.
    pub async fn knock(name: &Name) -> io::Result<Knocked> {
        let mut tries = 0;
        let pipe = loop {
            match ClientOptions::new().open(&name.0) {
                // (every end taken: the next one is being made)
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && tries < 100 => tries += 1,
                other => break other?,
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        if owner(pipe.as_raw_handle())? != myself()? {
            return Err(not_the_users());
        }
        Ok(pipe)
    }

    /// Whose pipe it is.
    pub(super) fn owner(pipe: HANDLE) -> io::Result<String> {
        let mut sid: PSID = std::ptr::null_mut();
        let mut rights: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: a handle held open by the caller; `sid` points into `rights`, freed after
        let failed = unsafe { GetSecurityInfo(pipe, SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, &mut sid, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut rights) };
        if failed != 0 {
            return Err(io::Error::from_raw_os_error(failed as i32));
        }
        let _given = Given(rights);
        // SAFETY: given by the call above, in `rights`, still held
        unsafe { identity(sid) }
    }
}

#[cfg(unix)]
mod system {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use tokio::net::{UnixListener, UnixStream};

    pub type Visitor = UnixStream;
    pub type Knocked = UnixStream;

    /// The longest path a socket can have: 104 bytes on a Mac and 108 on Linux, the zero included.
    const LONGEST: usize = 103;

    fn myself() -> u32 {
        // SAFETY: only asks the system who this process runs as; it cannot fail
        unsafe { libc::geteuid() }
    }

    #[derive(Clone, Debug)]
    pub struct Name {
        pub(super) socket: PathBuf,
        /// The folder made for the socket, when it is not in the data folder.
        folder: Option<PathBuf>,
    }

    impl Name {
        /// `connector.sock` in the data folder; when that is too long a path for a socket, in a
        /// folder of the user's own (`users_folder`).
        pub fn of(data: &Path) -> Name {
            let socket = whole(data).join("connector.sock");
            if socket.as_os_str().len() <= LONGEST {
                return Name { socket, folder: None };
            }
            let folder = users_folder();
            Name { socket: folder.join(format!("{}.sock", mark(data))), folder: Some(folder) }
        }

        fn folder_is_mine(&self) -> io::Result<()> {
            self.folder.as_deref().map_or(Ok(()), is_mine)
        }
    }

    /// It is a folder, the user's, and closed to the others.
    fn is_mine(folder: &Path) -> io::Result<()> {
        let there = std::fs::symlink_metadata(folder)?;
        if there.is_dir() && there.uid() == myself() && there.mode() & 0o077 == 0 { Ok(()) } else { Err(not_the_users()) }
    }

    /// The folder the system made for this user's programs, which nobody else can make first. Asked
    /// of no variable: a relay may be given none.
    #[cfg(target_os = "linux")]
    pub fn runtime_folder() -> Option<PathBuf> {
        Some(PathBuf::from(format!("/run/user/{}", myself()))).filter(|folder| is_mine(folder).is_ok())
    }

    #[cfg(target_os = "macos")]
    pub fn runtime_folder() -> Option<PathBuf> {
        use std::os::unix::ffi::OsStringExt;
        let mut told = vec![0u8; 1024];
        // SAFETY: a buffer as long as is said, that the system fills and ends with a zero
        let length = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, told.as_mut_ptr().cast(), told.len()) };
        told.truncate(length.checked_sub(1).filter(|length| *length < 1024)?);
        Some(PathBuf::from(std::ffi::OsString::from_vec(told))).filter(|folder| is_mine(folder).is_ok())
    }

    /// Where the user's programs meet: the system's folder for them; where there is none, one under
    /// `/tmp`, where anybody can make one of that name first (it is then refused, not used).
    fn users_folder() -> PathBuf {
        runtime_folder().unwrap_or_else(|| PathBuf::from(format!("/tmp/armarius-{}", myself())))
    }

    /// The same, made when it is not there, and the user's.
    pub fn own_folder() -> io::Result<PathBuf> {
        let folder = users_folder();
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&folder);
        is_mine(&folder).map(|()| folder)
    }

    pub struct Listener {
        listener: UnixListener,
        name: Name,
    }

    impl Listener {
        /// Opens the door. To be called within a runtime.
        pub fn open(name: &Name) -> io::Result<Listener> {
            if name.folder.is_some() {
                own_folder()?;
            }
            // a socket left by an Armarius that was cut short answers nobody: it goes. One that
            // answers is the door of another Armarius, and stays
            match std::os::unix::net::UnixStream::connect(&name.socket) {
                Ok(_) => return Err(io::Error::new(io::ErrorKind::AddrInUse, "the door of another Armarius")),
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => std::fs::remove_file(&name.socket)?,
                Err(_) => {}
            }
            let listener = UnixListener::bind(&name.socket)?;
            // (who comes before this line is asked who they are, as who comes after)
            std::fs::set_permissions(&name.socket, std::fs::Permissions::from_mode(0o600))?;
            Ok(Listener { listener, name: name.clone() })
        }

        /// Waits for somebody to knock; who is not the user is left at the door. So is who left
        /// before it was opened to them: a Mac does not say who they were.
        pub async fn accept(&mut self) -> io::Result<Visitor> {
            loop {
                let (visitor, _) = self.listener.accept().await?;
                if visitor.peer_cred().is_ok_and(|who| may_enter(who.uid(), myself())) {
                    return Ok(visitor);
                }
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.name.socket);
        }
    }

    pub(super) fn may_enter(who: u32, me: u32) -> bool {
        who == me
    }

    /// Whether anybody can still knock.
    pub fn is_there(name: &Name) -> bool {
        std::os::unix::net::UnixStream::connect(&name.socket).is_ok()
    }

    /// Knocks at the door: `NotFound` when none is open.
    pub async fn knock(name: &Name) -> io::Result<Knocked> {
        if name.folder.as_ref().is_some_and(|folder| folder.symlink_metadata().is_ok()) {
            name.folder_is_mine()?;
        }
        let door = UnixStream::connect(&name.socket).await.map_err(|e| match e.kind() {
            // (a socket left behind)
            io::ErrorKind::ConnectionRefused => io::Error::new(io::ErrorKind::NotFound, e),
            _ => e,
        })?;
        if door.peer_cred()?.uid() != myself() {
            return Err(not_the_users());
        }
        Ok(door)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    #[test]
    fn a_data_folder_has_a_door_of_its_own() {
        let (one, other) = (std::env::temp_dir().join("one"), std::env::temp_dir().join("other"));
        assert_ne!(mark(&one), mark(&other));
        // the same folder, however it is written
        assert_eq!(mark(&one), mark(&one.join("")));
        assert_eq!(mark(&one), mark(&std::env::temp_dir().join(".").join("one")));
        if cfg!(windows) {
            assert_eq!(mark(&one), mark(Path::new(&one.to_string_lossy().to_uppercase())));
            assert_eq!(mark(&one), mark(Path::new(&format!(r"\\?\{}", one.display()))));
            assert_eq!(mark(Path::new(r"\\server\share\data")), mark(Path::new(r"\\?\UNC\server\share\data")));
        }
    }

    #[test]
    fn nobody_is_there_until_the_door_is_open_and_one_only_can_open_it() {
        let data = std::env::temp_dir().join(format!("armarius-door-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let name = Name::of(&data);
        runtime().block_on(async {
            assert_eq!(knock(&name).await.err().map(|e| e.kind()), Some(io::ErrorKind::NotFound));
            let mut door = Listener::open(&name).unwrap();
            assert!(Listener::open(&name).is_err(), "the door of another Armarius is left to it");
            // several at once
            for _ in 0..3 {
                let (visitor, knocked) = tokio::join!(door.accept(), knock(&name));
                assert!(visitor.is_ok() && knocked.is_ok());
            }
            drop(door);
            assert!(knock(&name).await.is_err());
            // and it can be opened again at once
            Listener::open(&name).unwrap();
        });
        let _ = std::fs::remove_dir_all(&data);
    }

    /// The pipe asked for by somebody who is not its user: this same program, on a thread that has
    /// put the user's identity aside (a token where it can only be used to refuse). The system
    /// answers "access denied" before the server sees anything.
    #[cfg(windows)]
    #[test]
    fn who_is_not_the_user_is_refused_by_the_system() {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::{
            CreateRestrictedToken, GetTokenInformation, ImpersonateLoggedOnUser, RevertToSelf, SID_AND_ATTRIBUTES, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_QUERY, TOKEN_USER, TokenUser,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        let name = Name::of(&std::env::temp_dir().join(format!("armarius-door-other-{}", std::process::id())));
        let runtime = runtime();
        let _within = runtime.enter();
        let _door = Listener::open(&name).unwrap();
        let open = || tokio::net::windows::named_pipe::ClientOptions::new().open(name_text(&name));
        // SAFETY: tokens of this process, given room for what they say, closed at the end; the
        // thread takes its own identity back before anything is checked
        let refused = unsafe {
            let (mut token, mut restricted): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
            assert_ne!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_IMPERSONATE, &mut token), 0);
            let mut user = [0u64; 32];
            let mut written = 0;
            assert_ne!(GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), 256, &mut written), 0);
            let aside = SID_AND_ATTRIBUTES { Sid: (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, Attributes: 0 };
            assert_ne!(CreateRestrictedToken(token, 0, 1, &aside, 0, std::ptr::null(), 0, std::ptr::null(), &mut restricted), 0);
            assert_ne!(ImpersonateLoggedOnUser(restricted), 0);
            let refused = open().err();
            assert_ne!(RevertToSelf(), 0);
            CloseHandle(restricted);
            CloseHandle(token);
            refused
        };
        assert_eq!(refused.map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied));
        // the user is let in, and the pipe is theirs
        let mine = open().unwrap();
        assert_eq!(system::owner(std::os::windows::io::AsRawHandle::as_raw_handle(&mine)).unwrap(), system::myself().unwrap());
    }

    /// The pipe asked for by a program of the user's own at a low level of trust, as the pages of a
    /// browser are: this same program, on a thread whose level was brought down.
    #[cfg(windows)]
    #[test]
    fn a_low_level_of_trust_is_given_no_end_of_the_pipe() {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
        use windows_sys::Win32::Security::{
            DuplicateTokenEx, ImpersonateLoggedOnUser, PSID, RevertToSelf, SID_AND_ATTRIBUTES, SecurityImpersonation, SetTokenInformation, TOKEN_ALL_ACCESS, TOKEN_MANDATORY_LABEL, TokenImpersonation,
            TokenIntegrityLevel,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        let name = Name::of(&std::env::temp_dir().join(format!("armarius-door-low-{}", std::process::id())));
        let runtime = runtime();
        let _within = runtime.enter();
        let _door = Listener::open(&name).unwrap();
        let open = |write: bool| tokio::net::windows::named_pipe::ClientOptions::new().write(write).open(name_text(&name)).err().map(|e| e.kind());
        for level in ["S-1-16-4096", "S-1-16-0"] {
            let level: Vec<u16> = level.encode_utf16().chain([0]).collect();
            // SAFETY: tokens of this process and an identity the system makes, all given back; the
            // thread takes its own level back before anything is checked
            let refused = unsafe {
                let (mut token, mut low): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
                assert_ne!(OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut token), 0);
                assert_ne!(DuplicateTokenEx(token, TOKEN_ALL_ACCESS, std::ptr::null(), SecurityImpersonation, TokenImpersonation, &mut low), 0);
                let mut sid: PSID = std::ptr::null_mut();
                assert_ne!(ConvertStringSidToSidW(level.as_ptr(), &mut sid), 0);
                // (0x20: the attribute that says the identity is a level)
                let label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0x20 } };
                assert_ne!(SetTokenInformation(low, TokenIntegrityLevel, (&raw const label).cast(), size_of_val(&label) as u32), 0);
                assert_ne!(ImpersonateLoggedOnUser(low), 0);
                let refused = [open(false), open(true)];
                assert_ne!(RevertToSelf(), 0);
                windows_sys::Win32::Foundation::LocalFree(sid);
                CloseHandle(low);
                CloseHandle(token);
                refused
            };
            assert_eq!(refused, [Some(io::ErrorKind::PermissionDenied); 2]);
        }
        assert_eq!(open(false), None, "the user's own level is let in");
    }

    #[cfg(windows)]
    fn name_text(name: &Name) -> String {
        let said = format!("{name:?}");
        said.trim_start_matches("Name(\"").trim_end_matches("\")").replace("\\\\", "\\")
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_is_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let data = std::env::temp_dir().join(format!("armarius-door-mode-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        runtime().block_on(async {
            let name = Name::of(&data);
            let door = Listener::open(&name).unwrap();
            assert_eq!(std::fs::metadata(&name.socket).unwrap().permissions().mode() & 0o777, 0o600);
            drop(door);
            assert!(!name.socket.exists());
            // a socket left by an Armarius cut short does not keep the next one out
            drop(std::os::unix::net::UnixListener::bind(&name.socket).unwrap());
            assert!(name.socket.exists());
            assert_eq!(knock(&name).await.err().map(|e| e.kind()), Some(io::ErrorKind::NotFound));
            Listener::open(&name).unwrap();
            // the folder through a link is the same folder
            let link = std::env::temp_dir().join(format!("armarius-door-link-{}", std::process::id()));
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&data, &link).unwrap();
            assert_eq!(Name::of(&link).socket, name.socket);
            std::fs::remove_file(&link).unwrap();
            // too long a path for a socket: a short one, in a folder closed to the others
            let deep = Name::of(&data.join("a folder of a very long name".repeat(5)));
            assert!(deep.socket.as_os_str().len() < 104, "{deep:?}");
            let door = Listener::open(&deep).unwrap();
            assert_eq!(std::fs::metadata(deep.socket.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
            drop(door);
        });
        assert!(system::may_enter(501, 501) && !system::may_enter(502, 501) && !system::may_enter(0, 501));
        let _ = std::fs::remove_dir_all(&data);
    }
}
