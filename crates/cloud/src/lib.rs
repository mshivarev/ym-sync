//! A ym-sync room in the cloud: a Cloudflare Worker with one Durable Object
//! per room.
//!
//! Nobody has to host anything — not a computer left on, not a phone — and a
//! room reached this way works from any network, mobile data included. The
//! room itself is `ymsync-room`, the very code the relay runs; this file is
//! the sockets around it.
//!
//! # Which room, and who may come in
//!
//! A room is its link: `https://<worker>/r/<id>`, the id made up by whoever
//! creates the room. The first listener to arrive sets the room's password; it
//! is kept, as a SHA-256, in the object's storage, and everybody after has to
//! give the same one. A wrong password is told so, rather than being shown an
//! empty room of its own.
//!
//! # Tracks
//!
//! As on a relay: `GET /r/<id>/via/<peer>/t/<track>` asks that listener for
//! the track, which it sends on a connection of its own that opens with
//! `ClientMsg::Upload`; the bytes are passed on as they arrive.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use futures_channel::{mpsc, oneshot};
use futures_util::{FutureExt, StreamExt};
use sha2::{Digest, Sha256};
use worker::*;
use ymsync_proto::{ClientMsg, ServerMsg};
use ymsync_room::{ADVANCE_TICK_MS, Flow, Outbox, Peer, Room, check_hello, reject};

/// A player that says nothing at all for this long is gone. Every player
/// probes the clock every few seconds.
const IDLE: Duration = Duration::from_secs(30);

/// How long a new connection has to say what it is.
const HELLO: Duration = Duration::from_secs(10);

/// How long a request for a track waits for its owner to start sending.
const UPLOAD_WAIT: Duration = Duration::from_secs(20);

/// How long a transfer may stall between two pieces.
const UPLOAD_STALL: Duration = Duration::from_secs(30);

/// Where the room's password lives in the object's storage.
const PASSWORD_KEY: &str = "password_sha256";

fn digest(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// A room id as it may appear in a link.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `/r/<id>` and what follows it.
fn split_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/r/")?;
    let (id, tail) = rest.find('/').map_or((rest, ""), |at| (&rest[..at], &rest[at..]));
    valid_id(id).then_some((id, tail))
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let path = req.path();
    if path == "/invite" && req.method() == Method::Get {
        return Response::from_html(ymsync_room::INVITE_PAGE);
    }
    if !path.starts_with("/r/") {
        return Response::ok("ym-sync: комнаты в облаке. Подключайтесь из приложения по ссылке на комнату.");
    }
    let Some((id, _)) = split_path(&path) else {
        return Response::error("no such room", 404);
    };
    let rooms = env.durable_object("ROOMS")?;
    let stub = rooms.id_from_name(id)?.get_stub()?;
    stub.fetch_with_request(req).await
}

/// One listener's socket, as the room sends to it.
#[derive(Clone)]
struct Out(WebSocket);

impl Outbox for Out {
    fn send(&self, msg: &ServerMsg) {
        if let Ok(text) = serde_json::to_string(msg) {
            let _ = self.0.send_with_str(text);
        }
    }
}

/// A request for a track, waiting for its owner's upload connection.
struct Pending {
    meta: oneshot::Sender<(u64, String, Option<String>)>,
    pieces: mpsc::UnboundedSender<std::result::Result<Vec<u8>, Error>>,
}

struct Inner {
    room: Room<Out>,
    next_id: u64,
    ticking: bool,
    next_request: u64,
    waiting: HashMap<u64, Pending>,
}

#[durable_object]
pub struct RoomObject {
    state: Rc<State>,
    inner: Rc<RefCell<Inner>>,
}

