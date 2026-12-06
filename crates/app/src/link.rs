//! Relay connection.
//!
//! Split into three small tasks — writer, reader, clock prober — so that no two
//! of them ever need the same mutable half of the socket. The reader owns the
//! clock sampler and publishes its estimate through atomics, which lets the sync
//! loops read the current relay time without awaiting anything.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tracing::debug;
use ymsync_proto::{
    ClientMsg, ClockSampler, Command, Event, PROTOCOL_VERSION, ServerMsg, sample_from_roundtrip,
    unix_ms,
};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;
type WsSink = futures_util::stream::SplitSink<Ws, Message>;
type WsRead = futures_util::stream::SplitStream<Ws>;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// The shortest silence from the relay that counts as a lost connection.
const SILENCE_LIMIT: Duration = Duration::from_secs(15);

/// Probes sent during startup, before the clock is needed for playback.
const PRIMING_PROBES: usize = 5;
const PRIMING_GAP: Duration = Duration::from_millis(50);

/// The relay's clock as seen from this machine.
#[derive(Debug, Default)]
pub struct Clock {
    offset_ms: AtomicI64,
    rtt_ms: AtomicI64,
    valid: AtomicBool,
}

impl Clock {
    fn publish(&self, offset_ms: i64, rtt_ms: i64) {
        self.offset_ms.store(offset_ms, Ordering::Relaxed);
        self.rtt_ms.store(rtt_ms, Ordering::Relaxed);
        self.valid.store(true, Ordering::Release);
    }

    fn publish_from(&self, sampler: &ClockSampler) {
        if let (Some(offset), Some(rtt)) = (sampler.offset_ms(), sampler.rtt_ms()) {
            self.publish(offset, rtt);
        }
    }

    /// Add to the local clock to get relay time.
    pub fn offset_ms(&self) -> Option<i64> {
        self.valid
            .load(Ordering::Acquire)
            .then(|| self.offset_ms.load(Ordering::Relaxed))
    }

    /// Best round trip seen recently: how much to trust [`Clock::offset_ms`].
    pub fn rtt_ms(&self) -> Option<i64> {
        self.valid
            .load(Ordering::Acquire)
            .then(|| self.rtt_ms.load(Ordering::Relaxed))
    }

    /// Relay time right now.
    pub fn now_server_ms(&self) -> Option<i64> {
        self.offset_ms().map(|offset| unix_ms() + offset)
    }
}

/// A live connection to a relay room.
///
/// Dropping it tears the connection down. When the connection dies on its own,
/// the paired event receiver ends, which is how the sync loops notice.
pub struct Link {
    out: mpsc::UnboundedSender<ClientMsg>,
    clock: Arc<Clock>,
    peers_at_join: usize,
    /// The relay's id for this peer, for finding ourselves in the room's list.
    you: u64,
    /// The relay holds new tracks until the room is ready, and wants to hear
    /// when this peer is.
    waits_for_ready: bool,
    /// The relay passes tracks between peers: `GET /via/<peer>/t/<track>`.
    carries_files: bool,
    tasks: Vec<JoinHandle<()>>,
}

