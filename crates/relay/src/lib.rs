//! Room relay: owns the room's queue and playhead, and answers clock probes.
//!
//! Protocol 3 moved the queue and the playhead here, so that any peer may
//! command the room without two of them fighting over one timeline. Every
//! mutation arrives as a [`Command`], is applied in one place, and goes back out
//! to everybody — including its sender — as the new truth.
//!
//! The relay still knows nothing about Yandex. It has no token and cannot
//! resolve a track, so a client always hands it ready-made [`TrackRef`]s. That
//! is also why an endless station needs a *feeder*: one peer claims the station
//! and keeps pushing batches in. If that peer leaves, the claim is dropped and
//! the queue simply plays itself out.
//!
//! Protocol 4 added one more thing it brokers but never carries: which peer can
//! serve which cached track over the local network. Only the availability map
//! passes through here — the audio goes straight from peer to peer, so hosting a
//! room from a phone does not mean shovelling every track through it.
//!
//! What restarting the relay costs, now that it holds state: the room's queue
//! and position are lost, and peers reconnect to an empty room. Clock probes and
//! room membership recover on their own, as before.
//!
//! This is a library so a player can host a room inside its own process (see
//! [`bind`]) rather than requiring a separate `ymsync-relay`. That is also what
//! makes offline listening work: a machine with no internet hosts a room on
//! itself, so the queue and the playhead have an authority again and nothing in
//! the client has to change.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};
use ymsync_proto::discovery::{DISCOVERY_PORT, Discovery, MAX_DATAGRAM, MAX_ROOMS_IN_REPLY, RoomBrief};
use ymsync_room::*;
use ymsync_proto::{
    ClientMsg, PROTOCOL_VERSION, ServerMsg, secret_eq, unix_ms,
};

/// A client that says nothing at all for this long is assumed dead. Every peer
/// probes the clock every few seconds, so this only trips on one that vanished
/// without closing the socket — a phone leaving Wi-Fi, or an app killed. Keep it
/// short: until it fires, that peer still counts as present and may still hold
/// the station claim.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a fresh connection has to send its `hello`.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

/// How often the relay looks for a track that has played out.
///
/// One shared ticker rather than a timer per room: a room's deadline changes on
/// every pause, seek and skip, and cancelling-and-respawning a timer each time
/// is a lifecycle bug waiting to happen. The cost is that a track change lands
/// up to this late — well inside the correction threshold, and identical for
/// every peer, since they all take the new anchor from the same snapshot.
const ADVANCE_TICK: Duration = Duration::from_millis(100);

/// How long a room with nobody in it keeps its queue.
///
/// Long enough that stepping out and coming back finds the music where you left
/// it, short enough that abandoned rooms cannot pile up in memory for ever.
const EMPTY_ROOM_TTL: Duration = Duration::from_secs(12 * 60 * 60);

type WsStream = tokio_tungstenite::WebSocketStream<TcpStream>;
type WsRead = futures_util::stream::SplitStream<WsStream>;

/// A running relay.
///
/// Dropping it stops listening and drops every connection, so a front end can
/// tie hosting to the lifetime of a single value.
pub struct Server {
    local_addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    accept: Option<JoinHandle<()>>,
    ticker: Option<JoinHandle<()>>,
    /// Answers discovery broadcasts. Absent when discovery is off, or when the
    /// well-known UDP port was already taken.
    beacon: Option<JoinHandle<()>>,
}

impl Server {
    /// The address actually bound. Worth reading even when the caller named one:
    /// port 0 asks the OS to pick, which is how an embedded relay stays out of
    /// the way of whatever else is already on the machine.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Whether this relay answers «кто держит комнаты» broadcasts.
    pub fn discoverable(&self) -> bool {
        self.beacon.is_some()
    }

    /// Stops listening and drops every peer, waiting for the tasks to finish.
    pub async fn stop(&mut self) {
        // The connections are told first: one that notices here closes its
        // socket, rather than having it severed underneath it.
        let _ = self.shutdown.send(true);
        for task in [self.accept.take(), self.ticker.take(), self.beacon.take()]
            .into_iter()
            .flatten()
        {
            task.abort();
            let _ = task.await;
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
        for task in [
            self.accept.as_ref(),
            self.ticker.as_ref(),
            self.beacon.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            task.abort();
        }
    }
}

/// Binds a relay and serves it in the background.
///
/// `bind_addr` is the usual `host:port`; port 0 asks the OS for a free one,
/// which [`Server::local_addr`] then reports.
///
/// Answers discovery broadcasts as well — see [`bind_with`] to turn that off.
pub async fn bind(bind_addr: &str, token: impl Into<String>) -> Result<Server> {
    bind_with(bind_addr, token, true).await
}

/// [`bind`], with a say over discovery.
///
/// Turning it off leaves the room reachable for anyone told its address by hand,
/// and invisible to `ymsync rooms`.
pub async fn bind_with(
    bind_addr: &str,
    token: impl Into<String>,
    discoverable: bool,
) -> Result<Server> {
    let token = token.into();
    if token.trim().is_empty() {
        bail!(
            "не задан токен комнаты: без общего секрета релей не поднимается, \
             иначе в комнату войдёт кто угодно из сети"
        );
    }

    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("cannot listen on {bind_addr}"))?;
    let local_addr = listener
        .local_addr()
        .context("reading the relay's own address")?;
    info!(bind = %local_addr, protocol = PROTOCOL_VERSION, "relay listening");

    let (shutdown, shutdown_rx) = watch::channel(false);
    let rooms: Rooms = Arc::new(Mutex::new(HashMap::new()));

    let beacon = if discoverable {
        start_beacon(local_addr, Arc::clone(&rooms), shutdown_rx.clone()).await
    } else {
        None
    };

    let ticker = tokio::spawn(advance_ended_tracks(
        Arc::clone(&rooms),
        shutdown_rx.clone(),
    ));
    let accept = tokio::spawn(accept_loop(listener, Arc::new(token), rooms, shutdown_rx));

    Ok(Server {
        local_addr,
        shutdown,
        accept: Some(accept),
        ticker: Some(ticker),
        beacon,
    })
}

