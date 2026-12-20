use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::report::shown_path;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Identity {
    device: u64,
    inode: u64,
}

#[derive(Debug)]
pub struct Source {
    path: PathBuf,
    text: String,
    identity: Identity,
    permissions: fs::Permissions,
}

#[derive(Debug)]
pub enum Refusal {
    Unreadable(io::Error),
    NotRegular,
    NotUtf8,
}

impl fmt::Display for Refusal {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unreadable(error) => write!(out, "{error}"),
            Refusal::NotRegular => write!(out, "not a regular file"),
            Refusal::NotUtf8 => write!(out, "not UTF-8 text"),
        }
    }
}

#[derive(Debug)]
pub struct Failure {
    error: io::Error,
    leftover: Option<PathBuf>,
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}; the file is left as it was", self.error)?;
        match &self.leftover {
            Some(temporary) => write!(
                out,
                "; the temporary file {} could not be removed and can be deleted",
                shown_path(temporary)
            ),
            None => Ok(()),
        }
    }
}

pub fn open(path: &Path) -> Result<Source, Refusal> {
    let mut handle = opened(path, false).map_err(Refusal::Unreadable)?;
    let metadata = handle.metadata().map_err(Refusal::Unreadable)?;
    if !metadata.is_file() {
        return Err(Refusal::NotRegular);
    }
    let mut bytes = Vec::new();
    handle
        .read_to_end(&mut bytes)
        .map_err(Refusal::Unreadable)?;
    let text = String::from_utf8(bytes).map_err(|_| Refusal::NotUtf8)?;
    Ok(Source {
        path: path.to_path_buf(),
        text,
        identity: identity(&metadata),
        permissions: metadata.permissions(),
    })
}

fn opened(path: &Path, write: bool) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(!write)
        .write(write)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
}

fn identity(metadata: &fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt;
    Identity {
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

impl Source {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn replace(&self, text: &str) -> Result<(), Failure> {
        let untouched = |error| Failure {
            error,
            leftover: None,
        };
        let target = fs::canonicalize(&self.path).map_err(untouched)?;
        opened(&target, true).map_err(untouched)?;
        let folder = folder_of(&target);
        let (temporary, mut file) = temporary_file(folder).map_err(untouched)?;
        let written = past_a_file_size_limit(|| fill(&target, &mut file, text, &self.permissions))
            .and_then(|()| fs::rename(&temporary, &target));
        match written {
            Ok(()) => {
                sync_folder(folder);
                Ok(())
            }
            Err(error) => Err(abandoned(error, &temporary, removed(&temporary))),
        }
    }
}

fn fill(
    original: &Path,
    copy: &mut File,
    text: &str,
    permissions: &fs::Permissions,
) -> io::Result<()> {
    copy_metadata(original, copy)?;
    copy.write_all(text.as_bytes())?;
    copy.set_permissions(permissions.clone())?;
    copy.sync_all()
}

#[cfg(target_os = "macos")]
fn copy_metadata(original: &Path, copy: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let source = opened(original, false)?;
    let copied = unsafe {
        libc::fcopyfile(
            source.as_raw_fd(),
            copy.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_METADATA,
        )
    };
    if copied != 0 {
        return Err(io::Error::last_os_error());
    }
    copy_access_control_list(&source, copy)
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn acl_get_fd(fd: libc::c_int) -> *mut libc::c_void;
    fn acl_set_fd(fd: libc::c_int, acl: *mut libc::c_void) -> libc::c_int;
    fn acl_free(object: *mut libc::c_void) -> libc::c_int;
}

#[cfg(target_os = "macos")]
fn copy_access_control_list(source: &File, copy: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let list = unsafe { acl_get_fd(source.as_raw_fd()) };
    if list.is_null() {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(libc::ENOENT) => Ok(()),
            _ if unsupported(&error) => Ok(()),
            _ => Err(error),
        };
    }
    let set = unsafe { acl_set_fd(copy.as_raw_fd(), list) };
    let outcome = if set == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    };
    unsafe { acl_free(list) };
    outcome
}

#[cfg(not(target_os = "macos"))]
fn copy_metadata(original: &Path, copy: &File) -> io::Result<()> {
    if cfg!(target_os = "linux") {
        copy_extended_attributes(original, copy)
    } else {
        Ok(())
    }
}

#[cfg(any(test, not(target_os = "macos")))]
fn copy_extended_attributes(original: &Path, copy: &File) -> io::Result<()> {
    use xattr::FileExt;
    let names: Vec<_> = none_if_unsupported(xattr::list(original).map(Iterator::collect))?;
    for name in names {
        let Some(value) = xattr::get(original, &name)? else {
            continue;
        };
        if copy.get_xattr(&name)?.as_deref() != Some(value.as_slice()) {
            copy.set_xattr(&name, &value)?;
        }
    }
    Ok(())
}

#[cfg(any(test, not(target_os = "macos")))]
fn none_if_unsupported<T: Default>(listed: io::Result<T>) -> io::Result<T> {
    match listed {
        Err(error) if unsupported(&error) => Ok(T::default()),
        listed => listed,
    }
}

fn unsupported(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Unsupported
        || matches!(error.raw_os_error(), Some(code) if code == libc::ENOTSUP || code == libc::EOPNOTSUPP)
}

fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