impl Link {
    pub async fn connect(
        relay: &str,
        room: &str,
        room_token: &str,
        name: &str,
        probe_every: Duration,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Event>)> {
        let address = parse_link(relay).address;
        let (ws, _response) =
            tokio::time::timeout(HANDSHAKE_TIMEOUT, tokio_tungstenite::connect_async(address.as_str()))
                .await
                .map_err(|_| anyhow!("релей {relay} не ответил за {HANDSHAKE_TIMEOUT:?}"))?
                .with_context(|| format!("connecting to the relay at {relay}"))?;

        // Small state and clock frames must not wait on Nagle's algorithm.
        if let MaybeTlsStream::Plain(tcp) = ws.get_ref() {
            let _ = tcp.set_nodelay(true);
        }

        let (mut sink, mut read) = ws.split();

        send_msg(
            &mut sink,
            &ClientMsg::Hello {
                protocol: PROTOCOL_VERSION,
                room: room.to_string(),
                token: room_token.to_string(),
                client: client_name(),
                name: name.to_string(),
                reports_ready: true,
                uploads: true,
                // Over the internet nobody shares a network with this peer;
                // its tracks go through the relay instead.
                remote: relay.starts_with("wss://"),
            },
        )
        .await?;

        // Anything the relay says before the clock is ready. The room replay —
        // the sharing map, the queue, the state — arrives immediately after the
        // welcome, which is *during* the probes below, and dropping those frames
        // is exactly what made a returning peer show an empty queue: the relay
        // only resends a queue when it changes, and a station-fed room whose
        // feeder has left never changes it again.
        let mut replay: Vec<ServerMsg> = Vec::new();

        let (peers_at_join, you, waits_for_ready, carries_files) = loop {
            match next_server_msg(&mut read, HANDSHAKE_TIMEOUT).await? {
                ServerMsg::Welcome {
                    protocol,
                    peers,
                    you,
                    waits_for_ready,
                    carries_files,
                    ..
                } => {
                    if protocol != PROTOCOL_VERSION {
                        bail!(
                            "релей говорит на версии протокола {protocol}, эта сборка — \
                             на {PROTOCOL_VERSION}: обновите обе стороны"
                        );
                    }
                    break (peers, you, waits_for_ready, carries_files);
                }
                ServerMsg::Error { code, message } => {
                    bail!("релей отказал в подключении ({code}): {message}")
                }
                other => replay.push(other),
            }
        };

        // Establish the clock before anything depends on it.
        let mut sampler = ClockSampler::new();
        for _ in 0..PRIMING_PROBES {
            let c0 = unix_ms();
            send_msg(&mut sink, &ClientMsg::TimeReq { c0 }).await?;
            loop {
                match next_server_msg(&mut read, PROBE_TIMEOUT).await? {
                    ServerMsg::TimeRes { c0, s } => {
                        sampler.push(sample_from_roundtrip(c0, s, unix_ms()));
                        break;
                    }
                    ServerMsg::Error { code, message } => {
                        bail!("релей сообщил об ошибке ({code}): {message}")
                    }
                    other => replay.push(other),
                }
            }
            tokio::time::sleep(PRIMING_GAP).await;
        }

        let clock = Arc::new(Clock::default());
        clock.publish_from(&sampler);
        if clock.offset_ms().is_none() {
            bail!("не удалось оценить смещение часов относительно релея");
        }

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<ClientMsg>();
        let (event_tx, event_rx) = mpsc::unbounded_channel::<Event>();

        // Held back frames go in ahead of anything the reader will see, keeping
        // the relay's order: the queue before the state that indexes into it.
        for msg in replay {
            if let Some(event) = as_event(msg)
                && event_tx.send(event).is_err()
            {
                break;
            }
        }

        let writer = tokio::spawn(async move {
            while let Some(msg) = out_rx.recv().await {
                if send_msg(&mut sink, &msg).await.is_err() {
                    break;
                }
            }
            let _ = sink.close().await;
        });

        let reader = {
            let clock = Arc::clone(&clock);
            let silence = SILENCE_LIMIT.max(probe_every * 3);
            tokio::spawn(async move { read_loop(read, sampler, clock, event_tx, silence).await })
        };

        let prober = {
            let out = out_tx.clone();
            tokio::spawn(async move {
                let mut ticker = tokio::time::interval(probe_every);
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    ticker.tick().await;
                    // Stamped when queued rather than when written. The writer
                    // only ever carries a handful of tiny frames, so the
                    // difference stays far below the millisecond we measure in.
                    if out.send(ClientMsg::TimeReq { c0: unix_ms() }).is_err() {
                        break;
                    }
                }
            })
        };

        Ok((
            Self {
                out: out_tx,
                clock,
                peers_at_join,
                you,
                waits_for_ready,
                carries_files,
                tasks: vec![writer, reader, prober],
            },
            event_rx,
        ))
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    pub fn peers_at_join(&self) -> usize {
        self.peers_at_join
    }

    /// The relay's id for this peer.
    pub fn you(&self) -> u64 {
        self.you
    }

    /// Whether the relay waits for [`Link::report_ready`] before starting a track.
    pub fn waits_for_ready(&self) -> bool {
        self.waits_for_ready
    }

    /// Whether the relay can pass tracks between peers.
    pub fn carries_files(&self) -> bool {
        self.carries_files
    }

    /// Tells the relay the track it is holding is loaded here.
    #[must_use]
    pub fn report_ready(&self, barrier: u64) -> bool {
        self.out.send(ClientMsg::Ready { barrier }).is_ok()
    }

    /// Changes the name the room shows for this peer, without reconnecting.
    #[must_use]
    pub fn set_name(&self, name: &str) -> bool {
        self.out
            .send(ClientMsg::SetName {
                name: name.to_string(),
            })
            .is_ok()
    }

