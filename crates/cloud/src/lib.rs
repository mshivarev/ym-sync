//! A ym-sync room in the cloud: a Cloudflare Worker with one Durable Object
//! per room.
//!
//! Nobody has to host anything — not a computer left on, not a phone — and a
//! room reached this way works from any network, mobile data included. The
//! room itself is `ymsync-room`, the very code the relay runs; this file is
//! only the sockets around it.
//!
//! # Which room
//!
//! A player connects to `wss://<worker>/r/<key>`, where the key is the SHA-256
//! of the room's name and password (see `room_key`). Two groups that both call
//! their room «home» land in different rooms, and the password never appears
//! in a URL. The hello that follows names the room and the password again; the
//! object checks they make that very key, so the key alone gets nobody in.
//!
//! # What is not here yet
//!
//! Tracks are not passed between players through the cloud: the welcome says
//! so (`carries_files: false`), and players fall back to fetching for
//! themselves. A room is also kept only while the object stays in memory,
//! which Cloudflare decides; the relay keeps an empty room for twelve hours.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use sha2::{Digest, Sha256};
use worker::*;
use ymsync_proto::{ClientMsg, ServerMsg};
use ymsync_room::{ADVANCE_TICK_MS, Flow, Outbox, Peer, Room, check_hello, reject};

/// A player that says nothing at all for this long is gone. Every player
/// probes the clock every few seconds.
const IDLE: Duration = Duration::from_secs(30);

/// How long a new connection has to say hello.
const HELLO: Duration = Duration::from_secs(10);

/// The room a name and a password make; the client computes the same.
fn room_key(room: &str, token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(room.as_bytes());
    hasher.update(b"\n");
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.chars().all(|c| c.is_ascii_hexdigit())
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let path = req.path();
    let Some(key) = path.strip_prefix("/r/").map(str::to_ascii_lowercase) else {
        return Response::ok("ym-sync: комнаты в облаке. Подключайтесь из приложения.");
    };
    if !valid_key(&key) {
        return Response::error("no such room", 404);
    }
    let upgrade = req.headers().get("Upgrade")?.unwrap_or_default();
    if !upgrade.eq_ignore_ascii_case("websocket") {
        return Response::error("expected a WebSocket", 426);
    }
    let rooms = env.durable_object("ROOMS")?;
    let stub = rooms.id_from_name(&key)?.get_stub()?;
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

struct Inner {
    room: Room<Out>,
    next_id: u64,
    ticking: bool,
}

#[durable_object]
pub struct RoomObject {
    inner: Rc<RefCell<Inner>>,
}

impl DurableObject for RoomObject {
    fn new(_state: State, _env: Env) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                room: Room::default(),
                next_id: 1,
                ticking: false,
            })),
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let key = req.path().trim_start_matches("/r/").to_ascii_lowercase();
        let pair = WebSocketPair::new()?;
        pair.server.accept()?;
        let inner = Rc::clone(&self.inner);
        let server = pair.server;
        wasm_bindgen_futures::spawn_local(async move {
            serve(inner, server, key).await;
        });
        Response::from_websocket(pair.client)
    }
}

fn now() -> i64 {
    Date::now().as_millis() as i64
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

async fn serve(inner: Rc<RefCell<Inner>>, socket: WebSocket, key: String) {
    let out = Out(socket.clone());
    let Ok(mut events) = socket.events() else { return };

    let Some(first) = next_message(&mut events, HELLO).await else {
        reject(&out, "timeout", "no hello within 10s");
        let _ = socket.close(Some(1000), Some("no hello"));
        return;
    };
    // The key in the address is this room's name and password; the hello must
    // say the same, or this is somebody who only knows the address.
    let token = match &first {
        ClientMsg::Hello { room, token, .. } if room_key(room, token) == key => token.clone(),
        ClientMsg::Hello { .. } => {
            reject(&out, "unauthorized", "bad room token");
            let _ = socket.close(Some(1008), Some("bad room token"));
            return;
        }
        _ => {
            reject(&out, "expected_hello", "first message must be hello");
            let _ = socket.close(Some(1008), Some("expected hello"));
            return;
        }
    };
    let hello = match check_hello(first, &token) {
        Ok(hello) => hello,
        Err((code, message)) => {
            reject(&out, code, &message);
            let _ = socket.close(Some(1008), Some(code));
            return;
        }
    };

    let id = {
        let mut inner = inner.borrow_mut();
        let id = inner.next_id;
        inner.next_id += 1;
        inner.room.join(
            id,
            Peer {
                out: out.clone(),
                share: None,
                name: hello.name,
                uploads: hello.uploads,
                // Nobody can reach anybody's file server from the cloud.
                remote: true,
                addr: None,
            },
            hello.reports_ready,
            false,
            now(),
        );
        id
    };
    start_ticking(&inner);

    while let Some(msg) = next_message(&mut events, IDLE).await {
        let flow = inner.borrow_mut().room.handle(id, msg, now());
        if flow == Flow::Close {
            break;
        }
    }

    inner.borrow_mut().room.leave(id, now());
    let _ = socket.close(Some(1000), Some("bye"));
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

    /// The client computes the same key; see `ymsync::link::room_key`, whose
    /// test checks the same vector.
    #[test]
    fn the_key_is_the_hash_of_name_and_password() {
        assert_eq!(
            room_key("home", "secret"),
            "39699d7e5006bd75f0e05c9d375e7695bf68c472ad00c5e91a7605cd5ef796c7"
        );
        assert_ne!(room_key("home", "secret"), room_key("home", "other"));
        assert!(valid_key(&room_key("a", "b")));
        assert!(!valid_key("../etc"));
    }
}
