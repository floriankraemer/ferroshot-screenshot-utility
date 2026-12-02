//! Single-instance guard. The first process holds an exclusive lock on a file and listens on a private endpoint:
//! a Unix domain socket readable by its owner only, or on Windows a loopback port guarded by a random token.
//! A later process finds the lock taken, sends its command line to the endpoint and exits.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(not(unix))]
use loopback as transport;
#[cfg(unix)]
use unix_socket as transport;

use transport::{Listener, Stream};

const LOCK_FILE: &str = "instance.lock";
const IO_TIMEOUT: Duration = Duration::from_millis(500);
/// How long a connection may take to deliver its message before it is dropped.
const READ_DEADLINE: Duration = Duration::from_millis(500);
const MAX_ACCEPTS_PER_POLL: usize = 8;
const MAX_MESSAGE_BYTES: usize = 16 * 1024;
const CHUNK_BYTES: usize = 1024;

#[derive(Debug)]
pub enum Instance {
    /// This process is the only one; keep the guard alive for as long as it runs.
    Primary(PrimaryInstance),
    /// Another instance runs. `notified` tells whether it received the command line.
    Existing { notified: bool },
}

#[derive(Debug)]
pub struct PrimaryInstance {
    _lock: File,
    listener: Listener,
    pending: Vec<Pending>,
}

/// Becomes the primary instance, or hands `args` (the command line after the program name) to the running one.
/// `dir` is a per-user directory such as the config directory.
pub fn acquire(dir: &Path, args: &[String]) -> io::Result<Instance> {
    acquire_with_endpoint(dir, &endpoint_dir(dir), args)
}

/// Where the endpoint lives: the runtime directory of the user when there is one, else the config directory.
#[cfg(unix)]
fn endpoint_dir(config: &Path) -> PathBuf {
    unix_socket::runtime_dir(config, std::env::var_os("XDG_RUNTIME_DIR"))
}

#[cfg(not(unix))]
fn endpoint_dir(config: &Path) -> PathBuf {
    config.to_path_buf()
}

fn acquire_with_endpoint(dir: &Path, endpoint: &Path, args: &[String]) -> io::Result<Instance> {
    std::fs::create_dir_all(dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))?;
    match lock.try_lock() {
        Ok(()) => become_primary(endpoint, lock),
        Err(TryLockError::WouldBlock) => Ok(Instance::Existing {
            notified: notify_existing(endpoint, args).is_ok(),
        }),
        Err(TryLockError::Error(err)) => Err(err),
    }
}

fn become_primary(endpoint: &Path, lock: File) -> io::Result<Instance> {
    std::fs::create_dir_all(endpoint)?;
    Ok(Instance::Primary(PrimaryInstance {
        _lock: lock,
        listener: Listener::bind(endpoint)?,
        pending: Vec::new(),
    }))
}

fn notify_existing(endpoint: &Path, args: &[String]) -> io::Result<()> {
    let (mut stream, secret) = transport::connect(endpoint)?;
    stream.write_all(&encode(&secret, args))?;
    stream.shutdown(Shutdown::Write)
}

/// The secret on the first line, then one argument per line. The end of the stream ends the message.
fn encode(secret: &str, args: &[String]) -> Vec<u8> {
    let mut text = format!("{secret}\n");
    for arg in args.iter().filter(|arg| !arg.contains('\n')) {
        text.push_str(arg);
        text.push('\n');
    }
    text.into_bytes()
}

/// The arguments of a message that carries `secret`.
fn decode(secret: &str, bytes: &[u8]) -> Option<Vec<String>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    (lines.next()? == secret).then(|| lines.map(str::to_owned).collect())
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// More bytes may already be waiting.
    More,
    /// Nothing to read yet.
    Open,
    Complete,
    Dropped,
}

#[derive(Debug)]
struct Pending {
    stream: Stream,
    received: Vec<u8>,
    since: Instant,
}

impl Pending {
    fn new(stream: Stream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            received: Vec::new(),
            since: Instant::now(),
        })
    }

    fn advance(&mut self) -> Step {
        if self.since.elapsed() > READ_DEADLINE {
            return Step::Dropped;
        }
        loop {
            let step = self.read_chunk();
            if step != Step::More {
                return step;
            }
        }
    }

    fn read_chunk(&mut self) -> Step {
        let mut chunk = [0u8; CHUNK_BYTES];
        match self.stream.read(&mut chunk) {
            Ok(0) => Step::Complete,
            Ok(n) => self.take(&chunk[..n]),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => Step::Open,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => Step::More,
            Err(_) => Step::Dropped,
        }
    }

    fn take(&mut self, bytes: &[u8]) -> Step {
        self.received.extend_from_slice(bytes);
        if self.received.len() > MAX_MESSAGE_BYTES {
            return Step::Dropped;
        }
        Step::More
    }
}

