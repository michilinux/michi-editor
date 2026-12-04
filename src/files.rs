use std::io;
use std::path::{Path, PathBuf};

/// Writes `bytes` to `path` without ever leaving it half-written: the data goes to a temporary file
/// beside the target and replaces it with a rename. A symlink is followed, so the link itself
/// stays and its target changes, and the file keeps its permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // A path that does not exist yet has nothing to resolve or to copy permissions from.
    let (target, permissions) = match std::fs::canonicalize(path) {
        Ok(real) => {
            let permissions = std::fs::metadata(&real)?.permissions();
            (real, Some(permissions))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (path.to_path_buf(), None),
        Err(e) => return Err(e),
    };
    let name = target.file_name().ok_or_else(|| io::Error::other("no file name"))?;
    let temp = target.with_file_name(format!(".{}.michi-tmp", name.to_string_lossy()));
    let result = std::fs::write(&temp, bytes)
        .and_then(|()| permissions.map_or(Ok(()), |p| std::fs::set_permissions(&temp, p)))
        .and_then(|()| std::fs::rename(&temp, &target));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// The native "open" dialog of the desktop's file chooser, through the portal.
pub async fn pick_open() -> Vec<PathBuf> {
    rfd::AsyncFileDialog::new()
        .pick_files()
        .await
        .map(|files| files.into_iter().map(|f| f.path().to_path_buf()).collect())
        .unwrap_or_default()
}

/// The native "save as" dialog; `name` is the suggested file name.
pub async fn pick_save(name: String) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_file_name(name)
        .save_file()
        .await
        .map(|f| f.path().to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("michi-editor-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_a_new_file_and_leaves_no_temporary() {
        let dir = scratch("new");
        write_atomic(&dir.join("a.conf"), b"x = 1\n").unwrap();
        assert_eq!(fs::read(dir.join("a.conf")).unwrap(), b"x = 1\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn replaces_content_and_keeps_permissions() {
        let dir = scratch("perm");
        let file = dir.join("secret");
        fs::write(&file, b"old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&file, b"new").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn follows_a_symlink_and_keeps_the_link() {
        let dir = scratch("link");
        fs::write(dir.join("real"), b"old").unwrap();
        symlink(dir.join("real"), dir.join("link")).unwrap();
        write_atomic(&dir.join("link"), b"new").unwrap();
        assert!(fs::symlink_metadata(dir.join("link")).unwrap().file_type().is_symlink());
        assert_eq!(fs::read(dir.join("real")).unwrap(), b"new");
    }

    #[test]
    fn a_missing_directory_is_an_error_and_writes_nothing() {
        let dir = scratch("missing");
        assert!(write_atomic(&dir.join("nope").join("a"), b"x").is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
}