const TEMPORARY_ATTEMPTS: u32 = 100;

fn temporary_file(folder: &Path) -> io::Result<(PathBuf, File)> {
    use std::os::unix::fs::OpenOptionsExt;
    for attempt in 0..TEMPORARY_ATTEMPTS {
        let temporary_path = folder.join(format!(".pappaya-fmt-{}-{attempt}", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary_path)
        {
            Ok(file) => return Ok((temporary_path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("cannot make a temporary file beside it: {error}"),
                ));
            }
        }
    }
    Err(io::Error::other(
        "cannot find a free name for a temporary file beside it",
    ))
}

fn removed(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn abandoned(error: io::Error, temporary: &Path, removed: io::Result<()>) -> Failure {
    Failure {
        error,
        leftover: removed.err().map(|_| temporary.to_path_buf()),
    }
}

fn sync_folder(folder: &Path) {
    if let Ok(opened) = File::open(folder) {
        let _ = opened.sync_all();
    }
}

static ONE_WRITE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_write_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE_WRITE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn past_a_file_size_limit<T>(write: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let _writing = one_write_at_a_time();
    let before = unsafe { libc::signal(libc::SIGXFSZ, libc::SIG_IGN) };
    let written = write();
    if before != libc::SIG_ERR {
        unsafe { libc::signal(libc::SIGXFSZ, before) };
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Folder;

    #[test]
    fn writes_on_two_threads_at_once_leave_the_signal_setting_as_it_was() {
        let given = {
            let _alone = one_write_at_a_time();
            unsafe { libc::signal(libc::SIGXFSZ, libc::SIG_DFL) }
        };
        let (entered, first_is_writing) = std::sync::mpsc::channel();
        let (finish, may_finish) = std::sync::mpsc::channel::<()>();
        let first = std::thread::spawn(move || {
            past_a_file_size_limit(|| {
                entered.send(()).unwrap();
                may_finish.recv().unwrap();
                Ok(())
            })
        });
        first_is_writing.recv().unwrap();
        assert!(matches!(
            ONE_WRITE_AT_A_TIME.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ));
        let second = std::thread::spawn(|| past_a_file_size_limit(|| Ok(())));
        finish.send(()).unwrap();
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
        let left = {
            let _alone = one_write_at_a_time();
            unsafe { libc::signal(libc::SIGXFSZ, given) }
        };
        assert_eq!(left, libc::SIG_DFL);
    }

    fn too_large() -> io::Error {
        io::Error::new(io::ErrorKind::FileTooLarge, "File too large")
    }

    #[test]
    fn a_failure_says_the_file_is_left_as_it_was_and_names_a_temporary_file_left_behind() {
        let temporary = Path::new("f/.pappaya-fmt-1-0");
        assert_eq!(
            abandoned(too_large(), temporary, Ok(())).to_string(),
            "File too large; the file is left as it was"
        );
        let stuck = Err(io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(
            abandoned(too_large(), temporary, stuck).to_string(),
            "File too large; the file is left as it was; the temporary file f/.pappaya-fmt-1-0 could not be removed and can be deleted"
        );
    }

    #[test]
    fn a_temporary_file_already_gone_counts_as_removed() {
        let folder = Folder::fresh("pappaya-removed");
        assert!(removed(&folder.path().join("gone")).is_ok());
    }

    #[test]
    fn filling_the_temporary_file_never_reopens_it_by_name() {
        use std::os::unix::fs::symlink;
        let folder = Folder::fresh("pappaya-fill");
        let original = folder.path().join("f.papx");
        fs::write(&original, "old").unwrap();
        let victim = folder.path().join("victim.txt");
        fs::write(&victim, "precious").unwrap();
        let (temporary, mut file) = temporary_file(folder.path()).unwrap();
        fs::remove_file(&temporary).unwrap();
        symlink(&victim, &temporary).unwrap();
        let permissions = fs::metadata(&original).unwrap().permissions();
        fill(&original, &mut file, "new", &permissions).unwrap();
        assert_eq!(fs::read_to_string(&victim).unwrap(), "precious");
        assert_eq!(file.metadata().unwrap().len(), 3);
    }

    #[test]
    fn extended_attributes_copy_one_by_one_onto_an_open_file() {
        let folder = Folder::fresh("pappaya-attributes");
        let original = folder.path().join("from.papx");
        fs::write(&original, "a").unwrap();
        xattr::set(&original, "user.pappaya", b"keep").unwrap();
        let copy = folder.path().join("to.papx");
        let file = File::create(&copy).unwrap();
        copy_extended_attributes(&original, &file).unwrap();
        assert_eq!(
            xattr::get(&copy, "user.pappaya").unwrap().as_deref(),
            Some(&b"keep"[..])
        );
    }

    #[test]
    fn a_file_system_without_extended_attributes_lists_none() {
        for code in [libc::ENOTSUP, libc::EOPNOTSUPP] {
            let listed: io::Result<Vec<String>> = Err(io::Error::from_raw_os_error(code));
            assert_eq!(none_if_unsupported(listed).unwrap(), Vec::<String>::new());
        }
        let refused: io::Result<Vec<String>> = Err(io::Error::from_raw_os_error(libc::EACCES));
        assert_eq!(
            none_if_unsupported(refused).unwrap_err().raw_os_error(),
            Some(libc::EACCES)
        );
    }
}