/// Brings up the discovery responder, or explains why it stayed down.
///
/// Never fatal. A relay that cannot be found is still a relay, and the two ways
/// this fails are both ordinary: the well-known UDP port already belongs to
/// another relay on this machine, or the room is bound to loopback and there is
/// nobody out there to answer.
async fn start_beacon(
    local_addr: SocketAddr,
    rooms: Rooms,
    shutdown: watch::Receiver<bool>,
) -> Option<JoinHandle<()>> {
    if local_addr.ip().is_loopback() {
        info!(
            "комната привязана к loopback — обнаружение выключено: снаружи к ней \
             всё равно не подключиться"
        );
        return None;
    }

    match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).await {
        Ok(socket) => {
            info!(port = DISCOVERY_PORT, "answering discovery broadcasts");
            Some(tokio::spawn(answer_discovery(
                socket,
                local_addr.port(),
                instance_id(),
                rooms,
                shutdown,
            )))
        }
        Err(err) => {
            warn!(
                port = DISCOVERY_PORT,
                "обнаружение выключено, порт занят (обычно — другим релеем на этой \
                 машине): {err}"
            );
            None
        }
    }
}

/// Identifies this relay process in its discovery answers.
///
/// Built from the process id and the moment of asking rather than from a random
/// generator, which would mean a dependency for something that only has to be
/// unlikely to collide on one local network. Two relays on one machine differ by
/// pid; two on different machines differ by start time.
fn instance_id() -> u64 {
    ((std::process::id() as u64) << 32) ^ (unix_ms() as u64 & 0xffff_ffff)
}

/// Tells anyone who asks which rooms this relay holds.
///
/// The answer carries names and listener counts and nothing else — see
/// [`ymsync_proto::discovery`] for what that deliberately leaves out.
async fn answer_discovery(
    socket: UdpSocket,
    tcp_port: u16,
    id: u64,
    rooms: Rooms,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut buffer = vec![0u8; MAX_DATAGRAM];
    loop {
        let (len, from) = tokio::select! {
            received = socket.recv_from(&mut buffer) => match received {
                Ok(pair) => pair,
                // A datagram nobody was listening for can fail the *next* recv on
                // Windows (ICMP port unreachable surfaces as an error on the
                // socket). Carrying on is right: the socket is still usable.
                Err(err) => {
                    debug!(%err, "discovery socket hiccup");
                    continue;
                }
            },
            _ = shutdown.changed() => return,
        };

        match serde_json::from_slice::<Discovery>(&buffer[..len]) {
            Ok(Discovery::Query { protocol }) => {
                debug!(%from, protocol, "discovery query");
                let list = room_list(&rooms).await;
                let named = list.len();
                let reply = encode_discovery(&Discovery::Rooms {
                    protocol: PROTOCOL_VERSION,
                    id,
                    port: tcp_port,
                    rooms: list,
                });
                match socket.send_to(&reply, from).await {
                    Ok(sent) => debug!(%from, rooms = named, bytes = sent, "answered discovery"),
                    Err(err) => debug!(%from, %err, "cannot answer discovery"),
                }
            }
            // Our own answer, seen because a client on this machine broadcast the
            // question; or somebody else's traffic on the same port.
            Ok(Discovery::Rooms { .. }) => {}
            Err(err) => debug!(%from, %err, "undecodable discovery datagram"),
        }
    }
}

/// The rooms this relay is willing to name, sorted so that two consecutive
/// answers to the same question look identical.
async fn room_list(rooms: &Rooms) -> Vec<RoomBrief> {
    let guard = rooms.lock().await;
    let mut list: Vec<RoomBrief> = guard
        .iter()
        .map(|(name, room)| RoomBrief {
            name: name.clone(),
            listeners: room.peers.len(),
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list.truncate(MAX_ROOMS_IN_REPLY);
    list
}

fn encode_discovery(msg: &Discovery) -> Vec<u8> {
    serde_json::to_vec(msg).unwrap_or_else(|_| b"{}".to_vec())
}

async fn accept_loop(
    listener: TcpListener,
    token: Arc<String>,
    rooms: Rooms,
    shutdown: watch::Receiver<bool>,
) {
    let next_id = AtomicU64::new(1);
    let carrier = Arc::new(Carrier::default());
    loop {
        let (stream, addr) = match listener.accept().await {
            Ok(pair) => pair,
            Err(err) => {
                warn!(%err, "accept failed");
                continue;
            }
        };
        let id = next_id.fetch_add(1, Ordering::Relaxed);
        let rooms = Arc::clone(&rooms);
        let token = Arc::clone(&token);
        let carrier = Arc::clone(&carrier);
        let mut shutdown = shutdown.clone();
        tokio::spawn(async move {
            // A connection would outlive the accept loop, so each one watches
            // for the shutdown itself.
            let served = tokio::select! {
                result = serve(stream, addr, id, rooms, token, carrier) => result,
                _ = shutdown.changed() => Ok(()),
            };
            if let Err(err) = served {
                debug!(peer = id, %addr, %err, "connection closed");
            }
        });
    }
}


/// A room as the relay holds it: frames go to the socket's writer task.
type Room = ymsync_room::Room<Tx>;
type Rooms = Arc<Mutex<HashMap<String, Room>>>;

/// The channel to one connection's writer.
#[derive(Clone)]
struct Tx(mpsc::UnboundedSender<Message>);

impl ymsync_room::Outbox for Tx {
    fn send(&self, msg: &ServerMsg) {
        let _ = self.0.send(encode(msg));
    }
}

/// Moves every room on when its current track has played out, and forgets rooms
/// that have stood empty for too long. See [`ADVANCE_TICK`] for why this is one
/// shared ticker.
async fn advance_ended_tracks(rooms: Rooms, mut shutdown: watch::Receiver<bool>) {
    let mut ticker = tokio::time::interval(ADVANCE_TICK);
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            _ = shutdown.changed() => return,
        }
        let now = unix_ms();
        let mut guard = rooms.lock().await;
        for room in guard.values_mut() {
            room.tick(now);
        }
        guard.retain(|name, room| {
            let expired = room
                .empty_since_ms
                .is_some_and(|since| now - since >= EMPTY_ROOM_TTL.as_millis() as i64);
            if expired {
                info!(room = %name, "empty for too long; forgetting its queue");
            }
            !expired
        });
    }
}