    /// Asks the relay to mutate the room. `false` means the connection is gone.
    ///
    /// Nothing is applied locally: the relay is what decides, and its answer
    /// comes back as [`Event::State`] like any other peer's would.
    #[must_use]
    pub fn send_command(&self, command: Command) -> bool {
        self.out.send(ClientMsg::Do { command }).is_ok()
    }

    /// Offers this machine's cached tracks to the rest of the room, or withdraws
    /// the offer with `port: None`.
    ///
    /// Only the port goes out. The address is composed by the relay from the
    /// socket this very message arrives on, which is the one address the room is
    /// known to be able to reach — a machine with a VPN, a virtual switch and
    /// Wi-Fi cannot pick that out from the inside.
    #[must_use]
    pub fn announce_share(&self, port: Option<u16>, tracks: Vec<String>) -> bool {
        self.out.send(ClientMsg::Share { port, tracks }).is_ok()
    }

    pub fn say_goodbye(&self) {
        let _ = self.out.send(ClientMsg::Bye);
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

async fn read_loop(
    mut read: WsRead,
    mut sampler: ClockSampler,
    clock: Arc<Clock>,
    events: mpsc::UnboundedSender<Event>,
    silence: Duration,
) {
    loop {
        // The clock is probed every few seconds and every probe is answered, so a
        // relay that has gone quiet this long is gone, even when no error says
        // so: a VPN coming up or down tends to leave the socket hanging rather
        // than closing it.
        let frame = match tokio::time::timeout(silence, read.next()).await {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(_) => {
                debug!(?silence, "relay went silent");
                break;
            }
        };
        let msg = match frame {
            Ok(msg) => msg,
            Err(err) => {
                debug!(%err, "relay read failed");
                break;
            }
        };

        let text = match msg {
            Message::Text(text) => text,
            Message::Close(_) => break,
            _ => continue,
        };

        match serde_json::from_str::<ServerMsg>(text.as_str()) {
            // Clock replies never reach the sync loop: they are the clock.
            Ok(ServerMsg::TimeRes { c0, s }) => {
                sampler.push(sample_from_roundtrip(c0, s, unix_ms()));
                clock.publish_from(&sampler);
            }
            Ok(msg) => {
                if let Some(event) = as_event(msg)
                    && events.send(event).is_err()
                {
                    break;
                }
            }
            Err(err) => debug!(%err, "undecodable frame from the relay"),
        }
    }
    // Dropping `events` here is what tells the sync loop the link is dead.
}

/// What the sync loop is told about a frame, if anything.
///
/// Shared with the handshake, which holds frames back until the event channel
/// exists: two copies of this mapping would drift, and the one in the handshake
/// is the one nobody notices — its frames only arrive when joining a room that is
/// already playing.
fn as_event(msg: ServerMsg) -> Option<Event> {
    match msg {
        ServerMsg::State { state } => Some(Event::State(state)),
        ServerMsg::Queue { revision, tracks } => Some(Event::Queue { revision, tracks }),
        ServerMsg::Peer { joined, peers } => Some(Event::Peer { joined, peers }),
        ServerMsg::Station { id, yours } => Some(Event::Station { id, yours }),
        ServerMsg::Shares { peers } => Some(Event::Shares { peers }),
        ServerMsg::Roster { peers } => Some(Event::Roster { peers }),
        ServerMsg::Upload { request, track_id } => Some(Event::Upload { request, track_id }),
        ServerMsg::Error { code, message } => Some(Event::Error { code, message }),
        // Handled where the connection is set up, and meaningless afterwards.
        ServerMsg::Welcome { .. } | ServerMsg::TimeRes { .. } => None,
    }
}

async fn send_msg(sink: &mut WsSink, msg: &ClientMsg) -> Result<()> {
    let text = serde_json::to_string(msg).context("encoding a relay message")?;
    sink.send(Message::text(text))
        .await
        .context("sending to the relay")?;
    Ok(())
}

async fn next_server_msg(read: &mut WsRead, timeout: Duration) -> Result<ServerMsg> {
    loop {
        let frame = tokio::time::timeout(timeout, read.next())
            .await
            .map_err(|_| anyhow!("релей не ответил за {timeout:?}"))?;

        match frame {
            None => bail!("релей закрыл соединение"),
            Some(Err(err)) => return Err(anyhow!(err).context("reading from the relay")),
            Some(Ok(Message::Close(_))) => bail!("релей закрыл соединение"),
            Some(Ok(Message::Text(text))) => {
                match serde_json::from_str::<ServerMsg>(text.as_str()) {
                    Ok(msg) => return Ok(msg),
                    Err(err) => debug!(%err, "undecodable frame from the relay"),
                }
            }
            Some(Ok(_)) => {}
        }
    }
}

/// A room's link: where it is and which room it is, in one line to hand out.
///
/// `ws://192.168.1.10:8787/r/home` for a room on a computer in this network,
/// `wss://….ts.net:8443/r/home` behind Funnel, `https://….workers.dev/r/k3f9x2`
/// in the cloud. A relay ignores the path; the room's name is read from it.
/// Without a path the address is a relay's, and the room is whatever the
/// settings say.
pub struct RoomLink {
    /// What to open the WebSocket to: `ws://` or `wss://`, path and all.
    pub address: String,
    pub room: Option<String>,
}

/// Reads a link as typed or pasted: `https://` and `http://` become `wss://`
/// and `ws://`, and a bare host gets `ws://`.
pub fn parse_link(link: &str) -> RoomLink {
    let link = link.trim().trim_end_matches('/');
    let address = if let Some(rest) = link.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = link.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if link.starts_with("ws://") || link.starts_with("wss://") {
        link.to_string()
    } else {
        format!("ws://{link}")
    };
    let after_scheme = address.split_once("://").map_or(address.as_str(), |(_, rest)| rest);
    let room = after_scheme
        .split_once("/r/")
        .map(|(_, room)| room.split(['/', '?', '#']).next().unwrap_or_default())
        .map(decode_room)
        .filter(|room| !room.is_empty());
    RoomLink { address, room }
}

/// The link to a room at a relay's address.
pub fn link_to(base: &str, room: &str) -> String {
    format!("{}/r/{}", base.trim_end_matches('/'), encode_room(room))
}

/// A room's name as it sits in a link — the way a browser's
/// `encodeURIComponent` writes it, so the window and the app agree.
pub fn encode_room(room: &str) -> String {
    let mut out = String::new();
    for byte in room.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode_room(text: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        (byte as char).to_digit(16).map(|digit| digit as u8)
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let pair = (bytes[i] == b'%')
            .then(|| Some((hex(*bytes.get(i + 1)?)?, hex(*bytes.get(i + 2)?)?)))
            .flatten();
        match pair {
            Some((high, low)) => {
                out.push(high << 4 | low);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn client_name() -> String {
    format!(
        "ymsync/{} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_its_room() {
        let cloud = parse_link("https://ymsync.example.workers.dev/r/k3f9x2");
        assert_eq!(cloud.address, "wss://ymsync.example.workers.dev/r/k3f9x2");
        assert_eq!(cloud.room.as_deref(), Some("k3f9x2"));

        let lan = parse_link(" ws://192.168.1.10:8787/r/home/ ");
        assert_eq!(lan.address, "ws://192.168.1.10:8787/r/home");
        assert_eq!(lan.room.as_deref(), Some("home"));

        let bare = parse_link("192.168.1.10:8787");
        assert_eq!(bare.address, "ws://192.168.1.10:8787");
        assert_eq!(bare.room, None);

        // A stray percent sign, even before a Cyrillic letter, is taken as it is.
        assert_eq!(parse_link("ws://h/r/%Жа%4").room.as_deref(), Some("%Жа%4"));
        // Any name survives the trip into a link and back.
        let link = link_to("wss://desk.tail1234.ts.net:8443", "Кино по пятницам");
        assert_eq!(parse_link(&link).room.as_deref(), Some("Кино по пятницам"));
        assert!(!link.contains(' '));
    }

    #[test]
    fn clock_has_no_estimate_until_a_probe_lands() {
        let clock = Clock::default();
        assert_eq!(clock.offset_ms(), None);
        assert_eq!(clock.rtt_ms(), None);
        assert_eq!(clock.now_server_ms(), None);
    }

    #[test]
    fn clock_reports_the_published_estimate() {
        let clock = Clock::default();
        clock.publish(1_500, 20);
        assert_eq!(clock.offset_ms(), Some(1_500));
        assert_eq!(clock.rtt_ms(), Some(20));
        let now = clock.now_server_ms().expect("estimate");
        assert!((now - (unix_ms() + 1_500)).abs() < 50, "now was {now}");
    }

    #[test]
    fn an_empty_sampler_publishes_nothing() {
        let clock = Clock::default();
        clock.publish_from(&ClockSampler::new());
        assert_eq!(clock.offset_ms(), None);
    }
}
