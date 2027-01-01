use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Write `data` to `path` atomically: write a temporary file in the same
/// directory with mode 0600, fsync it, rename it over `path`, then fsync the
/// directory. A crash leaves either the old or the new file, never a torn one.
///
/// # Errors
/// Any I/O failure; the temporary file is removed on failure.
pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    write(path, data, 0o600, || Ok(true)).map(|_| ())
}

/// [`atomic_write`] for a file that other programs edit too: replaces `path`
/// only while it still holds `expected` (`None`: while there is no file), and
/// keeps its mode. Returns whether it was replaced.
///
/// The last look is right before the rename, so another program would have to
/// save within microseconds of it to go unnoticed.
///
/// # Errors
/// Any I/O failure; the temporary file is removed on failure.
pub fn replace_if_unchanged(path: &Path, expected: Option<&[u8]>, data: &[u8]) -> io::Result<bool> {
    let unchanged = || match fs::read(path) {
        Ok(now) => Ok(Some(now.as_slice()) == expected),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(expected.is_none()),
        Err(e) => Err(e),
    };
    if !unchanged()? {
        return Ok(false);
    }
    let mode = fs::metadata(path).map_or(0o600, |m| m.permissions().mode() & 0o777);
    write(path, data, mode, unchanged)
}

/// Write, fsync and rename if `ready` still says so once the data is on disk.
fn write(
    path: &Path,
    data: &[u8],
    mode: u32,
    ready: impl FnOnce() -> io::Result<bool>,
) -> io::Result<bool> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(format!(".tmp{}", std::process::id()));
    let tmp = dir.join(tmp_name);

    let result = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(data)?;
        // Not through `OpenOptions`, where the umask would apply.
        f.set_permissions(fs::Permissions::from_mode(mode))?;
        f.sync_all()?;
        drop(f);
        if !ready()? {
            return Ok(false);
        }
        fs::rename(&tmp, path)?;
        File::open(dir)?.sync_all()?;
        Ok(true)
    })();
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_replaces_with_private_mode() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state.json");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        let mode = fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn leftover_temp_file_does_not_affect_target() {
        // Simulates a crash after the temp write and before the rename.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state.json");
        atomic_write(&p, b"old").unwrap();
        fs::write(dir.path().join(".state.json.tmp999"), b"torn").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"old");
        atomic_write(&p, b"new").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"new");
    }

    #[test]
    fn creates_missing_parent_directory() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a/b/c.toml");
        atomic_write(&p, b"x").unwrap();
        assert!(p.exists());
    }

    #[test]
    fn replaces_only_what_it_was_told_to_expect() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        assert!(!replace_if_unchanged(&p, Some(b"old"), b"new").unwrap());
        assert!(!p.exists());
        assert!(replace_if_unchanged(&p, None, b"old").unwrap());
        assert!(!replace_if_unchanged(&p, None, b"new").unwrap());
        assert!(!replace_if_unchanged(&p, Some(b"older"), b"new").unwrap());
        assert_eq!(fs::read(&p).unwrap(), b"old");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o664)).unwrap();
        assert!(replace_if_unchanged(&p, Some(b"old"), b"new").unwrap());
        assert_eq!(fs::read(&p).unwrap(), b"new");
        let mode = fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o664, "the user's mode is kept");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no leftovers");
    }

    #[test]
    fn a_save_during_the_write_wins() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.toml");
        fs::write(&p, "old").unwrap();
        let replaced = write(&p, b"ours", 0o600, || {
            fs::write(&p, "theirs")?;
            Ok(fs::read(&p)? == b"old")
        });
        assert!(!replaced.unwrap());
        assert_eq!(fs::read(&p).unwrap(), b"theirs");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no leftovers");
    }
}