impl PrimaryInstance {
    /// The command lines other launches handed over since the last call. Never blocks.
    pub fn take_activations(&mut self) -> Vec<Vec<String>> {
        for _ in 0..MAX_ACCEPTS_PER_POLL {
            let Some(connection) = self.next_connection() else {
                break;
            };
            self.pending.push(connection);
        }
        let mut messages = Vec::new();
        for mut connection in std::mem::take(&mut self.pending) {
            match connection.advance() {
                Step::Open | Step::More => self.pending.push(connection),
                Step::Complete => {
                    messages.extend(decode(self.listener.secret(), &connection.received));
                }
                Step::Dropped => {}
            }
        }
        messages
    }

    fn next_connection(&self) -> Option<Pending> {
        let stream = self
            .listener
            .accept()
            .inspect_err(|err| log::debug!("cannot accept a second launch: {err}"))
            .ok()??;
        Pending::new(stream)
            .inspect_err(|err| log::debug!("cannot read a second launch: {err}"))
            .ok()
    }
}

#[cfg(unix)]
mod unix_socket {
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    use super::IO_TIMEOUT;

    const SOCKET_FILE: &str = "instance.sock";
    const OWNER_ONLY: u32 = 0o600;

    pub type Stream = UnixStream;

    pub fn runtime_dir(config: &Path, runtime: Option<std::ffi::OsString>) -> PathBuf {
        runtime
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute() && dir.is_dir())
            .unwrap_or_else(|| config.to_path_buf())
    }

    #[derive(Debug)]
    pub struct Listener {
        socket: UnixListener,
    }

    impl Listener {
        /// The lock is held, so a socket file that is still there belongs to a process that died.
        pub fn bind(dir: &Path) -> io::Result<Self> {
            let path = dir.join(SOCKET_FILE);
            match std::fs::remove_file(&path) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
                _ => {}
            }
            let socket = UnixListener::bind(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(OWNER_ONLY))?;
            socket.set_nonblocking(true)?;
            Ok(Self { socket })
        }

        pub fn accept(&self) -> io::Result<Option<Stream>> {
            match self.socket.accept() {
                Ok((stream, _)) => Ok(Some(stream)),
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(err) => Err(err),
            }
        }

        /// The file mode already keeps other users out.
        pub fn secret(&self) -> &str {
            ""
        }
    }

    /// The stream and the secret to open the message with.
    pub fn connect(dir: &Path) -> io::Result<(Stream, String)> {
        let stream = UnixStream::connect(dir.join(SOCKET_FILE))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        Ok((stream, String::new()))
    }

    #[cfg(test)]
    pub fn socket_path(dir: &Path) -> PathBuf {
        dir.join(SOCKET_FILE)
    }
}

