//! Loopback-only HTTP and WebSocket hosting for the Vastu viewer.

mod watcher;

pub use watcher::Watcher;

use std::io::{self, Cursor, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, SyncSender, TryRecvError},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tungstenite::{Message, protocol::WebSocketConfig};
use vastu_viewer::{ViewerScene, WebAssets, decode_scene, encode_with_textures};

const MAX_CLIENTS: usize = 64;
const MAX_REQUEST: usize = 8192;
const MAX_PENDING: usize = 8;
const WAIT: Duration = Duration::from_millis(30);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// Local server settings.
#[derive(Clone, Copy, Debug, Default)]
pub struct ServeOptions {
    /// Requested port. Port zero asks the OS to select an available port.
    pub port: u16,
}

/// Failures starting, updating or stopping the server or watcher.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Local network or thread error.
    #[error("E-SERVE-IO at {0}: {1}. Check local port availability and system resources.")]
    Io(&'static str, #[source] io::Error),
    /// Invalid viewer data or missing browser build.
    #[error(transparent)]
    Viewer(#[from] vastu_viewer::Error),
    /// An unexpected panic stopped a worker.
    #[error("E-SERVE-THREAD at {0}: worker panicked. Restart the local viewer.")]
    Worker(&'static str),
    /// A watched path could not be inspected.
    #[error("E-WATCH-IO at {0}: {1}. Check file permissions and parent directories.")]
    Watch(std::path::PathBuf, #[source] io::Error),
    /// The watcher was configured without paths.
    #[error(
        "E-WATCH-PATH at watcher: no paths supplied. Provide at least one world or asset path."
    )]
    NoPaths,
}

enum Update {
    Patch { revision: u64, bytes: Vec<u8> },
    Diagnostics(Option<String>),
    Reload,
}

struct State {
    scene: ViewerScene,
    snapshot: Option<Arc<Vec<u8>>>,
    revision: u64,
    diagnostics: Option<String>,
    clients: Vec<(u64, SyncSender<Arc<Update>>)>,
    next_client: u64,
}

impl State {
    fn broadcast(&mut self, update: Update) {
        let update = Arc::new(update);
        self.clients
            .retain(|(_, client)| client.try_send(update.clone()).is_ok());
    }
}

struct Shared {
    stopping: AtomicBool,
    state: Mutex<State>,
    assets: WebAssets,
    page: String,
    host: String,
    url: String,
}

/// A running loopback server. Dropping the handle also stops its worker threads.
pub struct ServerHandle {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl ServerHandle {
    /// The viewer URL on 127.0.0.1.
    pub fn url(&self) -> &str {
        &self.shared.url
    }

    /// Validate a patch, advance the served scene and broadcast the unchanged frame bytes.
    ///
    /// A client that cannot keep up is disconnected. Reloading gets the latest snapshot.
    pub fn push_patch(&self, bytes: impl Into<Vec<u8>>) -> Result<(), Error> {
        let bytes = bytes.into();
        let mut state = self
            .shared
            .state
            .lock()
            .map_err(|_| Error::Worker("scene state"))?;
        state.scene.apply_patch(&bytes)?;
        state.snapshot = None;
        state.revision += 1;
        let revision = state.revision;
        state.broadcast(Update::Patch { revision, bytes });
        Ok(())
    }

    /// Publish a plain-text build error overlay. Pass `None` to clear it.
    /// Newly connected clients also receive an active overlay.
    pub fn push_diagnostics(&self, message: Option<String>) -> Result<(), Error> {
        let mut state = self
            .shared
            .state
            .lock()
            .map_err(|_| Error::Worker("scene state"))?;
        if message != state.diagnostics {
            state.diagnostics = message.clone();
            state.broadcast(Update::Diagnostics(message));
        }
        Ok(())
    }

    /// Replace the snapshot and tell clients to reload it.
    ///
    /// Use this for world metadata that cannot be represented in VSPT.
    pub fn replace_scene(&self, bytes: Vec<u8>) -> Result<(), Error> {
        let scene = decode_scene(&bytes)?;
        let mut state = self
            .shared
            .state
            .lock()
            .map_err(|_| Error::Worker("scene state"))?;
        state.scene = scene;
        state.snapshot = Some(Arc::new(bytes));
        state.revision += 1;
        state.broadcast(Update::Reload);
        Ok(())
    }

    /// Stop accepting clients, close connections and join the server thread.
    pub fn shutdown(mut self) -> Result<(), Error> {
        self.stop()
    }

    fn stop(&mut self) -> Result<(), Error> {
        self.shared.stopping.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| Error::Worker("server"))?;
        }
        Ok(())
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("{error}");
        }
    }
}

