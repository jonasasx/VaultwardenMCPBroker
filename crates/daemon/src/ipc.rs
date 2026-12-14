//! The IPC transport: a named pipe with a DACL for the current user (Windows) or a 0600 Unix socket, and the
//! frame format (u32 LE length + JSON) shared by the daemon and its clients.

use std::io;
use std::path::PathBuf;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::sys;

/// Version of the IPC protocol.
pub const PROTOCOL_VERSION: u32 = 1;
/// Largest frame (bytes).
pub const MAX_FRAME: usize = 4 << 20;

/// A bidirectional byte stream.
pub trait IoStream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> IoStream for T {}

/// Who is on the other end of an accepted connection.
#[derive(Clone, Debug, Default)]
pub struct PeerInfo {
    /// Process id, when the OS tells.
    pub pid: Option<u32>,
    /// Full path of the process image, when known.
    pub image: Option<PathBuf>,
    /// The Windows session the client runs in (from the pipe, so it is known even when the process itself cannot
    /// be opened); `None` elsewhere.
    pub session: Option<u32>,
}

/// Reads one frame. `None` at a clean end of stream between frames.
///
/// # Errors
/// On a read error, a truncated frame or a frame above [`MAX_FRAME`].
pub async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut buf = Zeroizing::new(vec![0u8; n]);
    r.read_exact(&mut buf).await?;
    Ok(Some(buf))
}

/// Writes one frame in a single write.
///
/// # Errors
/// On a write error or a frame above [`MAX_FRAME`].
pub async fn write_frame<W: AsyncWrite + Unpin>(w: &mut W, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let n = u32::try_from(payload.len()).map_err(|_| io::Error::other("frame too large"))?;
    let mut buf = Zeroizing::new(Vec::with_capacity(payload.len() + 4));
    buf.extend_from_slice(&n.to_le_bytes());
    buf.extend_from_slice(payload);
    w.write_all(&buf).await?;
    w.flush().await
}

/// Accepts IPC connections.
pub struct Listener {
    #[cfg(windows)]
    name: String,
    #[cfg(windows)]
    next: tokio::net::windows::named_pipe::NamedPipeServer,
    #[cfg(unix)]
    inner: tokio::net::UnixListener,
}

impl Listener {
    /// Starts listening on `endpoint`.
    ///
    /// # Errors
    /// When the endpoint is taken by another process or cannot be created.
    pub fn bind(endpoint: &str) -> io::Result<Listener> {
        #[cfg(windows)]
        {
            let next = sys::create_pipe_server(endpoint, true)?;
            Ok(Listener {
                name: endpoint.to_string(),
                next,
            })
        }
        #[cfg(unix)]
        {
            let path = std::path::Path::new(endpoint);
            if let Some(dir) = path.parent() {
                prepare_socket_dir(dir)?;
            }
            if path.exists() {
                if std::os::unix::net::UnixStream::connect(path).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "endpoint is in use",
                    ));
                }
                std::fs::remove_file(path)?;
            }
            let inner = tokio::net::UnixListener::bind(path)?;
            sys::restrict_to_owner(path, false)?;
            Ok(Listener { inner })
        }
    }

    /// Waits for the next connection.
    ///
    /// # Errors
    /// When the endpoint fails.
    pub async fn accept(&mut self) -> io::Result<(Box<dyn IoStream>, PeerInfo)> {
        #[cfg(windows)]
        {
            self.next.connect().await?;
            let fresh = sys::create_pipe_server(&self.name, false)?;
            let conn = std::mem::replace(&mut self.next, fresh);
            let pid = sys::pipe_client_pid(&conn).ok();
            let image = pid.and_then(sys::process_image_path);
            let session = sys::pipe_client_session(&conn);
            Ok((
                Box::new(conn),
                PeerInfo {
                    pid,
                    image,
                    session,
                },
            ))
        }
        #[cfg(unix)]
        {
            let (s, _) = self.inner.accept().await?;
            let cred = s.peer_cred()?;
            let me = sys::current_user_sid()?;
            if cred.uid().to_string() != me {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "foreign user",
                ));
            }
            let pid = cred.pid().and_then(|p| u32::try_from(p).ok());
            let image = pid.and_then(sys::process_image_path);
            Ok((
                Box::new(s),
                PeerInfo {
                    pid,
                    image,
                    session: None,
                },
            ))
        }
    }
}

/// Returns when the endpoint of a listener that is gone is free again for a new one.
///
/// Dropping a Windows pipe server only asks the system to cancel its pending connect: the handle is closed when
/// the event loop has taken the completion, so the pipe outlives the drop by a moment that depends on the load,
/// and a daemon bound right after still finds the name taken. This waits for the fact that matters, the name
/// having no instance, and gives up after `LIMIT` so that a stop never hangs. A Unix socket is closed with the
/// drop and removed with its file: nothing to wait for.
pub async fn wait_endpoint_free(endpoint: &str) {
    #[cfg(windows)]
    {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
        let end = tokio::time::Instant::now() + LIMIT;
        while sys::pipe_exists(endpoint) && tokio::time::Instant::now() < end {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    }
    #[cfg(unix)]
    let _ = endpoint;
}

/// The directory of the socket: created for the user alone when it is missing, and when it exists it must belong
/// to the user (a directory of another user could be used to put a socket in the place of ours).
#[cfg(unix)]
fn prepare_socket_dir(dir: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    if !dir.exists() {
        crate::fsutil::ensure_private_dir(dir)?;
    }
    let owner = std::fs::metadata(dir)?.uid().to_string();
    if owner != sys::current_user_sid()? {
        return Err(io::Error::other(
            "the directory of the socket belongs to another user",
        ));
    }
    Ok(())
}

/// Connects to the daemon's endpoint.
///
/// # Errors
/// When nothing listens there.
pub async fn connect(endpoint: &str) -> io::Result<Box<dyn IoStream>> {
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;
        let mut tries = 0;
        loop {
            match ClientOptions::new().open(endpoint) {
                Ok(c) => return Ok(Box::new(c)),
                // ERROR_PIPE_BUSY: all instances are taken for a moment
                Err(e) if e.raw_os_error() == Some(231) && tries < 200 => {
                    tries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
    #[cfg(unix)]
    {
        Ok(Box::new(tokio::net::UnixStream::connect(endpoint).await?))
    }
}