impl DurableObject for RoomObject {
    fn new(state: State, _env: Env) -> Self {
        Self {
            state: Rc::new(state),
            inner: Rc::new(RefCell::new(Inner {
                room: Room::default(),
                next_id: 1,
                ticking: false,
                next_request: 1,
                waiting: HashMap::new(),
            })),
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let path = req.path();
        let Some((id, tail)) = split_path(&path) else {
            return Response::error("no such room", 404);
        };
        let id = id.to_string();
        if tail.starts_with("/via/") {
            return carry(&self.state, &self.inner, &req, tail).await;
        }
        let upgrade = req.headers().get("Upgrade")?.unwrap_or_default();
        if !upgrade.eq_ignore_ascii_case("websocket") {
            return Response::error("expected a WebSocket", 426);
        }
        let pair = WebSocketPair::new()?;
        pair.server.accept()?;
        // Pieces of a track arrive as binary frames; as Blobs they could not
        // be read without another round of promises.
        let raw: &web_sys::WebSocket = pair.server.as_ref();
        raw.set_binary_type(web_sys::BinaryType::Arraybuffer);
        let inner = Rc::clone(&self.inner);
        let state = Rc::clone(&self.state);
        let server = pair.server;
        wasm_bindgen_futures::spawn_local(async move {
            serve(state, inner, server, id).await;
        });
        Response::from_websocket(pair.client)
    }
}

fn now() -> i64 {
    Date::now().as_millis() as i64
}

/// Whether `token` is this room's password. The first one ever given becomes
/// it.
async fn password_ok(state: &State, token: &str) -> Result<bool> {
    let storage = state.storage();
    let given = digest(token);
    match storage.get::<String>(PASSWORD_KEY).await? {
        Some(kept) => Ok(kept == given),
        None => {
            storage.put(PASSWORD_KEY, given).await?;
            Ok(true)
        }
    }
}

/// The next text frame, or `None` when the socket closes, fails, or stays
/// silent for `wait`.
async fn next_message(events: &mut EventStream<'_>, wait: Duration) -> Option<ClientMsg> {
    loop {
        let event = futures_util::select! {
            event = events.next().fuse() => event,
            _ = Delay::from(wait).fuse() => return None,
        };
        match event? {
            Ok(WebsocketEvent::Message(message)) => {
                let Some(text) = message.text() else { continue };
                match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(msg) => return Some(msg),
                    Err(_) => continue,
                }
            }
            Ok(WebsocketEvent::Close(_)) | Err(_) => return None,
        }
    }
}

async fn serve(state: Rc<State>, inner: Rc<RefCell<Inner>>, socket: WebSocket, id: String) {
    let out = Out(socket.clone());
    let Ok(mut events) = socket.events() else { return };
    let refuse = |code: &str, message: &str| {
        reject(&out, code, message);
        let _ = socket.close(Some(1008), Some(code));
    };

    let Some(first) = next_message(&mut events, HELLO).await else {
        refuse("timeout", "no hello within 10s");
        return;
    };
    let token = match &first {
        ClientMsg::Hello { room, token, .. } => {
            if *room != id {
                refuse("bad_room", "ссылка и комната не совпадают");
                return;
            }
            token.clone()
        }
        ClientMsg::Upload { token, request, len, digest: sum, error } => {
            if matches!(password_ok(&state, token).await, Ok(true)) {
                upload(&inner, &mut events, *request, *len, sum.clone(), error.clone()).await;
            }
            let _ = socket.close(Some(1000), Some("done"));
            return;
        }
        _ => {
            refuse("expected_hello", "first message must be hello");
            return;
        }
    };
    match password_ok(&state, &token).await {
        Ok(true) => {}
        Ok(false) => {
            refuse("unauthorized", "неверный пароль комнаты");
            return;
        }
        Err(_) => {
            refuse("storage", "комната не смогла проверить пароль — попробуйте ещё раз");
            return;
        }
    }
    let hello = match check_hello(first, &token) {
        Ok(hello) => hello,
        Err((code, message)) => {
            refuse(code, &message);
            return;
        }
    };

    let peer_id = {
        let mut inner = inner.borrow_mut();
        let peer_id = inner.next_id;
        inner.next_id += 1;
        inner.room.join(
            peer_id,
            Peer {
                out: out.clone(),
                share: None,
                name: hello.name,
                uploads: hello.uploads,
                // Nobody can reach anybody's file server from the cloud; tracks
                // go through the room instead.
                remote: true,
                addr: None,
            },
            hello.reports_ready,
            true,
            now(),
        );
        peer_id
    };
    start_ticking(&inner);

    while let Some(msg) = next_message(&mut events, IDLE).await {
        let flow = inner.borrow_mut().room.handle(peer_id, msg, now());
        if flow == Flow::Close {
            break;
        }
    }

    inner.borrow_mut().room.leave(peer_id, now());
    let _ = socket.close(Some(1000), Some("bye"));
}

