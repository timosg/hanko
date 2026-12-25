//! One window per data folder. The first one holds an exclusive lock on `app.lock` and
//! listens on `app.sock`; a second start connects to it, which brings the window to the front.
//!
//! Both lie in hanko's data folder, not in `/tmp`: there any other user of the Mac could
//! take the name first and keep the window from opening. The system releases the lock when
//! the process ends, however it ends, so a leftover socket never counts as a running window.

use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

pub const LOCK: &str = "app.lock";
pub const SOCKET: &str = "app.sock";

/// The only window of this data folder, as long as this value lives.
pub struct Instance {
    _lock: File,
    /// `None` if the socket could not be created (e.g. its path is too long): the window
    /// works, a second start just cannot bring it to the front.
    listener: Option<UnixListener>,
}

impl Instance {
    /// `None` if a window is open already; that one has been told to come to the front.
    pub fn claim(data_dir: &Path) -> Result<Option<Self>, String> {
        let socket = data_dir.join(SOCKET);
        let Some(lock) = lock_or_notify(data_dir, &socket)? else { return Ok(None) };
        // Holding the lock, whatever socket is there is a leftover.
        let listener = match fs::remove_file(&socket) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => UnixListener::bind(&socket),
        };
        if let Err(e) = &listener {
            eprintln!("hanko: {}: {e}", socket.display());
        }
        Ok(Some(Self { _lock: lock, listener: listener.ok() }))
    }

    /// Calls `f` for every further start, until the process ends. Blocks.
    pub fn on_start(self, f: impl Fn()) {
        while let Some(l) = &self.listener {
            match l.accept() {
                Ok(_) => f(),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
        // Without a socket: keep the lock all the same.
        loop {
            std::thread::park();
        }
    }
}

/// Takes the window's lock, for as long as the returned file lives. `None` if a window is open.
/// Without a window of its own only for work during which none may open, like uninstalling.
pub fn lock_window(data_dir: &Path) -> Result<Option<File>, String> {
    fs::create_dir_all(data_dir).map_err(|e| format!("Could not create {}: {e}", data_dir.display()))?;
    let path = data_dir.join(LOCK);
    let lock = File::options().create(true).truncate(false).write(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(format!("Could not lock {}: {e}", path.display())),
    }
}

/// The lock, or `None` once the window that has it was told to come to the front.
/// Tries for a moment: the other window may have the lock but not the socket yet, or it is just
/// closing. A tool it is starting right then also holds the lock for an instant.
fn lock_or_notify(data_dir: &Path, socket: &Path) -> Result<Option<File>, String> {
    for _ in 0..20 {
        if let Some(lock) = lock_window(data_dir)? {
            return Ok(Some(lock));
        }
        if UnixStream::connect(socket).is_ok() {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err("hanko is already open, but the window does not respond".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn second_start_reaches_the_first() {
        let tmp = tempfile::tempdir().unwrap();
        // Left over from a crash: a socket file nobody listens on.
        drop(UnixListener::bind(tmp.path().join(SOCKET)).unwrap());
        let first = Instance::claim(tmp.path()).unwrap().expect("no window yet");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || first.on_start(move || tx.send(()).unwrap()));
        assert!(Instance::claim(tmp.path()).unwrap().is_none());
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // Another data folder has its own window.
        let other = tempfile::tempdir().unwrap();
        assert!(Instance::claim(other.path()).unwrap().is_some());
    }

    #[test]
    fn lock_ends_with_the_window() {
        let tmp = tempfile::tempdir().unwrap();
        drop(Instance::claim(tmp.path()).unwrap().unwrap());
        // The other tests start programs, and each has the lock and the socket too until it runs.
        let free = (0..50).any(|_| {
            let claimed = Instance::claim(tmp.path()).unwrap().is_some();
            if !claimed {
                std::thread::sleep(Duration::from_millis(20));
            }
            claimed
        });
        assert!(free);
    }

    /// A path too long for a socket still allows one window, and only one.
    #[test]
    fn works_without_a_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("x".repeat(120));
        let _first = Instance::claim(&dir).unwrap().unwrap();
        assert!(Instance::claim(&dir).is_err());
    }
}
