use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, ErrorKind},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileTypeExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    time::Duration,
};

pub enum Launch {
    Primary,
    Forwarded,
}

pub fn start(open_picker: impl Fn() + Send + 'static) -> io::Result<Launch> {
    let dir = runtime_dir()?.join(crate::ID);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let Some(socket) = bind_or_reopen(&dir)? else {
        return Ok(Launch::Forwarded);
    };
    std::thread::Builder::new()
        .name("reopen-picker".into())
        .spawn(move || {
            loop {
                match socket.recv(&mut [0]) {
                    Ok(_) => open_picker(),
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(error) => {
                        eprintln!(
                            "Device Switcher could no longer receive picker requests: {error}"
                        );
                        std::process::exit(1);
                    }
                }
            }
        })?;
    Ok(Launch::Primary)
}

fn runtime_dir() -> io::Result<PathBuf> {
    let mut bytes = [0u8; libc::PATH_MAX as usize];
    // confstr includes the terminating NUL in its size and retains no pointer.
    let len = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_DIR,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
        )
    };
    if len <= 1 || len > bytes.len() {
        return Err(io::Error::other(
            "could not locate the Darwin user directory",
        ));
    }
    Ok(OsStr::from_bytes(&bytes[..len - 1]).into())
}

fn bind_or_reopen(dir: &Path) -> io::Result<Option<UnixDatagram>> {
    let directory = File::open(dir)?;
    directory.lock()?;
    let path = dir.join("picker.sock");
    match UnixDatagram::bind(&path) {
        Ok(socket) => return Ok(Some(socket)),
        Err(error) if error.kind() == ErrorKind::AddrInUse => {}
        Err(error) => return Err(error),
    }

    if !fs::symlink_metadata(&path)?.file_type().is_socket() {
        return Err(io::Error::other(
            "the picker socket path is occupied by another file",
        ));
    }
    let client = UnixDatagram::unbound()?;
    client.set_write_timeout(Some(Duration::from_secs(2)))?;
    match client.send_to(&[1], &path) {
        Ok(_) => Ok(None),
        Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
            // Every launcher holds the directory lock here, so none can unlink a new owner's socket.
            fs::remove_file(&path)?;
            UnixDatagram::bind(path).map(Some)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    #[test]
    fn concurrent_launches_choose_one_owner_and_queue_every_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let barrier = Barrier::new(4);
        let sockets: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        bind_or_reopen(dir.path()).unwrap()
                    })
                })
                .collect();
            threads
                .into_iter()
                .filter_map(|thread| thread.join().unwrap())
                .collect()
        });
        let [owner] = sockets.as_slice() else {
            panic!("expected exactly one owner")
        };
        owner.set_nonblocking(true).unwrap();
        for _ in 0..3 {
            let mut byte = [0];
            assert_eq!(owner.recv(&mut byte).unwrap(), 1);
            assert_eq!(byte, [1]);
        }
        assert_eq!(
            owner.recv(&mut [0]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
    }

    #[test]
    fn a_new_owner_recovers_a_socket_left_after_exit() {
        let dir = tempfile::tempdir().unwrap();
        drop(bind_or_reopen(dir.path()).unwrap().unwrap());
        assert!(bind_or_reopen(dir.path()).unwrap().is_some());
    }
}