/// Validate and serve a VSCN scene and browser resources on IPv4 loopback only.
pub fn serve(scene_bytes: impl Into<Vec<u8>>, opts: ServeOptions) -> Result<ServerHandle, Error> {
    let scene_bytes = scene_bytes.into();
    let scene = decode_scene(&scene_bytes)?;
    let assets = WebAssets::embedded()?;
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, opts.port))
        .map_err(|e| Error::Io("127.0.0.1 bind", e))?;
    let host = listener
        .local_addr()
        .map_err(|e| Error::Io("local address", e))?
        .to_string();
    listener
        .set_nonblocking(true)
        .map_err(|e| Error::Io("listener mode", e))?;
    let shared = Arc::new(Shared {
        stopping: AtomicBool::new(false),
        state: Mutex::new(State {
            scene,
            snapshot: Some(Arc::new(scene_bytes)),
            revision: 0,
            diagnostics: None,
            clients: Vec::new(),
            next_client: 0,
        }),
        assets,
        page: WebAssets::served_page(),
        url: format!("http://{host}"),
        host,
    });
    let state = shared.clone();
    let worker = thread::Builder::new()
        .name("vastu-serve".into())
        .spawn(move || accept_loop(listener, &state))
        .map_err(|e| Error::Io("server thread", e))?;
    Ok(ServerHandle {
        shared,
        worker: Some(worker),
    })
}

fn accept_loop(listener: TcpListener, shared: &Arc<Shared>) {
    let mut clients: Vec<JoinHandle<()>> = Vec::new();
    while !shared.stopping.load(Ordering::Acquire) {
        let mut index = 0;
        while index < clients.len() {
            if clients[index].is_finished() {
                if clients.swap_remove(index).join().is_err() {
                    eprintln!("{}", Error::Worker("client"));
                }
            } else {
                index += 1;
            }
        }
        match listener.accept() {
            Ok((stream, _)) if clients.len() < MAX_CLIENTS => {
                let shared = shared.clone();
                match thread::Builder::new().name("vastu-viewer-client".into()).spawn(move || {
                    if let Err(error) = connection(stream, &shared) {
                        eprintln!("W-SERVE-CLIENT at loopback: {error}. Reload the viewer to reconnect.");
                    }
                }) {
                    Ok(worker) => clients.push(worker),
                    Err(error) => eprintln!("{}", Error::Io("client thread", error)),
                }
            }
            Ok(_) | Err(_) if clients.len() >= MAX_CLIENTS => thread::sleep(WAIT),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(WAIT),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                eprintln!("{}", Error::Io("accept", e));
                shared.stopping.store(true, Ordering::Release);
            }
            Ok(_) => {}
        }
    }
    for client in clients {
        if client.join().is_err() {
            eprintln!("{}", Error::Worker("client"));
        }
    }
}

type ConnectionResult = Result<(), Box<dyn std::error::Error>>;

fn connection(mut stream: TcpStream, shared: &Shared) -> ConnectionResult {
    // On macOS and the BSDs an accepted socket inherits O_NONBLOCK from the
    // listener; large responses would then fail with WouldBlock part-way.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    stream.set_nodelay(true)?;
    let Some(raw) = read_request(&mut stream, &shared.stopping)? else {
        return Ok(());
    };
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut request = httparse::Request::new(&mut headers);
    if !matches!(request.parse(&raw), Ok(httparse::Status::Complete(_))) {
        return respond(
            &mut stream,
            "400 Bad Request",
            "text/plain",
            &[],
            b"Invalid request",
        );
    }
    let header = |name: &str| {
        request
            .headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value)
    };
    if header("host") != Some(shared.host.as_bytes())
        || header("origin").is_some_and(|value| value != shared.url.as_bytes())
    {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            &[],
            b"Loopback viewer origin required",
        );
    }
    if request.method != Some("GET") {
        return respond(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            &[("Allow", "GET")],
            b"GET required",
        );
    }
    match request.path {
        Some("/") => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &[],
            shared.page.as_bytes(),
        ),
        Some("/viewer.js") => respond(
            &mut stream,
            "200 OK",
            "text/javascript; charset=utf-8",
            &[],
            shared.assets.js.as_bytes(),
        ),
        Some("/viewer_bg.wasm") => respond(
            &mut stream,
            "200 OK",
            "application/wasm",
            &[("Content-Encoding", "gzip")],
            shared.assets.wasm_gzip,
        ),
        Some("/scene.vscn") => {
            let (snapshot, revision) = snapshot(shared)?;
            respond(
                &mut stream,
                "200 OK",
                "application/octet-stream",
                &[("X-Vastu-Revision", &revision.to_string())],
                &snapshot,
            )
        }
        Some(path @ ("/ws" | "/ws?sync=1")) => {
            let sync = path.ends_with("?sync=1");
            websocket(stream, raw, shared, sync)
        }
        _ => respond(
            &mut stream,
            "404 Not Found",
            "text/plain",
            &[],
            b"Viewer resource not found",
        ),
    }
}