async fn serve(
    stream: TcpStream,
    addr: SocketAddr,
    id: u64,
    rooms: Rooms,
    token: Arc<String>,
    carrier: Arc<Carrier>,
) -> Result<()> {
    // Nagle would add tens of milliseconds to the small, latency-critical state
    // and clock frames.
    let _ = stream.set_nodelay(true);

    // A plain request for a track, rather than a player arriving.
    if let Some(head) = peek_head(&stream).await
        && !head.upgrade
    {
        if head.method == "GET" && head.path == "/invite" {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut stream = stream;
            stream.read_exact(&mut vec![0; head.len]).await?;
            let page = ymsync_room::INVITE_PAGE;
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
                 Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                page.len()
            );
            stream.write_all(headers.as_bytes()).await?;
            stream.write_all(page.as_bytes()).await?;
            stream.shutdown().await?;
            return Ok(());
        }
        if room_prefix_stripped(&head.path).starts_with("/via/") {
            return carry(stream, head, &rooms, &token, &carrier).await;
        }
    }

    let ws = tokio_tungstenite::accept_async(stream)
        .await
        .context("websocket handshake")?;
    let (mut ws_tx, mut ws_rx) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_tx.send(msg).await.is_err() {
                break;
            }
        }
        let _ = ws_tx.close().await;
    });

    let first = match tokio::time::timeout(HELLO_TIMEOUT, next_client_msg(&mut ws_rx)).await {
        Err(_) => {
            ymsync_room::reject(&Tx(tx.clone()), "timeout", "no hello within 10s");
            None
        }
        Ok(first) => first,
    };
    let result = match first {
        None => Ok(()),
        // A peer answering a request for one of its tracks: the connection is
        // handed to that request, which reads the track off it.
        Some(ClientMsg::Upload {
            token: given,
            request,
            len,
            digest,
            error,
        }) => {
            if secret_eq(&token, &given)
                && let Some(waiter) = carrier.waiting.lock().await.remove(&request)
            {
                let _ = waiter.send(Arrival {
                    len,
                    digest,
                    error,
                    frames: ws_rx,
                    _open: tx.clone(),
                });
            }
            Ok(())
        }
        Some(hello) => session(hello, &mut ws_rx, &tx, id, addr, &rooms, &token).await,
    };

    // Dropping our sender ends the writer loop once everything queued (an error
    // frame, a peer notification) has actually been flushed.
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
    result
}

async fn session(
    hello: ClientMsg,
    ws_rx: &mut WsRead,
    tx: &mpsc::UnboundedSender<Message>,
    id: u64,
    addr: SocketAddr,
    rooms: &Rooms,
    token: &str,
) -> Result<()> {
    let out = Tx(tx.clone());
    let hello = match check_hello(hello, token) {
        Ok(hello) => hello,
        Err((code, message)) => {
            if code == "unauthorized" {
                warn!(peer = id, %addr, "rejected: bad room token");
            }
            ymsync_room::reject(&out, code, &message);
            return Ok(());
        }
    };
    let room_name = hello.room.clone();

    // Join. Every peer is equal now, so nobody is ever turned away for the role
    // it wants; it is simply brought up to date with the room.
    let peers = {
        let mut guard = rooms.lock().await;
        let room = guard.entry(room_name.clone()).or_default();
        room.join(
            id,
            Peer {
                out: out.clone(),
                share: None,
                name: hello.name,
                uploads: hello.uploads,
                remote: hello.remote,
                addr: Some(addr),
            },
            hello.reports_ready,
            true,
            unix_ms(),
        )
    };
    info!(peer = id, %addr, room = %room_name, client = %hello.client, peers, "joined");

    let outcome = pump(ws_rx, id, &room_name, rooms).await;

    // Leave.
    if let Some(room) = rooms.lock().await.get_mut(&room_name) {
        room.leave(id, unix_ms());
    }
    info!(peer = id, room = %room_name, "left");
    outcome
}

async fn pump(ws_rx: &mut WsRead, id: u64, room_name: &str, rooms: &Rooms) -> Result<()> {
    loop {
        let msg = match tokio::time::timeout(IDLE_TIMEOUT, next_client_msg(ws_rx)).await {
            Err(_) => {
                debug!(peer = id, "idle timeout");
                return Ok(());
            }
            Ok(None) => return Ok(()),
            Ok(Some(msg)) => msg,
        };
        let mut guard = rooms.lock().await;
        let Some(room) = guard.get_mut(room_name) else {
            continue;
        };
        if room.handle(id, msg, unix_ms()) == Flow::Close {
            return Ok(());
        }
    }
}

// ---------- tracks through the relay ----------

/// How long a request for a track waits for its owner to start sending.
const UPLOAD_WAIT: Duration = Duration::from_secs(20);

/// How long a transfer may stall between two pieces before it is given up.
const UPLOAD_STALL: Duration = Duration::from_secs(30);

/// The longest request head read for `GET /via/…`; it is one line and a few
/// headers.
const MAX_HTTP_HEAD: usize = 8 * 1024;

/// Requests waiting for the peer that owns the track to connect and send it.
#[derive(Default)]
struct Carrier {
    waiting: Mutex<HashMap<u64, oneshot::Sender<Arrival>>>,
    next: AtomicU64,
}

/// An upload connection, handed to the request it answers.
struct Arrival {
    len: u64,
    digest: String,
    error: Option<String>,
    frames: WsRead,
    /// Keeps the connection's writer — and so the connection — open until the
    /// transfer is over.
    _open: mpsc::UnboundedSender<Message>,
}

/// The parts of an HTTP request head that matter here.
struct HttpHead {
    len: usize,
    method: String,
    path: String,
    token: Option<String>,
    upgrade: bool,
}

