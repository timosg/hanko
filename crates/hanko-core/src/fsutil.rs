//! Small filesystem helpers.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Follows a symlink (e.g. a dotfile manager's link) so writes go to the
/// real file instead of replacing the link.
pub fn resolve_target(path: &Path) -> PathBuf {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    }
}

/// A small text file a stranger may have put there (e.g. in an unpacked repo). `None` for anything
/// that could block or never end, such as a pipe or a link to `/dev/zero`, and above 1 MB.
pub fn read_untrusted(path: &Path) -> Option<String> {
    use std::io::Read;
    const MAX: u64 = 1 << 20;
    if !fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX) {
        return None;
    }
    let mut s = String::new();
    fs::File::open(path).ok()?.take(MAX).read_to_string(&mut s).ok()?;
    Some(s)
}

/// Writes via temp file + rename in the same directory. Keeps the existing
/// file's permissions, defaults to 0644 for new files.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let path = resolve_target(path);
    let dir = path.parent().ok_or_else(|| format!("No parent folder: {}", path.display()))?;
    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let mode = fs::metadata(&path).map(|m| m.permissions().mode() & 0o7777).unwrap_or(0o644);
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Unique per write (process, counter), so concurrent writes of the same file, even from
    // threads of one process, never share or delete each other's temp file.
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let mut tmp = PathBuf::new();
    let result = (|| -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        // Created with the final mode (never briefly 0644 for a file that
        // holds a token) and never through a planted file or symlink: a name
        // that already exists is skipped, not removed.
        let mut f = loop {
            tmp = dir.join(format!(".{file_name}.tmp-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            match fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&tmp) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                r => break r?,
            }
        };
        f.write_all(contents)?;
        f.sync_all()?;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
        fs::rename(&tmp, &path)
    })();
    if result.is_err() && !tmp.as_os_str().is_empty() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| format!("Could not write {}: {e}", path.display()))
}