/// An owner's upload connection: hands the track's pieces to the request
/// waiting for them.
async fn upload(
    inner: &Rc<RefCell<Inner>>,
    events: &mut EventStream<'_>,
    request: u64,
    len: u64,
    sum: String,
    error: Option<String>,
) {
    let Some(pending) = inner.borrow_mut().waiting.remove(&request) else {
        return;
    };
    let _ = pending.meta.send((len, sum, error.clone()));
    if error.is_some() {
        return;
    }
    let mut got = 0u64;
    while got < len {
        let event = futures_util::select! {
            event = events.next().fuse() => event,
            _ = Delay::from(UPLOAD_STALL).fuse() => None,
        };
        match event {
            Some(Ok(WebsocketEvent::Message(message))) => {
                if let Some(piece) = message.bytes() {
                    got += piece.len() as u64;
                    if pending.pieces.unbounded_send(Ok(piece)).is_err() {
                        return;
                    }
                }
            }
            _ => break,
        }
    }
}

/// Answers `GET /r/<id>/via/<peer>/t/<track>`: asks that listener for the
/// track and passes it on as it arrives.
async fn carry(state: &State, inner: &Rc<RefCell<Inner>>, req: &Request, tail: &str) -> Result<Response> {
    let token = req.headers().get("x-room-token")?.unwrap_or_default();
    if token.is_empty() || !password_ok(state, &token).await? {
        return Response::error("Unauthorized", 401);
    }
    let Some((owner, track_id)) = tail
        .strip_prefix("/via/")
        .and_then(|rest| rest.split_once("/t/"))
        .and_then(|(peer, track)| Some((peer.parse::<u64>().ok()?, track.to_string())))
        .filter(|(_, track)| valid_id(track))
    else {
        return Response::error("Not Found", 404);
    };

    let (meta_tx, meta_rx) = oneshot::channel();
    let (pieces_tx, pieces_rx) = mpsc::unbounded();
    let request = {
        let mut inner = inner.borrow_mut();
        let Some(target) = inner.room.peers.get(&owner).filter(|peer| peer.uploads).map(|peer| peer.out.clone()) else {
            return Response::error("Not Found", 404);
        };
        let request = inner.next_request;
        inner.next_request += 1;
        inner.waiting.insert(request, Pending { meta: meta_tx, pieces: pieces_tx });
        target.send(&ServerMsg::Upload { request, track_id });
        request
    };

    let meta = futures_util::select! {
        meta = meta_rx.fuse() => meta.ok(),
        _ = Delay::from(UPLOAD_WAIT).fuse() => None,
    };
    let Some((len, sum, error)) = meta else {
        inner.borrow_mut().waiting.remove(&request);
        return Response::error("Gateway Timeout", 504);
    };
    if error.is_some() || len == 0 {
        return Response::error("Not Found", 404);
    }
    let mut response = Response::from_stream(pieces_rx)?;
    let headers = response.headers_mut();
    headers.set("Content-Type", "audio/mpeg")?;
    if !sum.is_empty() {
        headers.set("x-track-digest", &sum)?;
    }
    Ok(response)
}

/// Moves the room on when a track has played out, while anyone is in it.
fn start_ticking(inner: &Rc<RefCell<Inner>>) {
    if std::mem::replace(&mut inner.borrow_mut().ticking, true) {
        return;
    }
    let inner = Rc::clone(inner);
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            Delay::from(Duration::from_millis(ADVANCE_TICK_MS)).await;
            let mut guard = inner.borrow_mut();
            if guard.room.peers.is_empty() {
                guard.ticking = false;
                return;
            }
            guard.room.tick(now());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_the_room_and_what_is_asked_of_it() {
        assert_eq!(split_path("/r/k3f9x2"), Some(("k3f9x2", "")));
        assert_eq!(split_path("/r/k3f9x2/via/3/t/local_ab"), Some(("k3f9x2", "/via/3/t/local_ab")));
        assert_eq!(split_path("/r/../etc"), None);
        assert_eq!(split_path("/elsewhere"), None);
    }
}
