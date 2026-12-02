//! Single-instance guard. The first process holds an exclusive lock on a file and listens on a loopback port;
//! a later process finds the lock taken, sends `activate` to that port and exits.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

const LOCK_FILE: &str = "instance.lock";
const PORT_FILE: &str = "instance.port";
const ACTIVATE: &[u8] = b"activate\n";
const IO_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub enum Instance {
    /// This process is the only one; keep the guard alive for as long as it runs.
    Primary(PrimaryInstance),
    /// Another instance runs. `notified` tells whether it received the activation request.
    Existing { notified: bool },
}

#[derive(Debug)]
pub struct PrimaryInstance {
    _lock: File,
    listener: TcpListener,
}

/// Becomes the primary instance, or asks the running one to come to the front.
/// `dir` is a per-user directory such as the config directory.
pub fn acquire(dir: &Path) -> io::Result<Instance> {
    std::fs::create_dir_all(dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))?;
    match lock.try_lock() {
        Ok(()) => become_primary(dir, lock),
        Err(TryLockError::WouldBlock) => Ok(Instance::Existing {
            notified: notify_existing(dir).is_ok(),
        }),
        Err(TryLockError::Error(err)) => Err(err),
    }
}

fn become_primary(dir: &Path, lock: File) -> io::Result<Instance> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    std::fs::write(
        dir.join(PORT_FILE),
        listener.local_addr()?.port().to_string(),
    )?;
    Ok(Instance::Primary(PrimaryInstance {
        _lock: lock,
        listener,
    }))
}

fn notify_existing(dir: &Path) -> io::Result<()> {
    let port = std::fs::read_to_string(dir.join(PORT_FILE))?
        .trim()
        .parse::<u16>()
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, IO_TIMEOUT)?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    stream.write_all(ACTIVATE)
}

impl PrimaryInstance {
    /// Whether another launch asked this instance to come to the front since the last call. Never blocks.
    pub fn take_activation(&self) -> bool {
        let mut activated = false;
        while let Ok((stream, _)) = self.listener.accept() {
            activated |= read_activation(stream);
        }
        activated
    }
}

fn read_activation(mut stream: TcpStream) -> bool {
    let prepared = stream
        .set_nonblocking(false)
        .and_then(|()| stream.set_read_timeout(Some(IO_TIMEOUT)));
    let mut line = [0u8; ACTIVATE.len()];
    prepared.is_ok() && stream.read_exact(&mut line).is_ok() && line == ACTIVATE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary(instance: Instance) -> PrimaryInstance {
        match instance {
            Instance::Primary(primary) => primary,
            other => panic!("expected the primary instance, got {other:?}"),
        }
    }

    fn wait_for_activation(first: &PrimaryInstance) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            first.take_activation()
        })
    }

    #[test]
    fn the_second_launch_finds_the_first_and_activates_it() {
        let dir = tempfile::tempdir().unwrap();
        let first = primary(acquire(dir.path()).unwrap());
        assert!(!first.take_activation());
        let second = acquire(dir.path()).unwrap();
        assert!(matches!(second, Instance::Existing { notified: true }));
        assert!(wait_for_activation(&first));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!first.take_activation());
    }

    #[test]
    fn the_lock_is_free_again_after_the_primary_exits() {
        let dir = tempfile::tempdir().unwrap();
        drop(primary(acquire(dir.path()).unwrap()));
        primary(acquire(dir.path()).unwrap());
    }

    #[test]
    fn a_stray_connection_is_not_an_activation() {
        let dir = tempfile::tempdir().unwrap();
        let first = primary(acquire(dir.path()).unwrap());
        let port = first.listener.local_addr().unwrap().port();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.write_all(b"hello\n\n").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(!first.take_activation());
    }

    #[test]
    fn an_unreadable_port_file_still_reports_the_existing_instance() {
        let dir = tempfile::tempdir().unwrap();
        let _first = primary(acquire(dir.path()).unwrap());
        std::fs::write(dir.path().join(PORT_FILE), "not a port").unwrap();
        assert!(matches!(
            acquire(dir.path()).unwrap(),
            Instance::Existing { notified: false }
        ));
    }
}