#[cfg(any(not(unix), test))]
mod loopback {
    use std::hash::{BuildHasher, Hasher, RandomState};
    use std::io::{self, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::path::Path;

    use super::IO_TIMEOUT;

    pub const ENDPOINT_FILE: &str = "instance.port";

    pub type Stream = TcpStream;

    #[derive(Debug)]
    pub struct Listener {
        socket: TcpListener,
        secret: String,
    }

    impl Listener {
        /// Publishes the port and a random token in a file only the owner can read.
        pub fn bind(dir: &Path) -> io::Result<Self> {
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            socket.set_nonblocking(true)?;
            let secret = random_token();
            let port = socket.local_addr()?.port();
            let mut file = private_file(&dir.join(ENDPOINT_FILE))?;
            write!(file, "{port}\n{secret}\n")?;
            Ok(Self { socket, secret })
        }

        pub fn accept(&self) -> io::Result<Option<Stream>> {
            match self.socket.accept() {
                Ok((stream, _)) => Ok(Some(stream)),
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(err) => Err(err),
            }
        }

        pub fn secret(&self) -> &str {
            &self.secret
        }
    }

    pub fn connect(dir: &Path) -> io::Result<(Stream, String)> {
        let text = std::fs::read_to_string(dir.join(ENDPOINT_FILE))?;
        let invalid = |reason: &str| io::Error::new(io::ErrorKind::InvalidData, reason.to_owned());
        let mut lines = text.lines();
        let port = lines
            .next()
            .and_then(|line| line.trim().parse::<u16>().ok())
            .ok_or_else(|| invalid("no port"))?;
        let secret = lines.next().ok_or_else(|| invalid("no token"))?;
        let stream =
            TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), IO_TIMEOUT)?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        Ok((stream, secret.to_owned()))
    }

    /// 128 bits from the randomly seeded hasher state of the standard library.
    fn random_token() -> String {
        (0..2)
            .map(|_| format!("{:016x}", RandomState::new().build_hasher().finish()))
            .collect()
    }

    fn private_file(path: &Path) -> io::Result<std::fs::File> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(path)
    }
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

    fn acquire_here(dir: &Path, args: &[String]) -> io::Result<Instance> {
        acquire_with_endpoint(dir, dir, args)
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    fn wait_for_activations(first: &mut PrimaryInstance) -> Vec<Vec<String>> {
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(5));
            let messages = first.take_activations();
            if !messages.is_empty() {
                return messages;
            }
        }
        Vec::new()
    }

    #[test]
    fn the_second_launch_hands_its_arguments_to_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = primary(acquire_here(dir.path(), &[]).unwrap());
        assert!(first.take_activations().is_empty());
        let second = acquire_here(dir.path(), &args(&["--region", "-d", "3"])).unwrap();
        assert!(matches!(second, Instance::Existing { notified: true }));
        assert_eq!(
            wait_for_activations(&mut first),
            vec![args(&["--region", "-d", "3"])]
        );
        std::thread::sleep(Duration::from_millis(50));
        assert!(first.take_activations().is_empty());
    }

    #[test]
    fn a_launch_without_arguments_is_still_an_activation() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = primary(acquire_here(dir.path(), &[]).unwrap());
        acquire_here(dir.path(), &[]).unwrap();
        assert_eq!(wait_for_activations(&mut first), vec![Vec::<String>::new()]);
    }

    #[test]
    fn the_lock_is_free_again_after_the_primary_exits() {
        let dir = tempfile::tempdir().unwrap();
        drop(primary(acquire_here(dir.path(), &[]).unwrap()));
        primary(acquire_here(dir.path(), &[]).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let _first = primary(acquire_here(dir.path(), &[]).unwrap());
        let mode = std::fs::metadata(unix_socket::socket_path(dir.path()))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn the_runtime_directory_is_preferred_when_it_exists() {
        let (config, runtime) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let wanted = Some(runtime.path().as_os_str().to_owned());
        assert_eq!(
            unix_socket::runtime_dir(config.path(), wanted),
            runtime.path()
        );
        let missing = Some(runtime.path().join("gone").into_os_string());
        assert_eq!(
            unix_socket::runtime_dir(config.path(), missing),
            config.path()
        );
        assert_eq!(unix_socket::runtime_dir(config.path(), None), config.path());
        assert_eq!(
            unix_socket::runtime_dir(config.path(), Some("relative".into())),
            config.path()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_stray_connection_is_not_an_activation() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = primary(acquire_here(dir.path(), &[]).unwrap());
        let (mut stream, _) = transport::connect(dir.path()).unwrap();
        stream.write_all(b"hello\n--region\n").unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(first.take_activations().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_connection_that_never_finishes_is_dropped_without_blocking() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = primary(acquire_here(dir.path(), &[]).unwrap());
        let (_silent, _) = transport::connect(dir.path()).unwrap();
        let started = Instant::now();
        assert!(first.take_activations().is_empty());
        assert!(started.elapsed() < READ_DEADLINE);
        assert_eq!(first.pending.len(), 1);
        std::thread::sleep(READ_DEADLINE + Duration::from_millis(50));
        assert!(first.take_activations().is_empty());
        assert!(first.pending.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_flood_of_connections_is_taken_in_batches() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = primary(acquire_here(dir.path(), &[]).unwrap());
        let sent = MAX_ACCEPTS_PER_POLL + 4;
        for _ in 0..sent {
            notify_existing(dir.path(), &args(&["-f"])).unwrap();
        }
        assert_eq!(first.take_activations().len(), MAX_ACCEPTS_PER_POLL);
        assert_eq!(first.take_activations().len(), sent - MAX_ACCEPTS_PER_POLL);
    }

    #[test]
    fn a_message_needs_the_right_secret() {
        let message = encode("s3cret", &args(&["-f", "bad\narg"]));
        assert_eq!(decode("s3cret", &message), Some(args(&["-f"])));
        assert_eq!(decode("other", &message), None);
        assert_eq!(decode("", b""), None);
        assert_eq!(decode("", &[0xff, 0xfe]), None);
    }

    #[test]
    fn the_loopback_endpoint_carries_a_token_only_the_owner_can_read() {
        let dir = tempfile::tempdir().unwrap();
        let listener = loopback::Listener::bind(dir.path()).unwrap();
        assert_eq!(listener.secret().len(), 32);
        let (mut stream, secret) = loopback::connect(dir.path()).unwrap();
        assert_eq!(secret, listener.secret());
        stream.write_all(&encode(&secret, &args(&["-a"]))).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        let mut accepted = (0..200)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(5));
                listener.accept().unwrap()
            })
            .unwrap();
        accepted.set_nonblocking(false).unwrap();
        let mut bytes = Vec::new();
        accepted.read_to_end(&mut bytes).unwrap();
        assert_eq!(decode(listener.secret(), &bytes), Some(args(&["-a"])));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = dir.path().join(loopback::ENDPOINT_FILE);
            assert_eq!(
                std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn an_unreadable_endpoint_file_still_reports_the_existing_instance() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(loopback::ENDPOINT_FILE), "not a port").unwrap();
        assert!(loopback::connect(dir.path()).is_err());
    }
}
