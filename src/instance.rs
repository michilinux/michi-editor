//! One window per user: a second `michi-editor FILE` hands its files to the running editor through a
//! Unix socket and exits. `--new-window` skips this and opens a separate window, which then does not
//! take over the socket.
//!
//! The socket lives in `$XDG_RUNTIME_DIR`, which is cleared at logout, so a crash leaves nothing behind
//! that blocks the next start.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::mpsc;

const SOCKET: &str = "michi-editor.sock";

/// Files handed over by other launches, waiting for the window's subscription to take them.
static INCOMING: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<Vec<PathBuf>>>>> = OnceLock::new();

/// Where the socket is, or `None` when there is no runtime directory to keep it in.
pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(|dir| PathBuf::from(dir).join(SOCKET))
}

/// The message: each path, absolute, followed by a NUL. Absolute because the running editor has its
/// own working directory.
pub fn encode(paths: &[PathBuf]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for path in paths {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.clone());
        bytes.extend_from_slice(absolute.as_os_str().as_bytes());
        bytes.push(0);
    }
    bytes
}

pub fn decode(bytes: &[u8]) -> Vec<PathBuf> {
    bytes
        .split(|&byte| byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| PathBuf::from(OsStr::from_bytes(part)))
        .collect()
}

/// Hands `paths` to the editor listening on `socket`. False when nobody is listening, which is when
/// this launch should open its own window.
pub fn send(socket: &Path, paths: &[PathBuf]) -> bool {
    let Ok(mut stream) = UnixStream::connect(socket) else {
        return false;
    };
    stream
        .write_all(&encode(paths))
        .and_then(|()| stream.shutdown(std::net::Shutdown::Write))
        .is_ok()
}

/// Takes over `socket` and forwards every hand-over to the subscription. A socket left by a crashed
/// editor is replaced; the caller only gets here when [`send`] found nobody listening.
pub fn listen(socket: &Path) -> io::Result<()> {
    let _ = fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    let (tx, rx) = mpsc::unbounded();
    let _ = INCOMING.set(Mutex::new(Some(rx)));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            // a client that never finishes its message must not hold up the others
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut bytes = Vec::new();
            if stream.read_to_end(&mut bytes).is_ok() {
                let _ = tx.unbounded_send(decode(&bytes));
            }
        }
    });
    Ok(())
}

/// Removes the socket on exit, so the next launch does not even try to reach a gone editor.
pub fn unlisten(socket: &Path) {
    let _ = fs::remove_file(socket);
}

/// The hand-overs, for the window's subscription. It takes the receiver once; later calls get an
/// empty stream.
pub fn incoming() -> impl Stream<Item = Vec<PathBuf>> {
    let taken = INCOMING.get().and_then(|slot| slot.lock().ok()?.take());
    taken.unwrap_or_else(|| mpsc::unbounded().1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("michi-editor-instance-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn paths_survive_the_message_including_spaces_and_accents() {
        let paths = vec![PathBuf::from("/tmp/a b/notas ñ.md"), PathBuf::from("/etc/hosts")];
        assert_eq!(decode(&encode(&paths)), paths);
    }

    #[test]
    fn a_relative_path_is_sent_as_the_absolute_one() {
        let sent = decode(&encode(&[PathBuf::from("uno.txt")]));
        assert_eq!(sent, vec![std::env::current_dir().unwrap().join("uno.txt")]);
    }

    #[test]
    fn no_paths_is_an_empty_message_which_still_reaches_a_listener() {
        assert!(decode(&encode(&[])).is_empty());
    }

    #[test]
    fn a_running_listener_receives_what_send_hands_over() {
        let dir = scratch("send");
        let socket = dir.join("s.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).unwrap();
            decode(&bytes)
        });

        assert!(send(
            &socket,
            &[PathBuf::from("/tmp/uno.txt"), PathBuf::from("/tmp/dos.md")]
        ));
        assert_eq!(
            server.join().unwrap(),
            vec![PathBuf::from("/tmp/uno.txt"), PathBuf::from("/tmp/dos.md")]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_listening_means_send_reports_false() {
        let dir = scratch("nobody");
        assert!(!send(&dir.join("none.sock"), &[PathBuf::from("/tmp/x")]));
        fs::remove_dir_all(&dir).unwrap();
    }
}