/// Looks at what a new connection starts with, without taking it off the
/// socket: a WebSocket handshake goes on to tungstenite untouched.
async fn peek_head(stream: &TcpStream) -> Option<HttpHead> {
    let mut buf = vec![0u8; MAX_HTTP_HEAD];
    let deadline = tokio::time::Instant::now() + HELLO_TIMEOUT;
    loop {
        let n = tokio::time::timeout_at(deadline, stream.peek(&mut buf)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        if let Some(end) = buf[..n].windows(4).position(|w| w == b"\r\n\r\n") {
            return parse_head(&buf[..end + 4]);
        }
        if n == buf.len() {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn parse_head(head: &[u8]) -> Option<HttpHead> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let mut request = lines.next()?.split(' ');
    let method = request.next()?.to_string();
    let path = request.next()?.to_string();
    let mut token = None;
    let mut upgrade = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "x-room-token" {
            token = Some(value.to_string());
        } else if name == "upgrade" && value.eq_ignore_ascii_case("websocket") {
            upgrade = true;
        }
    }
    Some(HttpHead {
        len: head.len(),
        method,
        path,
        token,
        upgrade,
    })
}

/// A link names the room in its path, `/r/<room>`, which says nothing to the
/// relay: it serves every room on one port.
fn room_prefix_stripped(path: &str) -> &str {
    match path.strip_prefix("/r/") {
        Some(rest) => rest.find('/').map_or("", |at| &rest[at..]),
        None => path,
    }
}

/// `/via/<peer>/t/<track>`, as the peer and the track.
fn via_path(path: &str) -> Option<(u64, String)> {
    let rest = room_prefix_stripped(path).strip_prefix("/via/")?;
    let (peer, track) = rest.split_once("/t/")?;
    let peer = peer.parse().ok()?;
    let valid = !track.is_empty()
        && track.len() <= 128
        && track.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then(|| (peer, track.to_string()))
}

/// Answers `GET /via/<peer>/t/<track>`: asks that peer for the track and passes
/// it on as it arrives, never holding more than a piece of it.
///
/// This is how peers with no network in common — reaching a room over the
/// internet — still get each other's tracks. The room's secret is required,
/// as on a peer's own file server.
async fn carry(
    mut stream: TcpStream,
    head: HttpHead,
    rooms: &Rooms,
    token: &str,
    carrier: &Carrier,
) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut consumed = vec![0u8; head.len];
    stream.read_exact(&mut consumed).await?;

    async fn status(stream: &mut TcpStream, code: u16, reason: &str) -> Result<()> {
        let text = format!(
            "HTTP/1.1 {code} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(text.as_bytes()).await?;
        let _ = stream.shutdown().await;
        Ok(())
    }

    if head.method != "GET" {
        return status(&mut stream, 405, "Method Not Allowed").await;
    }
    if !head.token.as_deref().is_some_and(|given| secret_eq(token, given)) {
        return status(&mut stream, 401, "Unauthorized").await;
    }
    let Some((owner, track_id)) = via_path(&head.path) else {
        return status(&mut stream, 404, "Not Found").await;
    };

    let target = {
        let guard = rooms.lock().await;
        guard
            .values()
            .find_map(|room| room.peers.get(&owner))
            .filter(|peer| peer.uploads)
            .map(|peer| peer.out.clone())
    };
    let Some(target) = target else {
        return status(&mut stream, 404, "Not Found").await;
    };

    let request = carrier.next.fetch_add(1, Ordering::Relaxed) + 1;
    let (send, arrived) = oneshot::channel();
    carrier.waiting.lock().await.insert(request, send);
    ymsync_room::Outbox::send(&target, &ServerMsg::Upload {
        request,
        track_id: track_id.clone(),
    });
    let arrival = match tokio::time::timeout(UPLOAD_WAIT, arrived).await {
        Ok(Ok(arrival)) => arrival,
        _ => {
            carrier.waiting.lock().await.remove(&request);
            return status(&mut stream, 504, "Gateway Timeout").await;
        }
    };
    if arrival.error.is_some() || arrival.len == 0 {
        return status(&mut stream, 404, "Not Found").await;
    }

    let mut head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\n",
        arrival.len
    );
    if !arrival.digest.is_empty() {
        head.push_str(&format!("x-track-digest: {}\r\n", arrival.digest));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).await?;

    let mut frames = arrival.frames;
    let mut sent = 0u64;
    while sent < arrival.len {
        match tokio::time::timeout(UPLOAD_STALL, frames.next()).await {
            Ok(Some(Ok(Message::Binary(piece)))) => {
                stream.write_all(&piece).await?;
                sent += piece.len() as u64;
            }
            Ok(Some(Ok(Message::Close(_)) | Err(_))) | Ok(None) | Err(_) => break,
            Ok(Some(Ok(_))) => {}
        }
    }
    debug!(owner, track = %track_id, sent, of = arrival.len, "carried a track");
    let _ = stream.shutdown().await;
    Ok(())
}

/// Reads until the next decodable [`ClientMsg`], skipping frames we do not use.
/// Returns `None` when the peer goes away.
async fn next_client_msg(ws_rx: &mut WsRead) -> Option<ClientMsg> {
    loop {
        match ws_rx.next().await? {
            Ok(Message::Text(text)) => match serde_json::from_str::<ClientMsg>(text.as_str()) {
                Ok(msg) => return Some(msg),
                Err(err) => debug!(%err, "undecodable frame"),
            },
            Ok(Message::Close(_)) => return None,
            // Ping/Pong are answered by tungstenite itself.
            Ok(_) => {}
            Err(err) => {
                debug!(%err, "read error");
                return None;
            }
        }
    }
}


fn encode(msg: &ServerMsg) -> Message {
    // ServerMsg is plain data, so this cannot fail in practice; sending an
    // empty object keeps the signature infallible rather than panicking.
    Message::text(serde_json::to_string(msg).unwrap_or_else(|_| "{}".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use ymsync_proto::{Command, PeerShare, PlaybackState, RepeatMode, RosterEntry, TrackRef};

    fn track(id: &str, duration_ms: u64) -> TrackRef {
        TrackRef {
            track_id: id.into(),
            album_id: None,
            album: None,
            title: format!("t{id}"),
            artist: "a".into(),
            duration_ms,
            cover_uri: None,
            added_by: None,
        }
    }

    /// Rooms as the discovery answer sees them: only membership matters, so the
    /// peers can be empty maps.
    async fn rooms_named(names: &[&str]) -> Rooms {
        let mut map = HashMap::new();
        for name in names {
            map.insert((*name).to_string(), Room::default());
        }
        Arc::new(Mutex::new(map))
    }

    fn room_with_two_tracks(now: i64) -> RoomState {
        let mut state = RoomState::default();
        state
            .apply(
                Command::SetQueue {
                    tracks: vec![track("1", 10_000), track("2", 20_000)],
                    start: 0,
                },
                1,
                now,
            )
            .unwrap();
        state
    }

    #[test]
    fn setting_a_queue_starts_playing_it() {
        let state = room_with_two_tracks(1_000);
        assert_eq!(state.index, 0);
        assert!(state.playing);
        assert_eq!(state.position_ms, 0);
        assert_eq!(state.at_server_ms, 1_000);
        assert_eq!(state.queue_revision, 1);
    }

    #[test]
    fn commands_from_different_peers_share_one_sequence() {
        let mut state = room_with_two_tracks(1_000);
        let after_queue = state.seq;
        state.apply(Command::Pause, 7, 2_000).unwrap();
        state.apply(Command::Resume, 9, 3_000).unwrap();
        assert_eq!(state.seq, after_queue + 2, "every peer bumps the same seq");
    }

    #[test]
    fn pause_freezes_the_derived_position() {
        let mut state = room_with_two_tracks(1_000);
        state.apply(Command::Pause, 1, 4_000).unwrap();
        assert!(!state.playing);
        assert_eq!(state.position_ms, 3_000);
        assert_eq!(state.derived_position_ms(60_000), 3_000);
    }

    #[test]
    fn resume_keeps_the_position_and_re_anchors() {
        let mut state = room_with_two_tracks(1_000);
        state.apply(Command::Pause, 1, 4_000).unwrap();
        state.apply(Command::Resume, 2, 9_000).unwrap();
        assert_eq!(state.position_ms, 3_000);
        assert_eq!(state.at_server_ms, 9_000);
        assert_eq!(state.derived_position_ms(10_000), 4_000);
    }

    #[test]
    fn pausing_twice_changes_nothing_the_second_time() {
        let mut state = room_with_two_tracks(1_000);
        state.apply(Command::Pause, 1, 4_000).unwrap();
        let seq = state.seq;
        assert_eq!(state.apply(Command::Pause, 2, 5_000), Ok(Changed::NOTHING));
        assert_eq!(state.seq, seq, "a no-op must not bump seq");
    }

    #[test]
    fn seek_is_clamped_to_the_track() {
        let mut state = room_with_two_tracks(1_000);
        state
            .apply(Command::Seek { position_ms: 99_000 }, 1, 2_000)
            .unwrap();
        assert_eq!(state.position_ms, 10_000);
    }

    #[test]
    fn enqueue_appends_without_disturbing_playback() {
        let mut state = room_with_two_tracks(1_000);
        let changed = state
            .apply(
                Command::Enqueue {
                    tracks: vec![track("3", 30_000)],
                },
                2,
                5_000,
            )
            .unwrap();
        assert_eq!(changed, Changed::BOTH);
        assert_eq!(state.queue.len(), 3);
        assert_eq!(state.index, 0, "what was playing keeps playing");
        assert_eq!(state.at_server_ms, 1_000, "the anchor is left alone");
    }

    #[test]
    fn enqueue_into_an_empty_room_starts_playing() {
        let mut state = RoomState::default();
        state
            .apply(
                Command::Enqueue {
                    tracks: vec![track("1", 10_000)],
                },
                1,
                500,
            )
            .unwrap();
        assert!(state.playing);
        assert_eq!(state.index, 0);
    }

    #[test]
    fn enqueue_picks_up_a_queue_that_played_itself_out() {
        let mut state = room_with_two_tracks(0);
        // Run both tracks to the end.
        assert!(state.advance_if_ended(10_000));
        assert!(state.advance_if_ended(30_000));
        assert!(!state.playing, "the queue is spent");

        state
            .apply(
                Command::Enqueue {
                    tracks: vec![track("3", 30_000)],
                },
                2,
                40_000,
            )
            .unwrap();
        assert!(state.playing, "a station batch must not land in silence");
        assert_eq!(state.index, 2);
        assert_eq!(state.position_ms, 0);
    }

    #[test]
    fn a_track_ends_into_the_next_one() {
        let mut state = room_with_two_tracks(0);
        assert!(!state.advance_if_ended(9_999));
        assert!(state.advance_if_ended(10_000));
        assert_eq!(state.index, 1);
        assert_eq!(state.position_ms, 0);
        assert!(state.playing);
    }

    #[test]
    fn the_last_track_stops_on_itself() {
        let mut state = room_with_two_tracks(0);
        state.advance_if_ended(10_000);
        assert!(state.advance_if_ended(30_000));
        assert!(!state.playing);
        assert_eq!(state.index, 1, "we stay on the last track, not past it");
        assert_eq!(state.position_ms, 20_000);
        assert!(state.played_out());
    }

    fn ids(state: &RoomState) -> Vec<&str> {
        state.queue.iter().map(|t| t.track_id.as_str()).collect()
    }

    fn room_of(count: usize) -> RoomState {
        let mut state = RoomState::default();
        state
            .apply(
                Command::SetQueue {
                    tracks: (1..=count).map(|i| track(&i.to_string(), 10_000)).collect(),
                    start: 0,
                },
                1,
                0,
            )
            .unwrap();
        state
    }

    #[test]
    fn play_next_goes_right_after_the_current_track_without_interrupting_it() {
        let mut state = room_of(3);
        state.apply(Command::Next, 1, 1_000).unwrap(); // now on «2», anchored at 1 000
        let changed = state
            .apply(Command::PlayNext { tracks: vec![track("x", 5_000), track("y", 5_000)] }, 1, 2_000)
            .unwrap();
        assert_eq!(ids(&state), ["1", "2", "x", "y", "3"]);
        assert_eq!(state.index, 1, "what plays stays put");
        assert!(changed.queue);
        // The playhead's anchor is untouched: «2» keeps playing from where it was.
        assert!(state.playing);
        assert_eq!(state.position_ms, 0);
        assert_eq!(state.at_server_ms, 1_000);
    }

    #[test]
    fn play_next_on_an_empty_room_simply_plays() {
        let mut state = RoomState::default();
        state.apply(Command::PlayNext { tracks: vec![track("x", 5_000)] }, 1, 0).unwrap();
        assert_eq!(ids(&state), ["x"]);
        assert!(state.playing);
    }

    #[test]
    fn repeat_one_plays_the_same_track_again() {
        let mut state = room_with_two_tracks(0);
        state.apply(Command::SetRepeat { mode: RepeatMode::One }, 1, 0).unwrap();
        assert!(state.advance_if_ended(10_000));
        assert_eq!(state.index, 0);
        assert!(state.playing);
        assert_eq!(state.position_ms, 0);
        // A skip is still a skip.
        state.apply(Command::Next, 1, 11_000).unwrap();
        assert_eq!(state.index, 1);
    }

    #[test]
    fn repeat_all_goes_round_after_the_last_track() {
        let mut state = room_with_two_tracks(0);
        state.apply(Command::SetRepeat { mode: RepeatMode::All }, 1, 0).unwrap();
        state.advance_if_ended(10_000);
        assert!(state.advance_if_ended(30_000));
        assert_eq!(state.index, 0, "back to the first track");
        assert!(state.playing);
        // And «next» on the last track goes round too, instead of refusing.
        state.apply(Command::Next, 1, 31_000).unwrap();
        state.apply(Command::Next, 1, 32_000).unwrap();
        assert_eq!(state.index, 0);
    }

    #[test]
    fn the_modes_reach_everybody_in_the_snapshot() {
        let mut state = room_with_two_tracks(0);
        state.apply(Command::SetRepeat { mode: RepeatMode::All }, 1, 0).unwrap();
        state.apply(Command::SetShuffle { on: true }, 1, 0).unwrap();
        let snapshot = state.snapshot();
        assert_eq!(snapshot.repeat, RepeatMode::All);
        assert!(snapshot.shuffle);
        // Setting what is already set changes nothing and says nothing.
        assert_eq!(state.apply(Command::SetRepeat { mode: RepeatMode::All }, 1, 0), Ok(Changed::NOTHING));
    }

    #[test]
    fn shuffle_reorders_only_what_is_still_to_come() {
        let mut state = room_of(30);
        state.apply(Command::PlayIndex { index: 4 }, 1, 0).unwrap();
        let before: Vec<String> = state.queue.iter().map(|t| t.track_id.clone()).collect();

        let changed = state.apply(Command::SetShuffle { on: true }, 1, 0).unwrap();
        assert!(changed.queue);

        // Played and playing tracks are where they were.
        assert_eq!(ids(&state)[..5], ["1", "2", "3", "4", "5"]);
        assert_eq!(state.index, 4);
        // The rest are the same tracks, very probably not in the same order.
        let mut after: Vec<String> = state.queue.iter().map(|t| t.track_id.clone()).collect();
        assert_ne!(after, before, "25 tracks shuffled into their own order is vanishingly unlikely");
        after.sort();
        let mut sorted = before.clone();
        sorted.sort();
        assert_eq!(after, sorted, "nothing lost, nothing doubled");
    }

    #[test]
    fn tracks_added_while_shuffled_land_among_the_upcoming_ones() {
        let mut state = room_of(3);
        state.apply(Command::SetShuffle { on: true }, 1, 0).unwrap();
        state
            .apply(Command::Enqueue { tracks: (0..20).map(|i| track(&format!("n{i}"), 1)).collect() }, 1, 0)
            .unwrap();
        assert_eq!(state.queue.len(), 23);
        assert_eq!(state.queue[0].track_id, "1", "the playing track is not moved");
        // Not all twenty lined up at the end, as an ordinary enqueue would.
        let tail: Vec<&str> = ids(&state)[3..].to_vec();
        assert!(tail.iter().any(|id| !id.starts_with('n')) || ids(&state)[1..3].iter().any(|id| id.starts_with('n')));
    }

    /// Two reporting peers, 1 and 2, and a queue of two tracks.
    fn room_waiting_for_two() -> RoomState {
        let mut state = RoomState::default();
        state.reporter_joined(1);
        state.reporter_joined(2);
        state
            .apply(
                Command::SetQueue {
                    tracks: vec![track("1", 10_000), track("2", 20_000)],
                    start: 0,
                },
                1,
                1_000,
            )
            .unwrap();
        state
    }

    #[test]
    fn a_new_track_waits_until_everyone_has_it() {
        let mut state = room_waiting_for_two();
        let barrier = state.snapshot().waiting.expect("held at the start");
        assert!(!state.playing, "the clock does not run while anyone is loading");
        // However long the wait, the track has not moved on.
        assert_eq!(state.derived_position_ms(9_000), 0);
        assert!(!state.advance_if_ended(30_000));

        assert!(!state.ready(1, barrier, 5_000), "one of two is not everyone");
        let seq = state.seq;
        assert!(state.ready(2, barrier, 6_000));
        assert!(state.playing);
        assert_eq!(state.snapshot().waiting, None);
        assert_eq!(state.at_server_ms, 6_000 + START_LEAD_MS, "starts a moment ahead");
        assert_eq!(state.derived_position_ms(6_100), 0, "still at the top during the lead");
        assert!(state.seq > seq, "peers must see the start as a newer state");
    }

    #[test]
    fn a_ready_for_an_earlier_track_releases_nothing() {
        let mut state = room_waiting_for_two();
        let first = state.snapshot().waiting.unwrap();
        state.apply(Command::Next, 1, 2_000).unwrap();
        let second = state.snapshot().waiting.unwrap();
        assert_ne!(first, second);
        state.ready(1, first, 3_000);
        state.ready(2, first, 3_000);
        assert!(!state.playing);
        assert_eq!(state.snapshot().waiting, Some(second));
    }

    #[test]
    fn a_peer_that_leaves_is_not_waited_for() {
        let mut state = room_waiting_for_two();
        let barrier = state.snapshot().waiting.unwrap();
        state.ready(1, barrier, 2_000);
        assert!(state.peer_left(2, 3_000));
        assert!(state.playing);
    }

    #[test]
    fn a_slow_peer_is_waited_for_only_so_long() {
        let mut state = room_waiting_for_two();
        assert!(!state.expire_barrier(1_000 + READY_TIMEOUT_MS - 1));
        assert!(state.expire_barrier(1_000 + READY_TIMEOUT_MS));
        assert!(state.playing);
    }

    #[test]
    fn pausing_a_waiting_track_keeps_it_paused_at_the_start() {
        let mut state = room_waiting_for_two();
        let barrier = state.snapshot().waiting.unwrap();
        state.apply(Command::Pause, 1, 2_000).unwrap();
        assert_eq!(state.snapshot().waiting, None);
        // Readiness arriving afterwards must not start it behind the pause.
        assert!(!state.ready(1, barrier, 3_000));
        assert!(!state.ready(2, barrier, 3_000));
        assert!(!state.playing);
        assert_eq!(state.position_ms, 0);
        // And resuming during a wait is no change at all.
        state.apply(Command::Next, 1, 4_000).unwrap();
        assert_eq!(state.apply(Command::Resume, 1, 4_500), Ok(Changed::NOTHING));
    }

    #[test]
    fn a_room_of_older_clients_starts_at_once() {
        let state = room_with_two_tracks(0);
        assert!(state.playing);
        assert_eq!(state.snapshot().waiting, None);
    }

    #[test]
    fn moving_a_track_keeps_the_playing_one_playing() {
        let mut state = room_of(5);
        state.apply(Command::PlayIndex { index: 2 }, 1, 0).unwrap(); // «3» plays
        // Something from before the playing track to after it.
        state.apply(Command::Move { from: 0, to: 4 }, 1, 1_000).unwrap();
        assert_eq!(ids(&state), ["2", "3", "4", "5", "1"]);
        assert_eq!(state.queue[state.index].track_id, "3");
        // And from after it to before it.
        state.apply(Command::Move { from: 3, to: 0 }, 1, 1_000).unwrap();
        assert_eq!(ids(&state), ["5", "2", "3", "4", "1"]);
        assert_eq!(state.queue[state.index].track_id, "3");
        // The playing track itself, dragged elsewhere.
        state.apply(Command::Move { from: state.index, to: 4 }, 1, 1_000).unwrap();
        assert_eq!(state.queue[state.index].track_id, "3");
        assert_eq!(state.index, 4);
        assert_eq!(state.apply(Command::Move { from: 0, to: 9 }, 1, 0), Err("no_such_index"));
    }

    #[test]
    fn removing_a_track_leaves_the_playing_one_alone() {
        let mut state = room_of(4);
        state.apply(Command::PlayIndex { index: 2 }, 1, 0).unwrap();
        assert_eq!(state.apply(Command::Remove { index: 2 }, 1, 0), Err("playing_now"));
        state.apply(Command::Remove { index: 0 }, 1, 0).unwrap();
        assert_eq!(ids(&state), ["2", "3", "4"]);
        assert_eq!(state.queue[state.index].track_id, "3");
        state.apply(Command::Remove { index: 2 }, 1, 0).unwrap();
        assert_eq!(ids(&state), ["2", "3"]);
    }

    #[test]
    fn queued_tracks_carry_who_queued_them_whatever_the_client_said() {
        let mut command = Command::Enqueue {
            tracks: vec![TrackRef { added_by: Some("кто-то другой".into()), ..track("1", 1) }],
        };
        stamp(&mut command, Some("Аня".into()));
        let Command::Enqueue { tracks } = command else { unreachable!() };
        assert_eq!(tracks[0].added_by.as_deref(), Some("Аня"));
    }

    #[test]
    fn next_at_the_end_is_refused_rather_than_silently_ignored() {
        let mut state = room_with_two_tracks(0);
        state.apply(Command::Next, 1, 1_000).unwrap();
        assert_eq!(state.apply(Command::Next, 1, 2_000), Err("end_of_queue"));
    }

    #[test]
    fn prev_at_the_top_restarts_the_track() {
        let mut state = room_with_two_tracks(0);
        state.apply(Command::Seek { position_ms: 5_000 }, 1, 1_000).unwrap();
        state.apply(Command::Prev, 1, 2_000).unwrap();
        assert_eq!(state.index, 0);
        assert_eq!(state.position_ms, 0);
    }

    #[test]
    fn an_explicit_queue_ends_the_station() {
        let mut state = RoomState::default();
        state
            .apply(
                Command::SetStation {
                    id: Some("wave".into()),
                },
                1,
                0,
            )
            .unwrap();
        assert!(state.station.is_some());
        state
            .apply(
                Command::SetQueue {
                    tracks: vec![track("1", 1_000)],
                    start: 0,
                },
                1,
                0,
            )
            .unwrap();
        assert!(state.station.is_none(), "asking for tracks ends the wave");
    }

    #[test]
    fn a_second_peer_cannot_take_the_station() {
        let mut state = RoomState::default();
        state
            .apply(
                Command::SetStation {
                    id: Some("wave".into()),
                },
                1,
                0,
            )
            .unwrap();
        assert_eq!(
            state.apply(
                Command::SetStation {
                    id: Some("wave".into())
                },
                2,
                0
            ),
            Err("station_taken")
        );
    }

    #[test]
    fn the_owner_may_restate_and_release_its_station() {
        let mut state = RoomState::default();
        let claim = Command::SetStation {
            id: Some("wave".into()),
        };
        state.apply(claim.clone(), 1, 0).unwrap();
        state.apply(claim, 1, 0).unwrap();
        state.apply(Command::SetStation { id: None }, 1, 0).unwrap();
        assert!(state.station.is_none());
    }

    #[test]
    fn releasing_someone_elses_station_does_nothing() {
        let mut state = RoomState::default();
        state
            .apply(
                Command::SetStation {
                    id: Some("wave".into()),
                },
                1,
                0,
            )
            .unwrap();
        assert_eq!(
            state.apply(Command::SetStation { id: None }, 2, 0),
            Ok(Changed::NOTHING)
        );
        assert!(state.station.is_some());
    }

    /// The state a room is left in when its feeder disconnects, and what any peer
    /// may then do about it: the wave is still on, so somebody has to be able to
    /// take over resolving its batches.
    #[test]
    fn a_station_without_a_feeder_is_free_to_take() {
        let mut state = RoomState::default();
        state
            .apply(
                Command::SetStation {
                    id: Some("wave".into()),
                },
                1,
                0,
            )
            .unwrap();
        assert!(!state.snapshot().station_unfed);

        // What the leave path does when the feeder's socket closes.
        state.station = Some(("wave".to_string(), None));
        let snapshot = state.snapshot();
        assert_eq!(snapshot.station.as_deref(), Some("wave"));
        assert!(snapshot.station_unfed, "the room still follows the wave");

        state
            .apply(
                Command::SetStation {
                    id: Some("wave".into()),
                },
                2,
                0,
            )
            .expect("a wave nobody feeds is not taken");
        assert_eq!(state.station, Some(("wave".to_string(), Some(2))));
        assert!(!state.snapshot().station_unfed);
    }

    /// Only whoever actually feeds the wave may switch it off. A peer that has
    /// just been refused the claim also sends `None` on its way out, and that
    /// must not turn the wave off for the room.
    #[test]
    fn a_peer_that_never_fed_the_station_cannot_switch_it_off() {
        let mut state = RoomState {
            station: Some(("wave".to_string(), None)),
            ..RoomState::default()
        };
        assert_eq!(
            state.apply(Command::SetStation { id: None }, 7, 0),
            Ok(Changed::NOTHING)
        );
        assert!(state.station.is_some(), "an unfed wave is still on");
    }

    #[test]
    fn an_empty_room_refuses_what_needs_a_track() {
        let mut state = RoomState::default();
        assert_eq!(state.apply(Command::Next, 1, 0), Err("empty_queue"));
        assert_eq!(state.apply(Command::Prev, 1, 0), Err("empty_queue"));
        assert_eq!(state.apply(Command::Resume, 1, 0), Err("empty_queue"));
        assert_eq!(
            state.apply(Command::Seek { position_ms: 1 }, 1, 0),
            Err("empty_queue")
        );
        assert_eq!(
            state.apply(Command::PlayIndex { index: 0 }, 1, 0),
            Err("no_such_index")
        );
        assert_eq!(
            state.apply(
                Command::SetQueue {
                    tracks: vec![],
                    start: 0
                },
                1,
                0
            ),
            Err("empty_queue")
        );
    }

    #[test]
    fn the_snapshot_carries_the_current_track_and_station() {
        let mut state = room_with_two_tracks(1_000);
        state
            .apply(
                Command::SetStation {
                    id: Some("wave".into()),
                },
                1,
                1_000,
            )
            .unwrap();
        let snapshot = state.snapshot();
        assert_eq!(snapshot.track.unwrap().track_id, "1");
        assert_eq!(snapshot.index, 0);
        assert_eq!(snapshot.station.as_deref(), Some("wave"));
    }

    #[test]
    fn secret_comparison_accepts_only_the_exact_token() {
        assert!(secret_eq("hunter2", "hunter2"));
        assert!(!secret_eq("hunter2", "hunter3"));
        assert!(!secret_eq("hunter2", "hunter"));
        assert!(!secret_eq("", "x"));
    }

    /// The peer announces a port; the address comes from the socket the relay is
    /// already holding, so a machine with several interfaces never has to guess
    /// which one the room can reach.
    #[test]
    fn an_endpoint_is_the_observed_address_plus_the_announced_port() {
        let seen: SocketAddr = "192.168.1.10:54321".parse().unwrap();
        assert_eq!(endpoint_for(seen, 8788), "http://192.168.1.10:8788");
    }

    /// A URL needs an IPv6 literal in brackets, which is why the whole
    /// `SocketAddr` is formatted rather than the address and port separately.
    #[test]
    fn an_ipv6_endpoint_is_bracketed() {
        let seen: SocketAddr = "[2001:db8::5]:54321".parse().unwrap();
        assert_eq!(endpoint_for(seen, 8788), "http://[2001:db8::5]:8788");
    }

    fn peer_offering(id: u64, tracks: &[&str]) -> Peer<Tx> {
        let (tx, _rx) = mpsc::unbounded_channel();
        Peer {
            out: Tx(tx),
            addr: None,
            share: Some(PeerShare {
                peer: id,
                endpoint: format!("http://10.0.0.{id}:8788"),
                tracks: tracks.iter().map(|t| t.to_string()).collect(),
            }),
            name: String::new(),
            uploads: false,
            remote: false,
        }
    }

    #[test]
    fn only_peers_that_offer_something_appear_in_the_map() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut room = Room::default();
        room.peers.insert(1, peer_offering(1, &["10", "11"]));
        room.peers.insert(2, Peer { out: Tx(tx), share: None, name: String::new(), uploads: false, remote: false, addr: None });

        let shares = room.shares();
        assert_eq!(shares.len(), 1, "a peer with no cache offers nothing");
        assert_eq!(shares[0].peer, 1);
        assert_eq!(shares[0].tracks, ["10", "11"]);
    }

    /// `HashMap` iteration order varies between runs, so an unordered map would
    /// produce a different frame every time and every peer would read it as a
    /// change.
    #[test]
    fn the_map_is_ordered_by_peer() {
        let mut room = Room::default();
        for id in [7, 2, 5] {
            room.peers.insert(id, peer_offering(id, &["1"]));
        }
        let ids: Vec<u64> = room.shares().into_iter().map(|s| s.peer).collect();
        assert_eq!(ids, [2, 5, 7]);
    }

    #[test]
    fn a_room_with_no_offers_has_an_empty_map() {
        assert!(Room::default().shares().is_empty());
    }

    /// Two searches in a row must produce the same list, so the answer is sorted
    /// rather than left in `HashMap` order.
    #[tokio::test]
    async fn the_discovery_answer_names_rooms_in_order() {
        let rooms = rooms_named(&["кухня", "home", "гараж"]).await;
        let names: Vec<String> = room_list(&rooms)
            .await
            .into_iter()
            .map(|brief| brief.name)
            .collect();
        assert_eq!(names, ["home", "гараж", "кухня"]);
    }

    #[tokio::test]
    async fn the_discovery_answer_counts_listeners() {
        let rooms = rooms_named(&["home"]).await;
        {
            let mut guard = rooms.lock().await;
            let room = guard.get_mut("home").unwrap();
            for id in 1..=3 {
                let (tx, _rx) = mpsc::unbounded_channel();
                room.peers.insert(id, Peer { out: Tx(tx), share: None, name: String::new(), uploads: false, remote: false, addr: None });
            }
        }
        let list = room_list(&rooms).await;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].listeners, 3);
    }

    /// An empty room is still worth naming: its queue is what somebody coming
    /// back would rejoin.
    #[tokio::test]
    async fn a_room_nobody_is_in_is_still_announced() {
        let rooms = rooms_named(&["home"]).await;
        let list = room_list(&rooms).await;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].listeners, 0);
    }

    /// The whole answer has to fit in one datagram, so the list is capped.
    #[tokio::test]
    async fn the_answer_is_capped() {
        let names: Vec<String> = (0..MAX_ROOMS_IN_REPLY + 10)
            .map(|i| format!("room-{i:03}"))
            .collect();
        let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
        let rooms = rooms_named(&borrowed).await;
        assert_eq!(room_list(&rooms).await.len(), MAX_ROOMS_IN_REPLY);
    }

    /// A room bound to loopback answers nobody: there is no one out there who
    /// could connect to it anyway, and claiming otherwise would put an
    /// unreachable address in somebody's list.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_loopback_room_is_not_discoverable() {
        let server = bind_with("127.0.0.1:0", "secret", true)
            .await
            .expect("bind");
        assert!(!server.discoverable());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discovery_can_be_turned_off() {
        let server = bind_with("127.0.0.1:0", "secret", false)
            .await
            .expect("bind");
        assert!(!server.discoverable());
    }
}