fn snapshot(shared: &Shared) -> Result<(Arc<Vec<u8>>, u64), Error> {
    let mut state = shared
        .state
        .lock()
        .map_err(|_| Error::Worker("scene state"))?;
    if state.snapshot.is_none() {
        state.snapshot = Some(Arc::new(encode_with_textures(
            &state.scene.scene,
            &state.scene.textures,
        )?));
    }
    Ok((state.snapshot.as_ref().unwrap().clone(), state.revision))
}

fn read_request(stream: &mut TcpStream, stopping: &AtomicBool) -> io::Result<Option<Vec<u8>>> {
    let mut result = Vec::new();
    let start = Instant::now();
    let mut read = [0; 1024];
    loop {
        if stopping.load(Ordering::Acquire) {
            return Ok(None);
        }
        if start.elapsed() > WRITE_TIMEOUT || result.len() >= MAX_REQUEST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request header exceeds time or byte limit",
            ));
        }
        match stream.read(&mut read) {
            Ok(0) => return Ok(None),
            Ok(n) => result.extend_from_slice(&read[..n]),
            Err(e) if retryable(&e) => continue,
            Err(e) => return Err(e),
        }
        if result.windows(4).any(|w| w == b"\r\n\r\n") {
            return Ok(Some(result));
        }
    }
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> ConnectionResult {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n",
        body.len()
    )?;
    for (name, value) in headers {
        write!(stream, "{name}: {value}\r\n")?;
    }
    stream.write_all(b"\r\n")?;
    stream.write_all(body)?;
    Ok(())
}

struct PrefixedStream {
    prefix: Cursor<Vec<u8>>,
    stream: TcpStream,
}

impl Read for PrefixedStream {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self.prefix.read(bytes)? {
            0 => self.stream.read(bytes),
            n => Ok(n),
        }
    }
}

impl Write for PrefixedStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn websocket(stream: TcpStream, prefix: Vec<u8>, shared: &Shared, sync: bool) -> ConnectionResult {
    let config = WebSocketConfig::default()
        .max_message_size(Some(1024))
        .max_frame_size(Some(1024));
    let (sender, receiver) = mpsc::sync_channel(MAX_PENDING);
    // Register before the client can receive the upgrade and request its snapshot.
    let (id, diagnostics) = {
        let mut state = shared
            .state
            .lock()
            .map_err(|_| Error::Worker("scene state"))?;
        let id = state.next_client;
        state.next_client += 1;
        state.clients.push((id, sender));
        (id, state.diagnostics.clone())
    };
    let guard = Subscription { shared, id };
    let mut socket = tungstenite::accept_with_config(
        PrefixedStream {
            prefix: Cursor::new(prefix),
            stream,
        },
        Some(config),
    )?;
    if let Some(message) = diagnostics {
        socket.send(diagnostics_message(Some(&message)))?;
    }
    while !shared.stopping.load(Ordering::Acquire) {
        loop {
            match receiver.try_recv() {
                Ok(update) => match update.as_ref() {
                    Update::Patch { revision, bytes } => {
                        if sync {
                            socket.send(Message::Text(revision.to_string().into()))?;
                        }
                        socket.send(Message::Binary(bytes.clone().into()))?;
                    }
                    Update::Diagnostics(message) => {
                        socket.send(diagnostics_message(message.as_deref()))?;
                    }
                    Update::Reload => socket.send(Message::Text("reload".into()))?,
                },
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        match socket.read() {
            Ok(Message::Close(_)) => {
                return match socket.flush() {
                    Ok(()) | Err(tungstenite::Error::ConnectionClosed) => Ok(()),
                    Err(error) => Err(error.into()),
                };
            }
            Ok(Message::Ping(_)) => socket.flush()?,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if retryable(&e) => {}
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
    }
    socket.close(None)?;
    drop(guard);
    Ok(())
}

fn diagnostics_message(message: Option<&str>) -> Message {
    Message::Text(format!("diagnostics:{}", message.unwrap_or_default()).into())
}

struct Subscription<'a> {
    shared: &'a Shared,
    id: u64,
}

impl Drop for Subscription<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.clients.retain(|(id, _)| *id != self.id);
        }
    }
}

fn retryable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}
